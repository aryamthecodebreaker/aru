//! Windows Credential Manager / macOS Keychain / Linux Secret Service wrapper. Secrets are only ever read by Rust;
//! no command returns a secret to the webview.

#[cfg(target_os = "macos")]
use mac::{delete_saved, read_saved, write_saved};
#[cfg(target_os = "macos")]
pub use mac::{adopt, before_update, saved_state, update_installed};

const PREFIX: &str = "dev.aru.app/";

#[cfg(target_os = "macos")]
const STORE: &str = "the macOS Keychain";
#[cfg(target_os = "linux")]
const STORE: &str = "your keyring (GNOME Keyring or KWallet)";
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const STORE: &str = "Windows Credential Manager";

fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 200 {
        return Err("invalid credential name".into());
    }
    Ok(())
}

/// Runs something that can wait for as long as nobody types a password: a
/// locked keyring asks for one first. The async runtime has one thread for
/// each processor, and with all of them waiting here nothing else in Aru went
/// on, not even opening the notch. So it's told to use another meanwhile.
pub(crate) fn patiently<T>(f: impl FnOnce() -> T) -> T {
    use tokio::runtime::{Handle, RuntimeFlavor::MultiThread};
    match Handle::try_current() {
        Ok(h) if h.runtime_flavor() == MultiThread => tokio::task::block_in_place(f),
        _ => f(),
    }
}

pub fn read(name: &str) -> Option<String> {
    try_read(name).ok().flatten()
}

/// What to say when an account's sign-in couldn't be read (a locked keyring,
/// or none running): it's still there, so nothing needs setting up again.
pub fn unreadable() -> String {
    if cfg!(target_os = "macos") {
        return format!("Aru wasn't allowed to read this account's sign-in from {STORE}. Quit and reopen Aru, type your Mac's password when it asks and choose Always Allow.");
    }
    format!("Couldn't read this account's sign-in from {STORE}. Unlock it and Aru tries again by itself.")
}

/// Preserve keychain errors for callers that distinguish missing credentials.
pub fn try_read(name: &str) -> Result<Option<String>, String> {
    check_name(name)?;
    patiently(|| read_saved(name)).map(|v| v.filter(|s| !s.is_empty()))
}

pub fn write(name: &str, secret: &str) -> Result<(), String> {
    if secret.is_empty() || secret.len() > 65_536 {
        return Err("invalid secret".into());
    }
    check_name(name)?;
    patiently(|| write_saved(name, secret))
}

pub fn delete(name: &str) -> Result<(), String> {
    check_name(name)?;
    patiently(|| delete_saved(name))
}

/// Saves a throwaway value, reads it back and deletes it (`aru --diagnose`).
pub fn round_trip() -> Result<bool, String> {
    let name = "diagnose-check";
    #[cfg(target_os = "macos")]
    return mac::round_trip(name);
    #[cfg(not(target_os = "macos"))]
    {
        write(name, "ok")?;
        let back = read(name);
        delete(name)?;
        Ok(back.as_deref() == Some("ok"))
    }
}

#[cfg(not(target_os = "macos"))]
use one_each::{delete_saved, read_saved, write_saved};

/// Windows and Linux: one entry per sign-in.
#[cfg(not(target_os = "macos"))]
mod one_each {
    use super::{PREFIX, STORE};
    use keyring::{Entry, Error};

    fn entry(name: &str) -> Result<Entry, String> {
        Entry::new(&format!("{PREFIX}{name}"), "default").map_err(|_| format!("{STORE} is unavailable"))
    }

    pub fn read_saved(name: &str) -> Result<Option<String>, String> {
        match entry(name)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(Error::NoEntry) => Ok(None),
            Err(_) => Err(format!("could not read from {STORE}")),
        }
    }

    pub fn write_saved(name: &str, secret: &str) -> Result<(), String> {
        entry(name)?.set_password(secret).map_err(|_| format!("could not save to {STORE}"))
    }

    pub fn delete_saved(name: &str) -> Result<(), String> {
        match entry(name)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(_) => Err("could not delete credential".into()),
        }
    }
}

