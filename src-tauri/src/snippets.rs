//! Text snippets: type a shortcut in any app and Aru swaps it for a phrase.
//!
//! A low-level keyboard hook keeps the last few typed characters in memory
//! only (never stored, cleared whenever the foreground window changes). When
//! they end with a saved shortcut, the hook swallows the shortcut's last key,
//! erases the rest with backspaces and types the phrase. The hook is only
//! installed while snippets are on and at least one is saved, and it ignores
//! typing in Aru's own windows.

// The keyboard hook is Windows-only; elsewhere only the tests use the rest.
#![cfg_attr(not(windows), allow(dead_code))]

use serde::Deserialize;

#[derive(Deserialize, Clone, Debug, PartialEq)]
pub struct Snippet {
    pub trigger: String,
    pub text: String,
}

/// How many typed characters the hook remembers.
pub const KEEP: usize = 64;

/// The saved list from `snippets.items`: shortcuts must be 2+ characters with
/// no whitespace, the phrase non-empty, first one wins on repeats. Longest
/// shortcut first, so `;addr2` is tried before `;addr`.
pub fn parse(json: Option<&str>) -> Vec<Snippet> {
    let raw: Vec<Snippet> = json
        .and_then(|j| serde_json::from_str(j).ok())
        .unwrap_or_default();
    let mut out: Vec<Snippet> = Vec::new();
    for s in raw {
        let ok = s.trigger.chars().count() >= 2
            && !s.trigger.chars().any(char::is_whitespace)
            && !s.text.is_empty();
        if ok && !out.iter().any(|o| o.trigger == s.trigger) {
            out.push(s);
        }
    }
    out.sort_by_key(|s| std::cmp::Reverse(s.trigger.chars().count()));
    out
}

/// The snippet whose shortcut the typed text ends with (list is longest-first).
pub fn find<'a>(typed: &str, list: &'a [Snippet]) -> Option<&'a Snippet> {
    list.iter().find(|s| typed.ends_with(&s.trigger))
}

/// Add a typed character, keeping only the last `KEEP`.
pub fn push(buf: &mut String, c: char) {
    buf.push(c);
    let n = buf.chars().count();
    if n > KEEP {
        let cut = buf
            .char_indices()
            .nth(n - KEEP)
            .map(|(i, _)| i)
            .unwrap_or(0);
        buf.drain(..cut);
    }
}

/// Should the hook run? On unless switched off, and only with something saved.
pub fn wanted(on: Option<&str>, list: &[Snippet]) -> bool {
    on != Some("0") && !list.is_empty()
}

pub use imp::configure;

