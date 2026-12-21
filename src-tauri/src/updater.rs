//! Keeping Aru up to date by itself.
//!
//! Every release on GitHub carries a `latest.json` (version, notes, installer
//! URL and a minisign signature made with the release key; the public half is
//! in tauri.conf.json). Aru checks it a minute after starting and then every
//! two hours (by the wall clock, so sleep doesn't stall it), downloads a newer installer in the background and verifies its
//! signature. The update is applied when the user clicks "Update" on the
//! notch, or by itself once the PC has been idle for 15 minutes: the installer
//! runs with a small progress bar and starts Aru again.
//!
//! Fallback: Aru also asks GitHub's releases API for the newest version on
//! its own. If that is newer but no signed update could be downloaded (the
//! manifest is missing, or its signature doesn't match because the signing
//! key changed), the notch shows "vX available" and an alert, and a click
//! opens the release page to download it by hand.
//!
//! The Microsoft Store build (MSIX) skips all of this: the Store updates it.

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::life::log;

const FIRST_CHECK: Duration = Duration::from_secs(60);
/// Wall-clock gap between checks. Timed by the clock on the wall, not a
/// sleeping timer: a laptop that mostly sleeps barely advances a monotonic
/// timer, so a 6-hour sleep() could take days of use to fire.
const CHECK_EVERY_SECS: i64 = 2 * 60 * 60;
/// How often to look at the clock.
const CLOCK_TICK: Duration = Duration::from_secs(5 * 60);
const IDLE_TICK: Duration = Duration::from_secs(60);
const APPLY_WHEN_IDLE_SECS: u64 = 15 * 60;

const REPO: &str = "aryamthecodebreaker/aru";

/// A downloaded, verified update waiting to be installed, and a newer release
/// that can only be downloaded by hand.
#[derive(Default)]
pub struct Pending(Mutex<Option<(Update, Vec<u8>)>>, Mutex<Option<Manual>>);

#[derive(Clone, Serialize)]
pub struct Manual {
    pub version: String,
    pub url: String,
}

#[derive(Clone, Serialize)]
pub struct Status {
    /// The version running now.
    pub current: String,
    /// A newer version that is downloaded and ready to install.
    pub ready: Option<String>,
    /// A newer release that couldn't update automatically.
    pub manual: Option<Manual>,
}

pub fn status(app: &AppHandle) -> Status {
    let p = app.state::<Pending>();
    let ready = p.0.lock().ok().and_then(|p| p.as_ref().map(|(u, _)| u.version.clone()));
    let manual = if ready.is_some() { None } else { p.1.lock().ok().and_then(|m| m.clone()) };
    Status { current: app.package_info().version.to_string(), ready, manual }
}

/// "v1.2.3" or "1.2.3.4-beta" -> up to four numbers. None when a present
/// segment isn't a number or there are more than four.
pub fn parse_version(v: &str) -> Option<(u64, u64, u64, u64)> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next()?;
    let mut parts = [0; 4];
    let mut count = 0;
    for segment in core.split('.') {
        if count == parts.len() {
            return None;
        }
        parts[count] = segment.parse().ok()?;
        count += 1;
    }
    (count > 0).then_some((parts[0], parts[1], parts[2], parts[3]))
}

/// A `-` before any `+build` makes it a prerelease: lower than the same core.
fn is_prerelease(v: &str) -> bool {
    v.trim().trim_start_matches('v').split('+').next().unwrap_or_default().contains('-')
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(l), Some(c)) if l != c => l > c,
        (Some(_), Some(_)) => !is_prerelease(latest) && is_prerelease(current),
        _ => false,
    }
}

/// The newest release on GitHub, straight from the API (no signature).
async fn latest_release(app: &AppHandle) -> Option<Manual> {
    #[derive(serde::Deserialize)]
    struct Rel {
        tag_name: String,
        html_url: String,
    }
    let http = app.state::<crate::AppState>().http.clone();
    let r = http
        .get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json::<Rel>()
        .await
        .ok()?;
    Some(Manual { version: r.tag_name.trim_start_matches('v').to_string(), url: r.html_url })
}

