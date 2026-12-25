//! Starting Aru with Windows, two ways, so one failing isn't the end of it.
//! (On macOS only the first applies: tauri-plugin-autostart writes a
//! LaunchAgent in ~/Library/LaunchAgents, which macOS lists under Login
//! Items; the Windows-only parts below are no-ops there.)
//!
//! - The startup list entry (`HKCU\...\Run`, via tauri-plugin-autostart).
//!   On 8 Dec Windows skipped this entry at sign-in for reasons the records
//!   don't show, and nothing else brought Aru back.
//! - A per-user scheduled task ("Aru start") that runs `aru.exe --background`
//!   at sign-in, on unlock and on wake from sleep. Waking never re-runs the
//!   startup list, so this is also what brings Aru back after a crash on a
//!   laptop that mostly sleeps. A second copy finds Aru running and exits.
//!
//! Every start of an installed build checks both and repairs what's missing,
//! unless the user switched startup off in Aru (`autostart.off`) or in
//! Windows' own Startup apps list, which Aru leaves alone.
//!
//! The Microsoft Store build (MSIX) can't use either: its exe path changes with
//! every update and the package owns its own startup. It declares a
//! `windows.startupTask` ("AruStartup") in its manifest instead, and Windows
//! shows it in Startup apps like any other entry.

// Linux starts Aru from a file of its own (`entry`), and leaves these to the tests.
#![cfg_attr(target_os = "linux", allow(dead_code))]

use tauri::AppHandle;
#[cfg(not(target_os = "linux"))]
use tauri_plugin_autostart::ManagerExt;

use crate::life::log;

#[cfg_attr(not(windows), allow(dead_code))]
pub const TASK: &str = "Aru start";
const ARG: &str = "--background";

/// The startup list value tauri-plugin-autostart writes for this exe.
pub fn expected_run_value(exe: &str) -> String {
    format!("{exe} {ARG}")
}

/// Whether an existing startup list value already starts this exe.
pub fn run_value_ok(current: Option<&str>, exe: &str) -> bool {
    current.is_some_and(|v| v.trim().eq_ignore_ascii_case(&expected_run_value(exe)))
}

