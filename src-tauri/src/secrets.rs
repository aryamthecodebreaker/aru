//! Windows Credential Manager / macOS Keychain / Linux Secret Service wrapper. Secrets are only ever read by Rust;
//! no command returns a secret to the webview.

use keyring::Entry;

const PREFIX: &str = "dev.aru.app/";

#[cfg(target_os = "macos")]
const STORE: &str = "the macOS Keychain";
#[cfg(target_os = "linux")]
const STORE: &str = "your keyring (GNOME Keyring or KWallet)";
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
const STORE: &str = "Windows Credential Manager";

fn entry(name: &str) -> Result<Entry, String> {
    if name.is_empty() || name.len() > 200 {
        return Err("invalid credential name".into());
    }
    Entry::new(&format!("{PREFIX}{name}"), "default")
        .map_err(|_| format!("{STORE} is unavailable"))
}

pub fn read(name: &str) -> Option<String> {
    try_read(name).ok().flatten()
}

/// What to say when an account's sign-in couldn't be read (a locked keyring,
/// or none running): it's still there, so nothing needs setting up again.
pub fn unreadable() -> String {
    format!("Couldn't read this account's sign-in from {STORE}. Unlock it and Aru tries again by itself.")
}

/// Preserve keychain errors for callers that distinguish missing credentials.
pub fn try_read(name: &str) -> Result<Option<String>, String> {
    match entry(name)?.get_password() {
        Ok(value) => Ok(Some(value).filter(|s| !s.is_empty())),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err(format!("could not read from {STORE}")),
    }
}

pub fn write(name: &str, secret: &str) -> Result<(), String> {
    if secret.is_empty() || secret.len() > 65_536 {
        return Err("invalid secret".into());
    }
    entry(name)?
        .set_password(secret)
        .map_err(|_| format!("could not save to {STORE}"))
}

pub fn delete(name: &str) -> Result<(), String> {
    match entry(name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("could not delete credential".into()),
    }
}
