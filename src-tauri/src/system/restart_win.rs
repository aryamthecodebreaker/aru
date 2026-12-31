//! Restarting a program on Windows: its windows, its rights, and starting it
//! through the desktop so it doesn't become a part of Aru.

use std::collections::HashSet;
use std::os::windows::process::CommandExt;

use windows::core::{Interface, BOOL, BSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWM_CLOAKED_SHELL};
use windows::Win32::Security::{GetTokenInformation, TokenElevationType, TokenElevationTypeFull, TOKEN_ELEVATION_TYPE, TOKEN_QUERY};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, IServiceProvider, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::Shell::{IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, SID_STopLevelBrowser, ShellWindows, SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, EnumChildWindows, EnumWindows, GetClassNameW, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsWindowVisible, PostMessageW,
    SendMessageTimeoutW, SetForegroundWindow, ShowWindow, ASFW_ANY, GWL_EXSTYLE, GW_OWNER, SMTO_ABORTIFHUNG, SW_RESTORE, WM_CLOSE, WM_ENDSESSION, WM_QUERYENDSESSION, WS_EX_TOOLWINDOW,
};

use super::{Browser, Open, Start};

struct Win {
    h: HWND,
    owned: bool,
    enabled: bool,
}

fn class(h: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid
}

unsafe extern "system" fn collect(h: HWND, to: LPARAM) -> BOOL {
    (*(to.0 as *mut Vec<HWND>)).push(h);
    BOOL(1)
}

/// The windows of these processes that a person can see, or could on another desktop.
fn windows(set: &HashSet<u32>) -> Vec<Win> {
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize));
    }
    all.into_iter().filter(|h| unsafe { IsWindowVisible(*h) }.as_bool()).filter_map(|h| unsafe {
        let class = class(h);
        // A Store app's window sits inside a frame that belongs to Windows.
        let frame = class == "ApplicationFrameWindow";
        let mine = if frame {
            let mut inside: Vec<HWND> = Vec::new();
            let _ = EnumChildWindows(Some(h), Some(collect), LPARAM(&mut inside as *mut _ as isize));
            inside.into_iter().any(|c| set.contains(&pid_of(c)))
        } else {
            set.contains(&pid_of(h))
        };
        if !mine || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0 {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4);
        // Another virtual desktop hides windows the way a sleeping Store app is hidden.
        if cloaked != 0 && (cloaked != DWM_CLOAKED_SHELL || frame || class == "Windows.UI.Core.CoreWindow") {
            return None;
        }
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        let dialog = class == "#32770";
        if r.right <= r.left || r.bottom <= r.top || (GetWindowTextLengthW(h) == 0 && !dialog) {
            return None;
        }
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        Some(Win { h, owned, enabled: IsWindowEnabled(h).as_bool() })
    }).collect()
}

/// Not waiting for an answer in a window of its own.
fn closable(set: &HashSet<u32>) -> Vec<HWND> {
    windows(set).into_iter().filter(|w| !w.owned && w.enabled).map(|w| w.h).collect()
}

/// A browser closed window by window only remembers the last one, and Firefox
/// none; closed as for a Windows update, they keep them all.
pub fn all_at_once(set: &HashSet<u32>, kind: Browser) -> bool {
    kind == Browser::Firefox || closable(set).len() > 1
}

