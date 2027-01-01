//! Windows: what an Aru that was removed left behind. Its data stays in the
//! user's folders for an Aru that comes back, and a Store copy reads it there
//! too. So a new install asks whether it's theirs before opening any of it.
//! A Mac or Linux has no moment that says "new install".

use std::path::Path;

use rusqlite::{Connection, OpenFlags};

/// Written by the installer where there was no Aru before (windows/hooks.nsh).
#[cfg(windows)]
const NEW: &str = "first-start";

/// Written when an installer takes one version out to put another in: not new.
#[cfg(windows)]
const REPLACED: &str = "being-replaced";

/// How long the installer may take over it.
#[cfg(any(windows, test))]
const SOON: std::time::Duration = std::time::Duration::from_secs(3600);

/// Whether `note` was written just now. It counts once.
#[cfg(any(windows, test))]
fn just_replaced(note: &Path) -> bool {
    let fresh = note.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < SOON));
    let _ = std::fs::remove_file(note);
    fresh
}

/// Whose data this is, as far as it can be said without giving it away:
/// "s…@example.com". None: there is nothing of anyone in it.
fn found(db: &Path) -> Option<Vec<String>> {
    if !db.exists() {
        return None;
    }
    let read = || -> rusqlite::Result<(Vec<String>, i64)> {
        let c = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let who = c.prepare("SELECT email FROM accounts ORDER BY added_at")?.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<_, _>>()?;
        // An older database may lack a table; that one holds nothing then.
        let count = |t: &str| c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        Ok((who, ["transactions", "notes", "clipboard", "my_events"].into_iter().map(count).sum()))
    };
    match read() {
        Ok((who, 0)) if who.is_empty() => None,
        Ok((who, _)) => Some(who.iter().map(|e| hint(e)).collect()),
        // Can't be read: ask rather than open it.
        Err(_) => Some(vec![]),
    }
}

/// Enough to know your own address by, not enough to learn someone else's.
fn hint(email: &str) -> String {
    let (name, at) = email.split_once('@').unwrap_or((email, ""));
    let first = name.chars().next().map(String::from).unwrap_or_default();
    if at.is_empty() { format!("{first}…") } else { format!("{first}…@{at}") }
}

fn question(who: &[String]) -> String {
    let list = if who.is_empty() { String::new() } else { format!("Accounts: {}\n\n", who.join(", ")) };
    format!(
        "Aru was used on this computer before, and its data is still here.\n\n{list}Is it yours?\n\nYes: open Aru with it.\nNo: delete it from this computer and start new. This can't be undone.\nCancel: close Aru and leave everything as it is."
    )
}

/// Before anything of Aru's is opened. False: don't start.
#[cfg(not(windows))]
pub fn settle() -> bool {
    let _ = (found, question);
    true
}

#[cfg(windows)]
pub use win::{being_replaced, forget_sign_ins, settle, store_copy};

#[cfg(windows)]
mod win {
    use std::path::{Path, PathBuf};