/// Windows' Startup apps switch (`StartupApproved\Run`): byte 0 is 2 when
/// on, 3 when switched off; missing means never touched, which counts as on.
pub fn approved_off(bytes: Option<&[u8]>) -> bool {
    bytes.and_then(|b| b.first()).is_some_and(|b| b & 1 == 1)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The scheduled task: sign-in (after a short pause so the taskbar exists
/// for the tray icon), unlock, and wake from sleep (Power-Troubleshooter 1).
pub fn task_xml(exe: &str, user: &str) -> String {
    let (exe, user) = (xml_escape(exe), xml_escape(user));
    let wake = xml_escape(
        r#"<QueryList><Query Id="0" Path="System"><Select Path="System">*[System[Provider[@Name='Microsoft-Windows-Power-Troubleshooter'] and EventID=1]]</Select></Query></QueryList>"#,
    );
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Starts Aru in the background. Made by Aru; switch it off in Aru's Settings.</Description></RegistrationInfo>
  <Triggers>
    <LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId><Delay>PT15S</Delay></LogonTrigger>
    <SessionStateChangeTrigger><Enabled>true</Enabled><UserId>{user}</UserId><StateChange>SessionUnlock</StateChange></SessionStateChangeTrigger>
    <EventTrigger><Enabled>true</Enabled><Subscription>{wake}</Subscription><Delay>PT10S</Delay></EventTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
    <Enabled>true</Enabled>
  </Settings>
  <Actions Context="Author">
    <Exec><Command>"{exe}"</Command><Arguments>{ARG}</Arguments></Exec>
  </Actions>
</Task>
"#
    )
}

fn exe_path() -> Option<String> {
    std::env::current_exe().ok().map(|p| p.display().to_string())
}

/// On macOS, a copy run straight from the .dmg (or one Gatekeeper moved to
/// a random App Translocation folder) would leave a login item pointing at
/// a path that's gone after the next restart. Only add it from a real
/// install. Everywhere else every path counts.
pub fn installed_location(exe: &str) -> bool {
    !cfg!(target_os = "macos") || !(exe.starts_with("/Volumes/") || exe.contains("/AppTranslocation/"))
}

/// Aru's own file in the autostart folder. The autostart plugin's isn't
/// enough: it breaks on a path with a space in it, looks only in ~/.config,
/// and takes a file that the desktop's own list switched off for "on".
#[cfg(target_os = "linux")]
mod entry {
    use super::ARG;
    use crate::system::startup_apps::{enabled, user_dir};
    use std::path::{Path, PathBuf};

    fn file() -> Option<PathBuf> {
        Some(user_dir()?.join("Aru.desktop"))
    }

    fn program() -> Option<String> {
        let image = std::env::var("APPIMAGE").ok().filter(|p| !p.is_empty());
        image.or_else(super::exe_path).map(|p| crate::system::linux::not_deleted(&p).to_string())
    }

    pub fn is_on() -> bool {
        file().and_then(|f| std::fs::read_to_string(f).ok()).is_some_and(|t| enabled(&t))
    }

    pub fn on() -> Result<(), String> {
        let (f, exe) = (file().ok_or("no home folder")?, program().ok_or("Aru can't find its own file")?);
        write(&f, &exe).map_err(|e| e.to_string())
    }

    fn write(f: &Path, exe: &str) -> std::io::Result<()> {
        if let Some(dir) = f.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(f, text(exe))
    }

    pub fn off() {
        if let Some(f) = file() {
            let _ = std::fs::remove_file(f);
        }
    }

    /// What happened, for the log, if anything did.
    pub fn repair() -> Option<String> {
        repair_at(&file()?, &program()?)
    }

    pub(super) fn repair_at(f: &Path, exe: &str) -> Option<String> {
        match std::fs::read_to_string(f) {
            Ok(t) if !enabled(&t) => Some("startup is switched off in the desktop's startup apps; leaving it off".into()),
            // Words the user or the desktop added can stay, as long as it starts this Aru.
            Ok(t) if t.lines().any(|l| l == format!("Exec={}", command(exe))) => None,
            _ => Some(match write(f, exe) {
                Ok(()) => "startup entry written".into(),
                Err(e) => format!("startup entry could not be written: {e}"),
            }),
        }
    }

    /// As an Exec line wants it: quoted if need be, and % doubled.
    pub(super) fn command(exe: &str) -> String {
        let plain = exe.chars().all(|c| c.is_alphanumeric() || "/._-+@:,".contains(c));
        // Escaped for the command, then again for the file.
        let quoted: String = exe.chars().flat_map(|c| "\"`$\\".contains(c).then_some('\\').into_iter().chain([c])).collect();
        let quoted = quoted.replace('\\', "\\\\");
        let exe = if plain { exe.to_string() } else { format!("\"{}\"", quoted.replace('%', "%%")) };
        format!("{exe} {ARG}")
    }

    fn text(exe: &str) -> String {
        format!("[Desktop Entry]\nType=Application\nVersion=1.0\nName=Aru\nComment=Starts Aru when you log in\nExec={}\nStartupNotify=false\nTerminal=false\n", command(exe))
    }
}

/// Whether Aru runs as the Microsoft Store (MSIX) package.
pub fn packaged() -> bool {
    imp::packaged()
}

/// Whether Windows started the Store build at sign-in (the startup task
/// can't pass `--background`, so ask how this process was activated).
pub fn launched_at_startup() -> bool {
    packaged() && imp::store_task_activation()
}

/// Whether Aru starts with Windows.
pub fn enabled(app: &AppHandle) -> bool {
    if packaged() {
        return imp::store_task_enabled();
    }
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        entry::is_on()
    }
    #[cfg(not(target_os = "linux"))]
    app.autolaunch().is_enabled().unwrap_or(false)
}

/// Turn startup on (both ways) or off (both ways). Used by Settings.
pub fn set(app: &AppHandle, on: bool) -> Result<(), String> {
    if packaged() {
        return imp::store_task_set(on);
    }
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        if on {
            return entry::on();
        }
        entry::off();
        Ok(())
    }
    #[cfg(not(target_os = "linux"))]
    set_by_plugin(app, on)
}

#[cfg(not(target_os = "linux"))]
fn set_by_plugin(app: &AppHandle, on: bool) -> Result<(), String> {
    let l = app.autolaunch();
    if on {
        if exe_path().is_some_and(|e| !installed_location(&e)) {
            return Err("Move Aru to Applications first, then switch this on.".into());
        }
        l.enable().map_err(|e| e.to_string())?;
        if !cfg!(debug_assertions) {
            if let Some(exe) = exe_path() {
                imp::create_task(&task_xml(&exe, &imp::user()))?;
            }
        }
    } else {
        // A missing value is fine: it's already off.
        let _ = l.disable();
        imp::delete_task();
    }
    Ok(())
}