/// As with the X of each window.
pub fn ask_to_close(set: &HashSet<u32>, at_once: bool) {
    let wins = closable(set);
    if at_once && end_session(&wins) {
        return;
    }
    for h in wins {
        let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

/// What Windows' own Restart Manager sends. False: one of them said no.
fn end_session(wins: &[HWND]) -> bool {
    const CLOSE_APP: LPARAM = LPARAM(1);
    let send = |h: HWND, msg, yes: usize| {
        let mut said = 0usize;
        let sent = unsafe { SendMessageTimeoutW(h, msg, WPARAM(yes), CLOSE_APP, SMTO_ABORTIFHUNG, 4000, Some(&mut said)) };
        sent.0 != 0 && said != 0
    };
    let fine = wins.iter().all(|h| send(*h, WM_QUERYENDSESSION, 0));
    for h in wins {
        send(*h, WM_ENDSESSION, fine as usize);
    }
    fine
}

pub fn open(set: &HashSet<u32>) -> Open {
    let wins = windows(set);
    Open { any: !wins.is_empty(), asks: wins.iter().any(|w| !w.enabled || w.owned), stuck: wins.iter().any(|w| unsafe { IsHungAppWindow(w.h) }.as_bool()) }
}

/// Its question, or else its window, where it can be answered.
pub fn front(set: &HashSet<u32>) {
    let wins = windows(set);
    if let Some(w) = wins.iter().find(|w| w.enabled) {
        unsafe {
            if IsIconic(w.h).as_bool() {
                let _ = ShowWindow(w.h, SW_RESTORE);
            }
            let _ = SetForegroundWindow(w.h);
        }
    }
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// In this session, may be ended, and wasn't given administrator rights.
pub fn ours(pid: u32) -> bool {
    unsafe {
        let session = |pid| {
            let mut s = 0;
            ProcessIdToSessionId(pid, &mut s).ok().map(|_| s)
        };
        if session(pid).is_none() || session(pid) != session(std::process::id()) {
            return false;
        }
        let Ok(p) = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid).map(Handle) else { return false };
        let mut t = HANDLE::default();
        if OpenProcessToken(p.0, TOKEN_QUERY, &mut t).is_err() {
            return false;
        }
        let t = Handle(t);
        let (mut kind, mut n) = (TOKEN_ELEVATION_TYPE::default(), 0);
        let read = GetTokenInformation(t.0, TokenElevationType, Some(&mut kind as *mut _ as *mut _), std::mem::size_of_val(&kind) as u32, &mut n);
        read.is_ok() && kind != TokenElevationTypeFull
    }
}

/// The Start menu's id of a Store app.
pub fn store_id(pid: u32) -> Option<String> {
    unsafe {
        let p = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut buf = [0u16; 512];
        let mut n = buf.len() as u32;
        let got = GetApplicationUserModelId(p.0, &mut n, Some(PWSTR(buf.as_mut_ptr())));
        (got.0 == 0 && n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
    }
}

pub fn start(s: &Start) -> Result<(), String> {
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    let (exe, args, dir) = match s {
        Start::Store(id) => {
            let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
            let explorer = std::path::Path::new(&dir).join("explorer.exe");
            return std::process::Command::new(explorer).arg(format!("shell:AppsFolder\\{id}")).spawn().map(drop).map_err(|e| e.to_string());
        }
        Start::Program { exe, args, dir } => (exe, args, dir.as_deref().or(exe.parent())),
    };
    let line = args.iter().map(|a| quoted(a)).collect::<Vec<_>>().join(" ");
    let from = dir.map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    if let Err(e) = from_desktop(&exe.to_string_lossy(), &line, &from) {
        crate::life::log(&format!("restart: the desktop didn't start it ({e}); starting it from Aru"));
        const NEW_CONSOLE: u32 = 0x10;
        let mut c = std::process::Command::new(exe);
        c.raw_arg(line).creation_flags(NEW_CONSOLE);
        if let Some(d) = dir {
            c.current_dir(d);
        }
        c.spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// One argument, as Windows programs take a command line apart.
fn quoted(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '"']) {
        return a.to_string();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in a.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out.push_str(&"\\".repeat(slashes));
    out.push('"');
    out
}

/// Have the desktop start it, as a double click would: with the person's own
/// rights and settings, and nothing of Aru's.
fn from_desktop(exe: &str, args: &str, dir: &str) -> windows::core::Result<()> {
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let run = || {
            let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
            let mut h = 0;
            let desktop = shell.FindWindowSW(&VARIANT::from(0i32), &VARIANT::default(), SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?;
            let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
            let view: IDispatch = browser.QueryActiveShellView()?.GetItemObject(SVGIO_BACKGROUND)?;
            let app: IShellDispatch2 = view.cast::<IShellFolderViewDual>()?.Application()?.cast()?;
            let text = |s: &str| VARIANT::from(BSTR::from(s));
            app.ShellExecute(&BSTR::from(exe), &text(args), &text(dir), &text("open"), &VARIANT::from(1i32))
        };
        let done = run();
        if com {
            CoUninitialize();
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_survive_the_command_line() {
        for (a, want) in [("plain", "plain"), ("", "\"\""), (r"C:\My files\", r#""C:\My files\\""#), (r#"say "hi""#, r#""say \"hi\"""#), (r#"a\"b"#, r#""a\\\"b""#)] {
            assert_eq!(quoted(a), want);
        }
    }
}
