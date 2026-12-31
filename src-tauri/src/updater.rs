//! Keeping Aru up to date by itself.
//!
//! Every release on GitHub carries a `latest.json` (version, notes, installer
//! URL and a minisign signature made with the release key; the public half is
//! in tauri.conf.json). Aru checks it a minute after starting and then every
//! half hour (by the wall clock, so sleep doesn't stall it), downloads a newer installer in the background and verifies its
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
//! The Microsoft Store build (MSIX) skips all of this: the Store updates it
//! (store_update.rs).

use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::life::log;

const FIRST_CHECK: Duration = Duration::from_secs(60);
/// Wall-clock gap between checks. Timed by the clock on the wall, not a
/// sleeping timer: a laptop that mostly sleeps barely advances a monotonic
/// timer, so a long sleep() could take days of use to fire.
const CHECK_EVERY_SECS: i64 = 30 * 60;
/// How often to look at the clock.
const CLOCK_TICK: Duration = Duration::from_secs(5 * 60);
const IDLE_TICK: Duration = Duration::from_secs(60);
const APPLY_WHEN_IDLE_SECS: u64 = 15 * 60;

const REPO: &str = "aryamthecodebreaker/aru";

/// A downloaded, verified update waiting to be installed, and a newer release
/// that can only be downloaded by hand.
#[derive(Default)]
pub struct Pending {
    ready: Mutex<Option<(Update, Vec<u8>)>>,
    manual: Mutex<Option<Manual>>,
    // Manual and scheduled checks share one download. Installation also takes
    // this guard so a check cannot race a failed install and refill the slot.
    operation: tokio::sync::Mutex<()>,
}

impl Pending {
    fn begin(&self) -> Result<tokio::sync::MutexGuard<'_, ()>, String> {
        self.operation.try_lock().map_err(|_| "An update is already in progress.".to_owned())
    }
}

#[derive(Clone, PartialEq, Serialize)]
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
    let ready = p.ready.lock().ok().and_then(|p| p.as_ref().map(|(u, _)| u.version.clone()));
    let manual = if ready.is_some() { None } else { p.manual.lock().ok().and_then(|m| m.clone()) };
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
    Some(Manual { version: r.tag_name.strip_prefix('v').unwrap_or(&r.tag_name).to_owned(), url: r.html_url })
}

/// Time for another check? `last` is the wall-clock time of the last one.
/// A clock that jumped backwards (time zone fix, dead CMOS) also counts.
fn due(last: i64, now: i64) -> bool {
    last == i64::MIN || now < last || now.saturating_sub(last) >= CHECK_EVERY_SECS
}

/// Whether this build updates itself (installed NSIS builds only).
fn enabled() -> bool {
    !cfg!(debug_assertions) && !crate::startup::packaged()
}

pub fn start(app: &AppHandle) {
    #[cfg(windows)]
    if crate::startup::packaged() {
        return crate::store_update::start(app);
    }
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
                let app = a.clone();
                let task = tauri::async_runtime::spawn(async move {
                    let pending = app.state::<Pending>();
                    let guard = pending.begin()?;
                    check(&app, guard).await
                });
                let why = match task.await {
                    Ok(Ok(())) => None,
                    Ok(Err(e)) => Some(e),
                    Err(e) => Some(e.to_string()),
                };
                if let Some(e) = why {
                    log(&format!("update check didn't finish; trying again later ({e})"));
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
            let ready = a.state::<Pending>().ready.lock().is_ok_and(|p| p.is_some());
            if ready && installs_quietly() && nobody_there(&a) {
                log("PC idle; installing the downloaded update");
                if let Err(e) = install(&a) {
                    log(&format!("update could not be installed: {e}"));
                }
            }
        })
        .expect("spawn update thread");
}

/// Whether Aru can restart without anyone noticing.
pub fn nobody_there(app: &AppHandle) -> bool {
    // A running timer waits: it would survive the restart, but a focus block
    // finishing during an install is easy to miss.
    let timing = app.state::<crate::AppState>().timers.lock().is_ok_and(|t| t.running());
    // No input for a while isn't "away" if a film or a call is playing: don't
    // pop an installer over it.
    !timing && crate::system::screentime::idle_secs() >= APPLY_WHEN_IDLE_SECS && !crate::system::media::now_playing(false).is_some_and(|m| m.playing)
}