#[cfg(windows)]
mod imp {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Mutex, OnceLock};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetKeyState, GetKeyboardLayout, SendInput, ToUnicodeEx, INPUT, INPUT_0,
        INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
        VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN,
        VK_SHIFT, VK_TAB,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW,
        GetWindowThreadProcessId, PostThreadMessageW, SetWindowsHookExW, TranslateMessage,
        UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT,
        WM_SYSKEYDOWN,
    };

    /// Tag on Aru's own key presses so the hook ignores them.
    const MARK: usize = 0x4152_5553; // "ARUS"

    struct Typed {
        list: Vec<Snippet>,
        buf: String,
        window: isize,
    }
    static TYPED: Mutex<Typed> = Mutex::new(Typed {
        list: Vec::new(),
        buf: String::new(),
        window: 0,
    });
    /// Thread id of the running hook thread, 0 when off.
    static HOOK_THREAD: AtomicU32 = AtomicU32::new(0);
    static TYPER: OnceLock<Mutex<Sender<(usize, String)>>> = OnceLock::new();

    fn held(vk: VIRTUAL_KEY) -> bool {
        unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
    }

    /// The character a key press makes in the foreground window's layout,
    /// without disturbing dead-key state (flag 0x4, Windows 10 1607+).
    fn char_for(vk: u32, scan: u32, fg: HWND) -> Option<char> {
        let mut state = [0u8; 256];
        if held(VK_SHIFT) {
            state[VK_SHIFT.0 as usize] = 0x80;
        }
        if unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0 {
            state[VK_CAPITAL.0 as usize] = 0x01;
        }
        if held(VK_CONTROL) && held(VK_MENU) {
            // AltGr
            state[VK_CONTROL.0 as usize] = 0x80;
            state[VK_MENU.0 as usize] = 0x80;
        }
        let mut out = [0u16; 4];
        let n = unsafe {
            let tid = GetWindowThreadProcessId(fg, None);
            ToUnicodeEx(
                vk,
                scan,
                &state,
                &mut out,
                0x4,
                Some(GetKeyboardLayout(tid)),
            )
        };
        if n != 1 {
            return None;
        }
        char::from_u32(out[0] as u32).filter(|c| !c.is_control())
    }

    unsafe extern "system" fn key_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0 && (w.0 as u32 == WM_KEYDOWN || w.0 as u32 == WM_SYSKEYDOWN) {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            if k.dwExtraInfo != MARK && on_key(k.vkCode, k.scanCode) {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }

    /// Returns true when the key completed a shortcut and should be swallowed.
    fn on_key(vk: u32, scan: u32) -> bool {
        let mut t = TYPED.lock().unwrap_or_else(|e| e.into_inner());
        let fg = unsafe { GetForegroundWindow() };
        if fg.0 as isize != t.window {
            t.window = fg.0 as isize;
            t.buf.clear();
        }
        let vkey = VIRTUAL_KEY(vk as u16);
        // Modifiers alone change nothing.
        if [
            0x10, 0x11, 0x12, 0x14, 0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0x5B, 0x5C,
        ]
        .contains(&vk)
        {
            return false;
        }
        if vkey == VK_BACK {
            t.buf.pop();
            return false;
        }
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) };
        let shortcut = held(VK_LWIN) || held(VK_RWIN) || (held(VK_CONTROL) != held(VK_MENU));
        if pid == unsafe { GetCurrentProcessId() } || shortcut {
            t.buf.clear();
            return false;
        }
        // VK_PACKET carries the character itself (on-screen keyboards, remote
        // desktop, automation); anything else goes through the layout.
        let typed = if vk == 0xE7 {
            char::from_u32(scan).filter(|c| !c.is_control())
        } else {
            char_for(vk, scan, fg)
        };
        let Some(c) = typed else {
            // Enter, Tab, arrows, Escape and friends end the word.
            t.buf.clear();
            return false;
        };
        push(&mut t.buf, c);
        let Some(s) = find(&t.buf, &t.list) else {
            return false;
        };
        let erase = s.trigger.chars().count() - 1;
        let text = s.text.clone();
        t.buf.clear();
        match TYPER.get() {
            Some(tx) => tx
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .send((erase, text))
                .is_ok(),
            None => false,
        }
    }

    fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    },
                    time: 0,
                    dwExtraInfo: MARK,
                },
            },
        }
    }

    fn unit(u: u16, up: bool) -> INPUT {
        let flags = if up {
            KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
        } else {
            KEYEVENTF_UNICODE
        };
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: u,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: MARK,
                },
            },
        }
    }

    fn send(seq: &mut Vec<INPUT>) {
        if !seq.is_empty() {
            unsafe { SendInput(seq, std::mem::size_of::<INPUT>() as i32) };
            seq.clear();
        }
    }

    /// Backspaces, then the phrase. New lines go in as Shift+Enter so chat
    /// apps add a line instead of sending, with a pause after each: editors
    /// like Notepad garble characters that arrive while they lay out a new line.
    fn type_out(erase: usize, text: &str) {
        let mut seq: Vec<INPUT> = Vec::new();
        for _ in 0..erase {
            seq.push(key(VK_BACK, false));
            seq.push(key(VK_BACK, true));
        }
        for c in text.chars() {
            match c {
                '\r' => {}
                '\n' => {
                    seq.extend([
                        key(VK_SHIFT, false),
                        key(VK_RETURN, false),
                        key(VK_RETURN, true),
                        key(VK_SHIFT, true),
                    ]);
                    send(&mut seq);
                    std::thread::sleep(std::time::Duration::from_millis(60));
                }
                '\t' => seq.extend([key(VK_TAB, false), key(VK_TAB, true)]),
                _ => {
                    let mut b = [0u16; 2];
                    for u in c.encode_utf16(&mut b).iter() {
                        seq.push(unit(*u, false));
                        seq.push(unit(*u, true));
                    }
                }
            }
        }
        send(&mut seq);
    }

    fn typer() -> &'static Mutex<Sender<(usize, String)>> {
        TYPER.get_or_init(|| {
            let (tx, rx) = channel::<(usize, String)>();
            let _ = std::thread::Builder::new()
                .name("aru-snippet-typer".into())
                .spawn(move || {
                    for (erase, text) in rx {
                        // Let the hook return before typing.
                        std::thread::sleep(std::time::Duration::from_millis(15));
                        type_out(erase, &text);
                    }
                });
            Mutex::new(tx)
        })
    }

    fn start() {
        typer();
        let _ = std::thread::Builder::new()
            .name("aru-snippets".into())
            .spawn(|| unsafe {
                let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_proc), None, 0) else {
                    eprintln!("snippets: keyboard hook refused");
                    return;
                };
                HOOK_THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(hook);
                HOOK_THREAD.store(0, Ordering::SeqCst);
            });
    }

    fn stop() {
        let tid = HOOK_THREAD.load(Ordering::SeqCst);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
    }

    /// Apply the saved settings: swap in the list and start or stop the hook.
    pub fn configure(items: Option<&str>, on: Option<&str>) {
        let list = parse(items);
        let run = wanted(on, &list);
        {
            let mut t = TYPED.lock().unwrap_or_else(|e| e.into_inner());
            t.list = list;
            t.buf.clear();
        }
        let running = HOOK_THREAD.load(Ordering::SeqCst) != 0;
        if run && !running {
            start();
        } else if !run && running {
            stop();
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn configure(_items: Option<&str>, _on: Option<&str>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(t: &str, x: &str) -> Snippet {
        Snippet {
            trigger: t.into(),
            text: x.into(),
        }
    }

    #[test]
    fn saved_list_is_cleaned_and_longest_first() {
        let j = r#"[{"trigger":";a","text":"one"},{"trigger":"x","text":"too short"},{"trigger":"; b","text":"space"},
                   {"trigger":";addr","text":"street"},{"trigger":";a","text":"dupe"},{"trigger":";e","text":""}]"#;
        assert_eq!(parse(Some(j)), vec![s(";addr", "street"), s(";a", "one")]);
        assert!(parse(Some("nope")).is_empty());
        assert!(parse(None).is_empty());
    }

    #[test]
    fn matches_the_end_of_what_was_typed() {
        let list = parse(Some(
            r#"[{"trigger":";addr","text":"A"},{"trigger":";addr2","text":"B"},{"trigger":";sig","text":"C"}]"#,
        ));
        assert_eq!(
            find("hello ;addr", &list).map(|s| s.text.as_str()),
            Some("A")
        );
        assert_eq!(
            find("hello ;addr2", &list).map(|s| s.text.as_str()),
            Some("B")
        );
        assert_eq!(find("hi;sig", &list).map(|s| s.text.as_str()), Some("C"));
        assert!(find(";ad", &list).is_none());
        assert!(find(";SIG", &list).is_none());
    }

    #[test]
    fn keeps_only_the_last_characters() {
        let mut b = String::new();
        for _ in 0..KEEP + 10 {
            push(&mut b, 'é');
        }
        push(&mut b, 'z');
        assert_eq!(b.chars().count(), KEEP);
        assert!(b.ends_with('z'));
    }

    #[test]
    fn runs_only_when_on_with_something_saved() {
        let one = vec![s(";a", "x")];
        assert!(wanted(None, &one));
        assert!(wanted(Some("1"), &one));
        assert!(!wanted(Some("0"), &one));
        assert!(!wanted(None, &[]));
    }
}
