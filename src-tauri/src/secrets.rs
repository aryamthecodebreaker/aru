//! Windows Credential Manager wrapper. Secrets are only ever read by Rust;
//! no command returns a secret to the webview.

use keyring::Entry;

const PREFIX: &str = "dev.aru.app/";

fn entry(name: &str) -> Result<Entry, String> {
    if name.is_empty() || name.len() > 200 {
        return Err("invalid credential name".into());
    }
    Entry::new(&format!("{PREFIX}{name}"), "default")
        .map_err(|_| "Windows Credential Manager is unavailable".to_string())
}

pub fn read(name: &str) -> Option<String> {
    entry(name).ok()?.get_password().ok().filter(|s| !s.is_empty())
}

pub fn write(name: &str, secret: &str) -> Result<(), String> {
    if secret.is_empty() || secret.len() > 65_536 {
        return Err("invalid secret".into());
    }
    entry(name)?
        .set_password(secret)
        .map_err(|_| "could not save to Windows Credential Manager".to_string())
}

pub fn delete(name: &str) -> Result<(), String> {
    match entry(name)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("could not delete credential".into()),
    }
}