    use windows::core::{w, HSTRING, PWSTR};
    use windows::Win32::Security::Credentials::{CredDeleteW, CredEnumerateW, CredFree, CREDENTIALW};
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDNO, IDYES, MB_DEFBUTTON3, MB_ICONERROR, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNOCANCEL};

    use super::{found, just_replaced, question, NEW, REPLACED};

    /// The Store copy's own folder under `in_local`, such as Packages.
    fn store_folder(in_local: &str) -> Option<PathBuf> {
        let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(in_local);
        std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("aryamthecodebreaker.Aru_")))
    }

    /// Whether the Store's Aru is installed too: it uses the same sign-ins.
    pub fn store_copy() -> bool {
        store_folder("Microsoft/WindowsApps").is_some()
    }

    pub fn being_replaced() {
        if let Some(data) = crate::agents::data_dir_guess() {
            let _ = std::fs::write(data.join(REPLACED), "");
        }
    }

    fn family() -> Option<String> {
        use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;
        let mut len = 0u32;
        let _ = unsafe { GetCurrentPackageFamilyName(&mut len, None) };
        let mut name = vec![0u16; len as usize];
        let r = unsafe { GetCurrentPackageFamilyName(&mut len, Some(PWSTR(name.as_mut_ptr()))) };
        r.is_ok().then(|| String::from_utf16_lossy(&name[..(len as usize).saturating_sub(1)]))
    }

    enum Here {
        /// Started before, or an update of one that was.
        Known,
        /// Put there or taken away once this install has been settled.
        New { mark: PathBuf, by_making_it: bool },
    }

    fn here() -> Option<Here> {
        if let Some(family) = family() {
            // Windows removes this folder with the Store copy, and no other app gets to see it.
            let own = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Packages").join(family);
            let mark = own.join("LocalState").join("started");
            let data = own.join("LocalCache").join("Roaming").join("dev.aru.app").join("aru.db");
            return Some(if mark.exists() || data.exists() { Here::Known } else { Here::New { mark, by_making_it: true } });
        }
        let mark = std::env::current_exe().ok()?.with_file_name(NEW);
        Some(if mark.exists() { Here::New { mark, by_making_it: false } } else { Here::Known })
    }

    pub fn settle() -> bool {
        let Some(Here::New { mark, by_making_it }) = here() else { return true };
        let Some(data) = crate::agents::data_dir_guess() else { return true };
        if family().is_none() && just_replaced(&data.join(REPLACED)) {
            let _ = std::fs::remove_file(mark);
            return true;
        }
        match found(&data.join("aru.db")) {
            // Sign-ins without the accounts they belong to.
            None if family().is_some() || !store_copy() => forget_sign_ins(),
            None => {}
            Some(who) => {
                let answer = unsafe { MessageBoxW(None, &HSTRING::from(question(&who)), w!("Aru"), MB_YESNOCANCEL | MB_ICONQUESTION | MB_DEFBUTTON3 | MB_SETFOREGROUND | MB_TOPMOST) };
                match answer {
                    IDYES => {}
                    IDNO => {
                        if !start_new(&data) {
                            let text = w!("Some of the old data couldn't be deleted. If another Aru is open, quit it, then open this one again.");
                            unsafe { MessageBoxW(None, text, w!("Aru"), MB_OK | MB_ICONERROR | MB_SETFOREGROUND | MB_TOPMOST) };
                            return false;
                        }
                    }
                    _ => return false,
                }
            }
        }
        if by_making_it {
            let _ = mark.parent().map(std::fs::create_dir_all);
            let _ = std::fs::write(mark, "");
        } else {
            let _ = std::fs::remove_file(mark);
        }
        true
    }

    /// Everything the earlier Aru kept. True once its database is gone.
    fn start_new(data: &Path) -> bool {
        forget_sign_ins();
        for name in ["aru.db", "aru.db-wal", "aru.db-shm"] {
            let _ = std::fs::remove_file(data.join(name));
        }
        let _ = std::fs::remove_dir_all(data);
        // What its windows kept.
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let _ = std::fs::remove_dir_all(PathBuf::from(local).join("dev.aru.app"));
        }
        let gone = ["aru.db", "aru-copy.db", "aru-damaged.db"].iter().all(|f| !data.join(f).exists());
        gone && saved_sign_ins().is_empty()
    }

    /// The names of Aru's entries in Credential Manager, as secrets.rs makes them.
    fn saved_sign_ins() -> Vec<HSTRING> {
        let (mut n, mut list) = (0u32, std::ptr::null_mut::<*mut CREDENTIALW>());
        // SAFETY: Windows fills in a list of `n` entries, freed once read.
        unsafe {
            if CredEnumerateW(w!("default.dev.aru.app/*"), None, &mut n, &mut list).is_err() {
                return vec![]; // none
            }
            let names = std::slice::from_raw_parts(list, n as usize).iter().map(|c| HSTRING::from_wide((**c).TargetName.as_wide())).collect();
            CredFree(list as *const _);
            names
        }
    }

    pub fn forget_sign_ins() {
        for name in saved_sign_ins() {
            let _ = unsafe { CredDeleteW(&name, windows::Win32::Security::Credentials::CRED_TYPE_GENERIC, None) };
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn finds_a_sign_in_as_secrets_saves_it() {
            let name = format!("leftover-test-{:x}", rand::random::<u32>());
            crate::secrets::write(&name, "x").unwrap();
            let there = || super::saved_sign_ins().iter().any(|n| n.to_string_lossy().ends_with(&name));
            assert!(there());
            crate::secrets::delete(&name).unwrap();
            assert!(!there());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_only_about_data_that_is_someones() {
        let dir = std::env::temp_dir().join(format!("aru-left-{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("aru.db");
        assert_eq!(found(&db), None);
        let c = crate::db::open(&db).unwrap();
        assert_eq!(found(&db), None);
        c.execute("INSERT INTO notes(body, pinned, updated) VALUES ('x', 0, 1)", []).unwrap();
        assert_eq!(found(&db), Some(vec![]));
        c.execute("INSERT INTO accounts(email, added_at, color) VALUES ('sam@example.com', 1, '#fff')", []).unwrap();
        assert_eq!(found(&db), Some(vec!["s…@example.com".to_string()]));
        drop(c);
        std::fs::write(&db, "not a database at all, but long enough to be looked at").unwrap();
        assert_eq!(found(&db), Some(vec![]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn another_version_in_its_place_is_not_new() {
        let note = std::env::temp_dir().join(format!("aru-replaced-{:x}", rand::random::<u64>()));
        assert!(!just_replaced(&note));
        std::fs::write(&note, "").unwrap();
        assert!(just_replaced(&note));
        assert!(!just_replaced(&note), "counts once");
        std::fs::write(&note, "").unwrap();
        std::fs::File::options().write(true).open(&note).unwrap().set_modified(std::time::SystemTime::now() - SOON * 2).unwrap();
        assert!(!just_replaced(&note), "an installer that was given up on");
    }

    #[test]
    fn the_question_gives_no_address_away() {
        let q = question(&[hint("sam@example.com"), hint("Élodie@example.org"), hint("odd")]);
        assert!(q.contains("s…@example.com, É…@example.org, o…"), "{q}");
        assert!(!q.contains("sam"));
        assert!(!question(&[]).contains("Accounts"));
    }
}