/// Time for another check? `last` is the wall-clock time of the last one.
/// A clock that jumped backwards (time zone fix, dead CMOS) also counts.
fn due(last: i64, now: i64) -> bool {
    last == i64::MIN || now - last >= CHECK_EVERY_SECS || now < last
}

/// Whether this build updates itself (installed NSIS builds only).
fn enabled() -> bool {
    !cfg!(debug_assertions) && !crate::startup::packaged()
}

pub fn start(app: &AppHandle) {
    if !enabled() {
        return;
    }
    let a = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK).await;
        let mut last = i64::MIN;
        loop {
            let now = chrono::Utc::now().timestamp();
            if due(last, now) {
                last = now;
                let task = tauri::async_runtime::spawn(check(a.clone()));
                if !matches!(task.await, Ok(Ok(()))) {
                    log("update check didn't finish; trying again later");
                }
            }
            tokio::time::sleep(CLOCK_TICK).await;
        }
    });
    let a = app.clone();
    std::thread::Builder::new()
        .name("aru-update-idle".into())
        .spawn(move || loop {
            std::thread::sleep(IDLE_TICK);
            let ready = a.state::<Pending>().0.lock().is_ok_and(|p| p.is_some());
            // No input for a while isn't "away" if a film or a call is
            // playing: don't pop an installer over it.
            // A running timer waits too: it would survive the restart, but a
            // focus block finishing during an install is easy to miss.
            let timing = a.state::<crate::AppState>().timers.lock().is_ok_and(|t| t.running());
            if ready && !timing && installs_quietly() && crate::system::screentime::idle_secs() >= APPLY_WHEN_IDLE_SECS && !crate::system::media::now_playing(false).is_some_and(|m| m.playing) {
                log("PC idle; installing the downloaded update");
                if let Err(e) = install(&a) {
                    log(&format!("update could not be installed: {e}"));
                }
            }
        })
        .expect("spawn update thread");
}