/// Whether this copy is where it stays. On a Mac it can run straight from the
/// .dmg, where nothing can be replaced.
fn in_place() -> bool {
    std::env::current_exe().is_ok_and(|exe| crate::startup::installed_location(&exe.display().to_string()))
}

/// Whether the user may put another Aru.app in the place of the one `exe` is in.
#[cfg(any(target_os = "macos", all(test, unix)))]
fn own_app(exe: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    // Aru.app/Contents/MacOS/aru: the app itself, and the folder it's in.
    exe.ancestors().skip(3).take(2).all(|dir| {
        std::ffi::CString::new(dir.as_os_str().as_bytes()).is_ok_and(|d| {
            // SAFETY: a terminated string that outlives the call.
            unsafe { libc::access(d.as_ptr(), libc::W_OK | libc::X_OK) == 0 }
        })
    })
}

/// Whether a downloaded update may install by itself while the computer is
/// idle. A Linux .deb install asks for the admin password (pkexec), and so
/// does a Mac when someone else put Aru in Applications: those wait for the
/// user to click "Update" on the notch instead of greeting them with a
/// password prompt when they come back.
fn installs_quietly() -> bool {
    #[cfg(target_os = "linux")]
    {
        !matches!(tauri::utils::platform::bundle_type(), Some(tauri::utils::config::BundleType::Deb))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::current_exe().is_ok_and(|exe| own_app(&exe))
    }
    #[cfg(windows)]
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
    // The background check may be downloading a new version right now: wait for
    // it and report what it found, rather than fail.
    let pending = app.state::<Pending>();
    let guard = pending.operation.lock().await;
    check(&app, guard).await?;
    Ok(status(&app))
}

// Return true only when a newly discovered manual release needs an alert.
// A confirmed current release clears an old offer. A failed lookup does not.
fn reconcile_manual(known: &mut Option<Manual>, rel: &Manual, current: &str) -> Result<bool, String> {
    if parse_version(&rel.version).is_none() || rel.version.contains(['-', '+', 'v']) {
        return Err("Couldn’t read the latest stable version. Try again later.".into());
    }
    if !is_newer(&rel.version, current) {
        *known = None;
        return Ok(false);
    }
    let notify = known.as_ref().is_none_or(|m| m.version != rel.version);
    *known = Some(rel.clone());
    Ok(notify)
}

/// `_guard` keeps an install or another check from running meanwhile.
async fn check(app: &AppHandle, _guard: tokio::sync::MutexGuard<'_, ()>) -> Result<(), String> {
    let st = app.state::<Pending>();
    let rel = match signed(app).await {
        Signed::Ready => return Ok(()),
        // Known already, so there's nothing left to ask GitHub, whose answers
        // are limited per network.
        Signed::ByHand(version) => Some(release_page(version)),
        // See if GitHub has a newer release anyway. Not being told, on a
        // network over that limit, is no reason to say it can't be reached.
        Signed::Current => latest_release(app).await.or_else(|| Some(release_page(app.package_info().version.to_string()))),
        Signed::None => latest_release(app).await,
    };
    let Some(rel) = rel else {
        return Err("Couldn't reach GitHub. Check your connection and try again.".into());
    };
    let current = app.package_info().version.to_string();
    if st.ready.lock().is_ok_and(|p| p.is_some()) {
        return Ok(());
    }
    let (notify, changed) = {
        let mut known = st.manual.lock().map_err(|e| e.to_string())?;
        let before = known.clone();
        let notify = reconcile_manual(&mut known, &rel, &current)?;
        (notify, before != *known)
    };
    if notify {
        log(&format!("v{} is out but can't update by itself; asking the user to download it", rel.version));
        // A new download would only be opened from its disk image again.
        let how = if in_place() { "Open the notch and click it to download" } else { "Drag Aru to Applications and open it there, and it updates itself" };
        crate::notch::alert(app, "update", format!("Aru v{} is out", rel.version), how, None);
    }
    if changed {
        let _ = app.emit("update:status", status(app));
    }
    Ok(())
}

