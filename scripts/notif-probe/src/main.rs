use std::time::{Duration, Instant};
use std::sync::OnceLock;
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
static T0: OnceLock<Instant> = OnceLock::new();
fn log(s: String) { println!("{:>7} ms  {s}", T0.get().unwrap().elapsed().as_millis()); }
fn exe_of(h: HWND) -> String { unsafe {
    let mut pid = 0; GetWindowThreadProcessId(h, Some(&mut pid));
    let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return format!("pid {pid}") };
    let mut b = [0u16; 400]; let mut n = 400;
    let _ = QueryFullProcessImageNameW(p, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n); let _ = CloseHandle(p);
    String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().unwrap_or("").to_string()
} }
unsafe extern "system" fn on_win(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, _: i32, _: u32, _: u32) {
    if obj != 0 || h.is_invalid() { return }
    if !matches!(ev, EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_CLOAKED | EVENT_OBJECT_UNCLOAKED) { return }
    let e = exe_of(h);
    let mut c = [0u16; 200]; let n = GetClassNameW(h, &mut c); let mut t = [0u16; 200]; let m = GetWindowTextW(h, &mut t);
    log(format!("WINEVENT {ev:#x} {e} class={} title={}", String::from_utf16_lossy(&c[..n as usize]), String::from_utf16_lossy(&t[..m as usize])));
}
fn main() -> Result<()> {
    T0.set(Instant::now()).unwrap();
    std::thread::spawn(|| unsafe {
        SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, None, Some(on_win), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut m = MSG::default(); while GetMessageW(&mut m, None, 0, 0).as_bool() { DispatchMessageW(&m); }
    });
    std::thread::spawn(|| unsafe {
        let mut k = HKEY::default();
        let r = RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Notifications\\Settings"), None, KEY_NOTIFY | KEY_READ, &mut k);
        log(format!("REG open {r:?}"));
        loop {
            let r = RegNotifyChangeKeyValue(k, true, REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME, None, false);
            log(format!("REG changed {r:?}")); if r.is_err() { return }
            let l = UserNotificationListener::Current().unwrap(); let t = Instant::now();
            let n = l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|o| o.get()).and_then(|v| Ok((v.Size()?, v.GetAt(v.Size()?.saturating_sub(1))?.Id()?)));
            log(format!("  after reg: count, last id = {n:?} took {:?}", t.elapsed()));
        }
    });
    let l = UserNotificationListener::Current()?;
    log(format!("access before: {:?}", l.GetAccessStatus()));
    let op = l.RequestAccessAsync()?; std::thread::sleep(Duration::from_millis(300));
    log(format!("request status {:?} result {:?}", op.Status(), op.GetResults()));
    log(format!("access after: {:?}", l.GetAccessStatus()));
    log(format!("NotificationChanged: {:?}", l.NotificationChanged(&TypedEventHandler::new(|_, _| { log("CHANGED EVENT".into()); Ok(()) }))));
    let mgr = ToastNotificationManager::GetDefault()?;
    log(format!("mode: {:?}", mgr.NotificationMode()));
    log(format!("ModeChanged: {:?}", mgr.NotificationModeChanged(&TypedEventHandler::new(|m: Ref<ToastNotificationManagerForUser>, _| { log(format!("MODE EVENT {:?}", m.as_ref().map(|m| m.NotificationMode()))); Ok(()) }))));
    let mut seen = std::collections::HashSet::new();
    while T0.get().unwrap().elapsed() < Duration::from_secs(50) {
        let t = Instant::now();
        match l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|o| o.get()) {
            Ok(v) => for n in v { let id = n.Id()?; if seen.insert(id) {
                let app = n.AppInfo().and_then(|a| Ok((a.DisplayInfo()?.DisplayName()?, a.AppUserModelId()?)));
                let texts: Vec<String> = n.Notification().and_then(|x| x.Visual()).and_then(|v| v.GetBinding(&KnownNotificationBindings::ToastGeneric()?)).and_then(|b| b.GetTextElements()).map(|v| v.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string()).collect()).unwrap_or_default();
                log(format!("READ id={id} app={app:?} texts={texts:?} created={:?} read took {:?}", n.CreationTime(), t.elapsed()));
            } },
            Err(e) => log(format!("READ ERR {e}")),
        }
        std::thread::sleep(Duration::from_millis(1500));
    }
    log(format!("mode at end: {:?}", mgr.NotificationMode()));
    Ok(())
}