/// Whether a downloaded update may install by itself while the computer is
/// idle. A Linux .deb install asks for the admin password (pkexec), so it
/// waits for the user to click "Update" on the notch instead of greeting
/// them with a password prompt when they come back.
fn installs_quietly() -> bool {
    #[cfg(target_os = "linux")]
    {
        !matches!(tauri::utils::platform::bundle_type(), Some(tauri::utils::config::BundleType::Deb))
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

/// "Check for updates" on the notch: look now instead of waiting for the
/// next scheduled check. Err when this copy can't update itself or GitHub
/// couldn't be reached, so "up to date" is never shown by mistake.
pub async fn check_now(app: AppHandle) -> Result<Status, String> {
    if crate::startup::packaged() {
        return Err("The Microsoft Store keeps this copy up to date.".into());
    }
    if cfg!(debug_assertions) {
        return Err("Development builds don't update.".into());
    }
    check(app.clone()).await?;
    Ok(status(&app))
}

async fn check(app: AppHandle) -> Result<(), String> {
    if signed(&app).await {
        return Ok(());
    }
    // No signed update came through: see if GitHub has a newer release anyway.
    let Some(rel) = latest_release(&app).await else {
        return Err("Couldn't reach GitHub. Check your connection and try again.".into());
    };
    let current = app.package_info().version.to_string();
    if !is_newer(&rel.version, &current) {
        return Ok(());
    }
    let st = app.state::<Pending>();
    if st.0.lock().is_ok_and(|p| p.is_some()) {
        return Ok(());
    }
    let known = st.1.lock().ok().and_then(|m| m.as_ref().map(|m| m.version.clone()));
    if known.as_deref() == Some(rel.version.as_str()) {
        return Ok(());
    }
    log(&format!("v{} is out but can't update by itself; asking the user to download it", rel.version));
    if let Ok(mut m) = st.1.lock() {
        *m = Some(rel.clone());
    }
    crate::notch::alert(&app, "update", format!("Aru v{} is out", rel.version), "Open the notch and click it to download", None);
    let _ = app.emit("update:status", status(&app));
    Ok(())
}

/// The signed path. True when an update is downloaded (now or earlier).
async fn signed(app: &AppHandle) -> bool {
    let updater = match app.updater() {
        Ok(u) => u,
        Err(e) => {
            log(&format!("updater unavailable: {e}"));
            return false;
        }
    };
    let update = match updater.check().await {
        Ok(Some(u)) => u,
        Ok(None) => return app.state::<Pending>().0.lock().is_ok_and(|p| p.is_some()),
        Err(e) => {
            log(&format!("update check failed: {e}"));
            return false;
        }
    };
    let already = app.state::<Pending>().0.lock().ok().and_then(|p| p.as_ref().map(|(u, _)| u.version.clone()));
    if already.as_deref() == Some(update.version.as_str()) {
        return true;
    }
    log(&format!("update {} found; downloading", update.version));
    // download() verifies the signature against the public key before it returns.
    match update.download(|_, _| {}, || {}).await {
        Ok(bytes) => {
            let version = update.version.clone();
            if let Ok(mut p) = app.state::<Pending>().0.lock() {
                *p = Some((update, bytes));
            }
            log(&format!("update {version} downloaded and verified"));
            let _ = app.emit("update:status", status(app));
            true
        }
        Err(e) => {
            log(&format!("update download failed: {e}"));
            false
        }
    }
}

const QUIET_RELAUNCH: &str = "relaunch-quiet";

/// Whether this start is the installer bringing Aru back after an update
/// (in the last ten minutes). Reading it clears it.
pub fn take_quiet_relaunch(data_dir: &std::path::Path) -> bool {
    let p = data_dir.join(QUIET_RELAUNCH);
    let Ok(text) = std::fs::read_to_string(&p) else { return false };
    let _ = std::fs::remove_file(&p);
    text.trim().parse::<i64>().is_ok_and(|t| (chrono::Utc::now().timestamp() - t).abs() < 600)
}

/// Run the downloaded installer. On Windows this ends Aru; the installer
/// starts it again when it's done.
pub fn install(app: &AppHandle) -> Result<(), String> {
    let taken = app.state::<Pending>().0.lock().map_err(|e| e.to_string())?.take();
    let Some((update, bytes)) = taken else { return Err("No update is ready yet.".into()) };
    log(&format!("installing update {}", update.version));
    // The installer starts Aru again with no arguments; this note tells that
    // copy to come back quietly (notch only) rather than open its window.
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = std::fs::write(dir.join(QUIET_RELAUNCH), chrono::Utc::now().timestamp().to_string());
    }
    if let Err(e) = update.install(bytes) {
        if let Ok(dir) = app.path().app_data_dir() {
            let _ = std::fs::remove_file(dir.join(QUIET_RELAUNCH));
        }
        return Err(e.to_string());
    }
    // Reached only where install doesn't exit the process itself.
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_by_wall_clock() {
        assert!(due(i64::MIN, 0));
        assert!(!due(1000, 1000 + 60));
        assert!(due(1000, 1000 + CHECK_EVERY_SECS));
        assert!(due(1000, 500));
    }

    #[test]
    fn versions_compare() {
        assert!(is_newer("v0.2.2", "0.2.1"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("v0.2.1", "0.2.1"));
        assert!(!is_newer("0.2.0", "0.2.1"));
        assert!(!is_newer("nightly", "0.2.1"));
        assert_eq!(parse_version("v1.2.3-beta.1"), Some((1, 2, 3, 0)));
        assert_eq!(parse_version("1.2.3.4"), Some((1, 2, 3, 4)));
        assert_eq!(parse_version("1.abc.3"), None);
        assert_eq!(parse_version("1.2.3.4.5"), None);
        assert!(is_newer("1.2.3.4", "1.2.3.3"));
        assert!(is_newer("1.2.3", "1.2.3-beta.1"));
        assert!(!is_newer("1.2.3-beta.1", "1.2.3"));
        assert!(is_newer("1.2.3-beta.1", "1.2.2"));
        assert!(!is_newer("1.abc.3", "0.9.9"));
    }
}