/// The Mac: one shared item that survives updates (see signins.rs).
#[cfg(target_os = "macos")]
mod mac {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    use std::sync::{LazyLock, Mutex};
    use std::time::{Duration, Instant};

    use security_framework::os::macos::keychain::{SecKeychain, SecPreferencesDomain};
    use security_framework::os::macos::passwords::find_generic_password;

    use super::{PREFIX, STORE};
    use crate::signins::{self, Got, Keychain, SignIns, Vault};

    const ACCOUNT: &str = "default";
    const NOT_FOUND: i32 = -25300; // errSecItemNotFound

    /// The login Keychain, under one prefix.
    struct Login(&'static str);

    const OURS: Login = Login(PREFIX);

    fn login() -> Result<SecKeychain, String> {
        SecKeychain::default_for_domain(SecPreferencesDomain::User).map_err(|_| format!("{STORE} is unavailable"))
    }

    impl Keychain for Login {
        fn get(&self, name: &str, ask: bool) -> Got {
            let Ok(keychain) = login() else { return Got::Blocked };
            let _quiet = if ask {
                None
            } else {
                match SecKeychain::disable_user_interaction() {
                    Ok(lock) => Some(lock),
                    Err(_) => return Got::Blocked,
                }
            };
            match find_generic_password(Some(&[keychain]), &format!("{}{name}", self.0), ACCOUNT) {
                Ok((value, _)) => String::from_utf8(value.to_vec()).map_or(Got::Blocked, Got::Value),
                Err(e) if e.code() == NOT_FOUND => Got::Missing,
                Err(_) => Got::Blocked,
            }
        }

        fn add(&self, name: &str, value: &str) -> Result<(), String> {
            login()?
                .add_generic_password(&format!("{}{name}", self.0), ACCOUNT, value.as_bytes())
                .map_err(|e| format!("could not save to {STORE} ({})", e.code()))
        }

        fn remove(&self, name: &str) {
            remove_item(&format!("{}{name}", self.0));
        }
    }

    /// Fails rather than show a prompt, even when the whole Keychain is locked.
    struct Unasked(Login);

    impl Keychain for Unasked {
        fn get(&self, name: &str, _ask: bool) -> Got {
            self.0.get(name, false)
        }
        fn add(&self, name: &str, value: &str) -> Result<(), String> {
            let _quiet = SecKeychain::disable_user_interaction().map_err(|e| e.to_string())?;
            self.0.add(name, value)
        }
        fn remove(&self, name: &str) {
            self.0.remove(name);
        }
    }

    /// Finds the item without its contents, which only its owner may see, and
    /// deletes it, which macOS lets any app do unasked.
    fn remove_item(service: &str) {
        use security_framework::item::{ItemClass, ItemSearchOptions, Reference, SearchResult};
        let Ok(keychain) = login() else { return };
        let found = ItemSearchOptions::new()
            .keychains(&[keychain])
            .class(ItemClass::generic_password())
            .service(service)
            .account(ACCOUNT)
            .load_refs(true)
            .search();
        for item in found.unwrap_or_default() {
            if let SearchResult::Ref(Reference::KeychainItem(item)) = item {
                item.delete();
            }
        }
    }

    static VAULT: LazyLock<Mutex<Vault<Login>>> = LazyLock::new(|| Mutex::new(Vault::new(OURS)));

    fn with<T>(f: impl FnOnce(&mut Vault<Login>) -> Result<T, String>) -> Result<T, String> {
        f(&mut VAULT.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn read_saved(name: &str) -> Result<Option<String>, String> {
        with(|v| v.read(name))
    }

    pub fn write_saved(name: &str, secret: &str) -> Result<(), String> {
        with(|v| v.write(name, secret))
    }

    pub fn delete_saved(name: &str) -> Result<(), String> {
        with(|v| v.delete(name))
    }

    pub fn before_update() {
        let _ = with(|v| {
            v.before_update();
            Ok(())
        });
    }

    /// The updater has put the new Aru.app where this one was.
    pub fn update_installed() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        with(|v| v.after_update(Box::new(move |all| hand_to(&exe, all))))
    }

    /// Runs the new version's `--adopt-signins`. The sign-ins go through a
    /// pipe: never on disk, never in the process list.
    fn hand_to(exe: &std::path::Path, all: &SignIns) -> Result<(), String> {
        let text = serde_json::to_vec(all).map_err(|e| e.to_string())?;
        let mut child = Command::new(exe)
            .arg("--adopt-signins")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let sent = child.stdin.take().ok_or("no pipe")?.write_all(&text);
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) if status.success() => return sent.map_err(|e| e.to_string()),
                Some(status) => return Err(format!("the new version couldn't save them ({status})")),
                None if Instant::now() > end => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("the new version didn't answer".into());
                }
                None => std::thread::sleep(Duration::from_millis(50)),
            }
        }
    }

    /// `aru --adopt-signins`: save the sign-ins on stdin as this version's own.
    pub fn adopt() -> Result<(), String> {
        let mut text = String::new();
        std::io::stdin().take(8 << 20).read_to_string(&mut text).map_err(|e| e.to_string())?;
        let all: SignIns = serde_json::from_str(&text).map_err(|_| "not a list of sign-ins")?;
        signins::replace(&Unasked(OURS), &all)
    }

    pub fn saved_state() -> &'static str {
        signins::state(&OURS)
    }

    pub fn round_trip(name: &str) -> Result<bool, String> {
        OURS.remove(name);
        OURS.add(name, "ok")?;
        let same = matches!(OURS.get(name, false), Got::Value(v) if v == "ok");
        OURS.remove(name);
        Ok(same)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// The real Keychain: an item laid out as 0.3.24 did moves into the
        /// shared one, and saving, reading and deleting work from there.
        #[test]
        fn an_older_sign_in_moves_over_in_the_real_keychain() {
            let k = || Login("dev.aru.test/");
            let old = "google.rt.test@example.com";
            for name in [old, "imap.b", signins::MAIN, signins::SPARE] {
                k().remove(name);
            }
            k().add(old, "one").unwrap();
            assert_eq!(Vault::new(k()).read(old).unwrap().as_deref(), Some("one"));
            assert!(matches!(k().get(old, false), Got::Missing));
            Vault::new(k()).write("imap.b", "two").unwrap();
            assert!(matches!(k().get(signins::SPARE, false), Got::Missing));
            let mut v = Vault::new(k());
            assert_eq!(v.read(old).unwrap().as_deref(), Some("one"));
            assert_eq!(v.read("imap.b").unwrap().as_deref(), Some("two"));
            v.delete(old).unwrap();
            assert_eq!(Vault::new(k()).read(old).unwrap(), None);
            k().remove(signins::MAIN);
            assert_eq!(signins::state(&k()), "none");
        }
    }
}

#[cfg(test)]
mod waiting {
    /// Two threads, both waiting for a password: a third job still gets done.
    #[test]
    fn a_locked_keyring_doesnt_stop_the_rest() {
        use std::sync::{Arc, Barrier};
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let typed = Arc::new(Barrier::new(3));
        for _ in 0..2 {
            let typed = typed.clone();
            rt.spawn(async move { super::patiently(|| typed.wait()) });
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        let (tx, rx) = std::sync::mpsc::channel();
        rt.spawn(async move { tx.send(()) });
        let went_on = rx.recv_timeout(std::time::Duration::from_secs(5));
        typed.wait();
        assert!(went_on.is_ok());
        // And without a runtime it simply runs.
        assert_eq!(super::patiently(|| 1), 1);
    }
}