/// On every start of an installed build: put back whatever is missing.
pub fn repair(app: &AppHandle, switched_off_in_aru: bool) {
    if packaged() {
        // The manifest turns the startup task on; Windows remembers if the
        // user turns it off in Startup apps. Only Aru's own switch needs us.
        if switched_off_in_aru {
            let _ = imp::store_task_set(false);
        }
        return;
    }
    if cfg!(debug_assertions) || switched_off_in_aru {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        if let Some(what) = entry::repair() {
            log(&what);
        }
    }
    #[cfg(not(target_os = "linux"))]
    repair_by_plugin(app);
}

#[cfg(not(target_os = "linux"))]
fn repair_by_plugin(app: &AppHandle) {
    let Some(exe) = exe_path() else { return };
    if !installed_location(&exe) {
        log("running from the disk image or a quarantined copy; not adding a login item until Aru is in Applications");
        return;
    }
    if approved_off(imp::approved_bytes().as_deref()) {
        log("startup is switched off in Windows' Startup apps; leaving it off");
        imp::delete_task();
        return;
    }
    let current = imp::run_value();
    if !run_value_ok(current.as_deref(), &exe) {
        match app.autolaunch().enable() {
            Ok(()) => log(&format!("startup entry repaired (was {current:?})")),
            Err(e) => log(&format!("startup entry could not be repaired: {e}")),
        }
    }
    if let Err(e) = imp::create_task(&task_xml(&exe, &imp::user())) {
        log(&format!("startup task could not be saved: {e}"));
    }
}

