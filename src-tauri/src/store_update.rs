//! Updates for the Microsoft Store build.
//!
//! The Store can't replace a program while it runs, and Aru always does. So
//! once nobody is at the computer Aru asks the Store for its own update.
//!
//! Windows ends Aru to put any update in, without a word to it, and doesn't
//! bring it back: not on `RegisterApplicationRestart` either, whatever its
//! documentation says (tried on Windows Server 2025, 29 Dec 2026). So Aru
//! leaves someone behind who does (`come_back`), when it asks for an update
//! and when Windows says that one is on its way.
//!
//! The Store's "Update apps automatically" switch counts here too.

use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Manager};
use windows::core::w;
use windows::ApplicationModel::{Package, PackageCatalog, PackageUpdatingEventArgs};
use windows::Foundation::TypedEventHandler;
use windows::Services::Store::{StoreContext, StorePackageUpdateState};
use windows::Win32::System::Recovery::{RegisterApplicationRestart, RESTART_NO_CRASH, RESTART_NO_HANG, RESTART_NO_REBOOT};

use crate::life::log;

const TICK: Duration = Duration::from_secs(60);
/// Between two questions to the Store.
const CHECK_EVERY_SECS: i64 = 3 * 60 * 60;

pub fn start(app: &AppHandle) {
    // For a Windows that keeps its word: a second copy finds Aru running and
    // exits. After an update only: the watchdog looks after crashes, and the
    // startup task after a restart of the computer.
    // SAFETY: a constant string.
    if let Err(e) = unsafe { RegisterApplicationRestart(w!("--background"), RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT) } {
        log(&format!("Windows won't start Aru again after an update: {e}"));
    }
    // An update the user starts in the Store.
    match watch(app) {
        // It tells for as long as it's kept.
        Ok(catalog) => std::mem::forget(catalog),
        Err(e) => log(&format!("Windows won't tell when an update comes: {e}")),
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

fn watch(app: &AppHandle) -> windows::core::Result<PackageCatalog> {
    let app = app.clone();
    let catalog = PackageCatalog::OpenForCurrentPackage()?;
    // Aru has well under a second left from the first of these.
    catalog.PackageUpdating(&TypedEventHandler::<PackageCatalog, PackageUpdatingEventArgs>::new(move |_, _| {
        if come_back() {
            log("Windows is updating Aru");
            crate::commands::write_screentime(&app.state::<crate::AppState>());
        }
        Ok(())
    }))?;
    Ok(catalog)
}

/// Leaves a hidden command line behind that starts the new version once this
/// one is gone, and gives up after about a quarter of an hour. Windows lets it
/// be while it ends Aru, because it isn't part of the package. False when one
/// is waiting already.
fn come_back() -> bool {
    static WAITING: Mutex<Option<Child>> = Mutex::new(None);
    let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
    if waiting.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) {
        return false;
    }
    let package = match Package::Current().and_then(|p| p.Id()).and_then(|id| id.FullName()) {
        Ok(name) => name.to_string(),
        Err(e) => {
            log(&format!("Aru doesn't know its own package: {e}"));
            return true;
        }
    };
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let system = format!(r"{}\System32", std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
    match Command::new(format!(r"{system}\cmd.exe")).raw_arg(waiter(&package)).current_dir(system).creation_flags(CREATE_NO_WINDOW).spawn() {
        Ok(child) => *waiting = Some(child),
        Err(e) => log(&format!("Aru won't come back by itself after an update: {e}")),
    }
    true
}

/// Windows keeps a key for each package this user has, with the version in its
/// name: once it's gone, so is the version. No alias then means that Aru was
/// removed, or that Windows is still at it.
fn waiter(package: &str) -> String {
    let key = format!(r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages\{package}");
    let aru = r"%LOCALAPPDATA%\Microsoft\WindowsApps\aru.exe";
    format!(
        r#"/d /c "for /l %i in (1,1,900) do ((reg.exe query "{key}" >nul 2>nul || if exist "{aru}" (start "" "{aru}" --background & exit)) & ping.exe -n 2 127.0.0.1 >nul)""#
    )
}

/// Doesn't return when there is an update: Windows ends Aru to install it.
fn update(app: &AppHandle) -> windows::core::Result<()> {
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
    come_back();
    let state = store.TrySilentDownloadAndInstallStorePackageUpdatesAsync(&updates)?.get()?.OverallState()?;
    if state != StorePackageUpdateState::Completed {
        log(&format!("the Store didn't install the update (state {})", state.0));
    }
    Ok(())
}
