//! Updates for the Microsoft Store build.
//!
//! The Store can't replace a program while it runs, and Aru always does. So
//! once nobody is at the computer Aru asks the Store for its own update.
//! Windows then ends Aru, puts the new version in and, because Aru asked to
//! be restarted, starts it again. The same goes for an update the user starts
//! in the Store.
//!
//! The Store's "Update apps automatically" switch counts here too.

use std::time::Duration;

use tauri::AppHandle;
use windows::core::w;
use windows::Services::Store::{StoreContext, StorePackageUpdateState};
use windows::Win32::System::Recovery::{RegisterApplicationRestart, RESTART_NO_CRASH, RESTART_NO_HANG, RESTART_NO_REBOOT};

use crate::life::log;

const TICK: Duration = Duration::from_secs(60);
/// Between two questions to the Store.
const CHECK_EVERY_SECS: i64 = 3 * 60 * 60;

pub fn start(app: &AppHandle) {
    // After an update only: the watchdog looks after crashes, and the startup
    // task after a restart of the computer.
    // SAFETY: a constant string.
    if let Err(e) = unsafe { RegisterApplicationRestart(w!("--background"), RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT) } {
        log(&format!("Windows won't start Aru again after an update: {e}"));
    }
    let app = app.clone();
    std::thread::Builder::new()
        .name("aru-store-update".into())
        .spawn(move || {
            let mut last = 0;
            loop {
                std::thread::sleep(TICK);
                let now = chrono::Utc::now().timestamp();
                if now.abs_diff(last) < CHECK_EVERY_SECS as u64 || !crate::updater::nobody_there(&app) {
                    continue;
                }
                last = now;
                if let Err(e) = update(&app) {
                    log(&format!("the Store couldn't be asked for an update: {e}"));
                }
            }
        })
        .expect("spawn store update thread");
}

/// Doesn't return when there is an update: Windows ends Aru to install it.
fn update(app: &AppHandle) -> windows::core::Result<()> {
    use tauri::Manager;
    let store = StoreContext::GetDefault()?;
    let updates = store.GetAppAndOptionalStorePackageUpdatesAsync()?.get()?;
    if updates.Size()? == 0 {
        return Ok(());
    }
    // Off when the user switched automatic updates off, or pays by the megabyte.
    if !store.CanSilentlyDownloadStorePackageUpdates()? {
        log("an update is in the Store, but automatic updates are off or this network is metered");
        return Ok(());
    }
    log("installing an update from the Store");
    crate::commands::write_screentime(&app.state::<crate::AppState>());
    let state = store.TrySilentDownloadAndInstallStorePackageUpdatesAsync(&updates)?.get()?.OverallState()?;
    if state != StorePackageUpdateState::Completed {
        log(&format!("the Store didn't install the update (state {})", state.0));
    }
    Ok(())
}