#[cfg(windows)]
mod imp {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_SZ};

    const NO_WINDOW: u32 = 0x0800_0000;

    fn read(key: PCWSTR, flags: windows::Win32::System::Registry::REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
        let mut len = 0u32;
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, key, w!("Aru"), flags, None, None, Some(&mut len)).ok().ok()?;
            let mut buf = vec![0u8; len as usize];
            RegGetValueW(HKEY_CURRENT_USER, key, w!("Aru"), flags, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len))
                .ok()
                .ok()?;
            buf.truncate(len as usize);
            Some(buf)
        }
    }

    pub fn run_value() -> Option<String> {
        let b = read(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), RRF_RT_REG_SZ)?;
        let wide: Vec<u16> = b.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).take_while(|&c| c != 0).collect();
        Some(String::from_utf16_lossy(&wide))
    }

    pub fn approved_bytes() -> Option<Vec<u8>> {
        read(w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run"), RRF_RT_REG_BINARY)
    }

    pub fn user() -> String {
        let name = std::env::var("USERNAME").unwrap_or_default();
        match std::env::var("USERDOMAIN") {
            Ok(d) if !d.is_empty() => format!("{d}\\{name}"),
            _ => name,
        }
    }

    /// schtasks wants the XML as UTF-16 with a byte order mark.
    pub fn create_task(xml: &str) -> Result<(), String> {
        let path = std::env::temp_dir().join("aru-start-task.xml");
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        let out = Command::new("schtasks.exe")
            .args(["/Create", "/TN", super::TASK, "/XML"])
            .arg(&path)
            .arg("/F")
            .creation_flags(NO_WINDOW)
            .output()
            .map_err(|e| e.to_string());
        let _ = std::fs::remove_file(&path);
        let out = out?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }

    pub fn delete_task() {
        let _ = Command::new("schtasks.exe").args(["/Delete", "/TN", super::TASK, "/F"]).creation_flags(NO_WINDOW).output();
    }

    /// True when this process has package identity (the Store build).
    pub fn packaged() -> bool {
        use windows::Win32::Foundation::APPMODEL_ERROR_NO_PACKAGE;
        use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
        let mut len = 0u32;
        let r = unsafe { GetCurrentPackageFullName(&mut len, None) };
        r != APPMODEL_ERROR_NO_PACKAGE
    }

    /// The `windows.startupTask` declared in packaging/AppxManifest.xml.
    fn store_task() -> windows::core::Result<windows::ApplicationModel::StartupTask> {
        windows::ApplicationModel::StartupTask::GetAsync(windows::core::h!("AruStartup"))?.get()
    }

    pub fn store_task_activation() -> bool {
        use windows::ApplicationModel::Activation::ActivationKind;
        windows::ApplicationModel::AppInstance::GetActivatedEventArgs().and_then(|a| a.Kind()).is_ok_and(|k| k == ActivationKind::StartupTask)
    }

    pub fn store_task_enabled() -> bool {
        use windows::ApplicationModel::StartupTaskState;
        store_task().and_then(|t| t.State()).is_ok_and(|s| s == StartupTaskState::Enabled || s == StartupTaskState::EnabledByPolicy)
    }

    pub fn store_task_set(on: bool) -> Result<(), String> {
        use windows::ApplicationModel::StartupTaskState;
        let t = store_task().map_err(|e| e.to_string())?;
        if !on {
            return t.Disable().map_err(|e| e.to_string());
        }
        match t.RequestEnableAsync().and_then(|op| op.get()).map_err(|e| e.to_string())? {
            StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy => Ok(()),
            StartupTaskState::DisabledByUser => Err("Startup is switched off in Windows Settings > Apps > Startup. Turn Aru on there.".into()),
            _ => Err("Windows didn't allow Aru to start with it.".into()),
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn run_value() -> Option<String> {
        None
    }
    pub fn approved_bytes() -> Option<Vec<u8>> {
        None
    }
    pub fn user() -> String {
        String::new()
    }
    pub fn create_task(_xml: &str) -> Result<(), String> {
        Ok(())
    }
    pub fn delete_task() {}
    pub fn packaged() -> bool {
        false
    }
    pub fn store_task_activation() -> bool {
        false
    }
    pub fn store_task_enabled() -> bool {
        false
    }
    pub fn store_task_set(_on: bool) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_startup_entry() {
        use entry::{command, repair_at};
        assert_eq!(command("/usr/bin/aru"), "/usr/bin/aru --background");
        assert_eq!(command("/home/jo/My Apps/Aru 100%.AppImage"), r#""/home/jo/My Apps/Aru 100%%.AppImage" --background"#);
        assert_eq!(command("/a b/$x"), r#""/a b/\\$x" --background"#);

        let f = std::env::temp_dir().join(format!("aru-autostart-{}", std::process::id())).join("autostart/Aru.desktop");
        assert!(repair_at(&f, "/opt/aru").is_some_and(|w| w.contains("written")), "makes the folder too");
        assert_eq!(repair_at(&f, "/opt/aru"), None);
        assert!(repair_at(&f, "/opt/new/aru").is_some(), "Aru has moved");
        let off = std::fs::read_to_string(&f).unwrap() + "X-GNOME-Autostart-enabled=false\n";
        std::fs::write(&f, &off).unwrap();
        assert!(repair_at(&f, "/opt/aru").is_some_and(|w| w.contains("leaving it off")));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), off, "switched off elsewhere stays off");
        std::fs::remove_dir_all(f.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn login_item_only_from_a_real_install() {
        assert!(installed_location("/Applications/Aru.app/Contents/MacOS/aru"));
        let from_dmg = installed_location("/Volumes/Aru/Aru.app/Contents/MacOS/aru");
        let translocated = installed_location("/private/var/folders/x/T/AppTranslocation/1/d/Aru.app/Contents/MacOS/aru");
        assert_eq!(from_dmg, !cfg!(target_os = "macos"));
        assert_eq!(translocated, !cfg!(target_os = "macos"));
    }

    const EXE: &str = r"C:\Users\me\AppData\Local\Aru\aru.exe";

    #[test]
    fn run_value_matches_only_this_exe_in_background() {
        assert!(run_value_ok(Some(r"C:\Users\me\AppData\Local\Aru\aru.exe --background"), EXE));
        assert!(run_value_ok(Some(r"c:\users\me\appdata\local\aru\aru.exe --background "), EXE));
        assert!(!run_value_ok(None, EXE));
        assert!(!run_value_ok(Some(r"C:\dev\target\release\aru.exe --background"), EXE));
        assert!(!run_value_ok(Some(EXE), EXE));
    }

    #[test]
    fn windows_startup_switch() {
        assert!(!approved_off(None));
        assert!(!approved_off(Some(&[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])));
        assert!(approved_off(Some(&[3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8])));
    }

    #[test]
    fn task_runs_this_exe_with_escaped_values() {
        let x = task_xml(r"C:\A&B\aru.exe", r"LAPTOP\me");
        assert!(x.contains(r#"<Command>"C:\A&amp;B\aru.exe"</Command>"#));
        assert!(x.contains("<Arguments>--background</Arguments>"));
        assert!(x.contains(r"<UserId>LAPTOP\me</UserId>"));
        assert!(x.contains("SessionUnlock"));
        assert!(x.contains("Power-Troubleshooter&apos;]") || x.contains("Power-Troubleshooter']"));
        assert!(!x.contains("<Select Path"), "the event query must be escaped inside Subscription");
    }
}