enum Signed {
    /// Downloaded, now or earlier.
    Ready,
    /// This version is out, but Aru can't put it in place itself.
    #[cfg_attr(windows, allow(dead_code))]
    ByHand(String),
    /// The newest release has nothing newer.
    Current,
    /// It couldn't be found out or downloaded.
    None,
}

fn release_page(version: String) -> Manual {
    Manual { url: format!("https://github.com/{REPO}/releases/tag/v{version}"), version }
}

/// Forgets a downloaded update. True if there was one.
fn withdraw<T>(ready: &Mutex<Option<T>>) -> bool {
    ready.lock().is_ok_and(|mut r| r.take().is_some())
}

/// The signed path.
async fn signed(app: &AppHandle) -> Signed {
    let updater = match app.updater() {
        Ok(u) => u,
        Err(e) => {
            log(&format!("updater unavailable: {e}"));
            return Signed::None;
        }
    };
    let update = match updater.check().await {
        Ok(Some(u)) => u,
        Ok(None) => {
            // Taken back since it was downloaded: it must not install itself.
            if withdraw(&app.state::<Pending>().ready) {
                log("the downloaded update was withdrawn; dropping it");
                let _ = app.emit("update:status", status(app));
            }
            return Signed::Current;
        }
        Err(e) => {
            log(&format!("update check failed: {e}"));
            return Signed::None;
        }
    };
    let already = app.state::<Pending>().ready.lock().ok().and_then(|p| p.as_ref().map(|(u, _)| u.version.clone()));
    if already.as_deref() == Some(update.version.as_str()) {
        return Signed::Ready;
    }
    // Or it would fetch the whole file and fail again every half hour.
    #[cfg(target_os = "linux")]
    if !crate::system::linux::can_replace_itself() {
        log(&format!("update {} found, but this copy can't be written to", update.version));
        return Signed::ByHand(update.version);
    }
    #[cfg(target_os = "macos")]
    if !in_place() {
        log(&format!("update {} found, but Aru runs from its disk image", update.version));
        return Signed::ByHand(update.version);
    }
    log(&format!("update {} found; downloading", update.version));
    // download() verifies the signature against the public key before it returns.
    match update.download(|_, _| {}, || {}).await {
        Ok(bytes) => {
            let version = update.version.clone();
            let state = app.state::<Pending>();
            let Ok(mut ready) = state.ready.lock() else { return Signed::None };
            *ready = Some((update, bytes));
            drop(ready);
            if let Ok(mut manual) = state.manual.lock() {
                *manual = None;
            }
            log(&format!("update {version} downloaded and verified"));
            let _ = app.emit("update:status", status(app));
            Signed::Ready
        }
        Err(e) => {
            log(&format!("update download failed: {e}"));
            Signed::None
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
    text.trim().parse::<i64>().is_ok_and(|t| chrono::Utc::now().timestamp().abs_diff(t) < 600)
}

/// Run the downloaded installer. On Windows this ends Aru; the installer
/// starts it again when it's done.
pub fn install(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<Pending>();
    let _guard = state.begin()?;
    let taken = state.ready.lock().map_err(|e| e.to_string())?.take();
    let Some((update, bytes)) = taken else { return Err("No update is ready yet.".into()) };
    log(&format!("installing update {}", update.version));
    // The installer starts Aru again with no arguments; this note tells that
    // copy to come back quietly (notch only) rather than open its window.
    if let Ok(dir) = app.path().app_data_dir() {
        let _ = std::fs::write(dir.join(QUIET_RELAUNCH), chrono::Utc::now().timestamp().to_string());
    }
    #[cfg(target_os = "macos")]
    crate::secrets::before_update();
    // On Windows the installer ends this process itself.
    crate::commands::write_screentime(&app.state::<crate::AppState>());
    if let Err(e) = update.install(bytes) {
        if let Ok(dir) = app.path().app_data_dir() {
            let _ = std::fs::remove_file(dir.join(QUIET_RELAUNCH));
        }
        // install consumed the bytes. Tell every open view to offer a new
        // check instead of retrying a package that is no longer there.
        let _ = app.emit("update:status", status(app));
        return Err(e.to_string());
    }
    // Reached only where install doesn't exit the process itself.
    #[cfg(target_os = "macos")]
    match crate::secrets::update_installed() {
        Ok(()) => log("saved sign-ins handed to the new version"),
        Err(e) => log(&format!("saved sign-ins not handed over, so the Mac will ask once: {e}")),
    }
    #[cfg(target_os = "linux")]
    crate::system::linux::restore_env();
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Someone else's copy would need an administrator's password.
    #[cfg(unix)]
    #[test]
    fn installs_by_itself_only_over_an_app_of_your_own() {
        use std::os::unix::fs::PermissionsExt;
        // Nothing is closed to root.
        if unsafe { libc::geteuid() } == 0 {
            return;
        }
        let apps = std::env::temp_dir().join(format!("aru-apps-{}", rand::random::<u64>()));
        let app = apps.join("Aru.app");
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        let exe = app.join("Contents/MacOS/aru");
        assert!(own_app(&exe));
        for shut in [&app, &apps] {
            std::fs::set_permissions(shut, std::fs::Permissions::from_mode(0o555)).unwrap();
            assert!(!own_app(&exe), "{}", shut.display());
            std::fs::set_permissions(shut, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::remove_dir_all(&apps).unwrap();
    }

    #[test]
    fn checks_by_wall_clock() {
        assert!(due(i64::MIN, 0));
        assert!(!due(1000, 1000 + 60));
        assert!(due(1000, 1000 + CHECK_EVERY_SECS));
        assert!(due(1000, 500));
    }

    #[test]
    fn checks_survive_extreme_clock_changes() {
        assert!(due(i64::MIN + 1, i64::MAX));
        assert!(due(i64::MAX, i64::MIN));
        assert!(!due(100, 100 + CHECK_EVERY_SECS - 1));
    }

    #[test]
    fn a_second_operation_cannot_race_a_download_or_install() {
        let state = Pending::default();
        let first = state.begin().unwrap();
        assert!(state.begin().is_err());
        drop(first);
        assert!(state.begin().is_ok());
    }

    #[test]
    fn a_withdrawn_update_is_forgotten() {
        let ready = Mutex::new(Some("0.3.12"));
        assert!(withdraw(&ready));
        assert!(ready.lock().unwrap().is_none());
        assert!(!withdraw(&ready));
    }

    fn release(version: &str) -> Manual {
        release_page(version.to_owned())
    }

    #[test]
    fn fallback_notifies_once_per_version_and_clears_stale_offers() {
        let mut known = None;
        let current = "0.3.11";
        let next = release("0.3.12");
        assert!(reconcile_manual(&mut known, &next, current).unwrap());
        assert!(!reconcile_manual(&mut known, &next, current).unwrap());
        assert!(reconcile_manual(&mut known, &release("0.4.0"), current).unwrap());
        assert_eq!(known.as_ref().unwrap().version, "0.4.0");
        assert!(!reconcile_manual(&mut known, &release(current), current).unwrap());
        assert!(known.is_none());
        assert!(!reconcile_manual(&mut known, &release("0.3.10"), current).unwrap());
        assert!(known.is_none());
    }

    #[test]
    fn bad_metadata_never_claims_success_or_discards_a_known_offer() {
        let mut known = Some(release("0.3.12"));
        for bad in ["", "nightly", "4.z.0", "1..3", "4.0.", "1.2.3.4.5", "1.0.0-beta.1", "18446744073709551616.0.0"] {
            assert!(reconcile_manual(&mut known, &release(bad), "0.3.11").is_err(), "{bad}");
            assert_eq!(known.as_ref().unwrap().version, "0.3.12");
        }
    }

    #[test]
    fn relaunch_marker_is_single_use_and_invalid_timestamps_are_harmless() {
        let dir = std::env::temp_dir().join(format!("aru-relaunch-{}", rand::random::<u64>()));
        std::fs::create_dir(&dir).unwrap();
        let marker = dir.join(QUIET_RELAUNCH);
        let now = chrono::Utc::now().timestamp();
        for value in ["bad".to_owned(), i64::MIN.to_string(), (now - 601).to_string()] {
            std::fs::write(&marker, value).unwrap();
            assert!(!take_quiet_relaunch(&dir));
            assert!(!marker.exists());
        }
        std::fs::write(&marker, now.to_string()).unwrap();
        assert!(take_quiet_relaunch(&dir));
        assert!(!take_quiet_relaunch(&dir));
        std::fs::remove_dir(dir).unwrap();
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
