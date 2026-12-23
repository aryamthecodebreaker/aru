use std::time::{Duration, Instant};
use std::sync::OnceLock;
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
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
    if !e.to_lowercase().contains("shell") && !e.to_lowercase().contains("explorer") { return }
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
        let dir = format!("{}\\Microsoft\\Windows\\Notifications", std::env::var("LOCALAPPDATA").unwrap());
        for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() { log(format!("FILE {:?} {}", f.file_name(), f.metadata().map(|m| m.len()).unwrap_or(0))); }
        let h = CreateFileW(&HSTRING::from(&dir), FILE_LIST_DIRECTORY.0, FILE_SHARE_READ|FILE_SHARE_WRITE|FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None);
        let Ok(h) = h else { log(format!("DIR {h:?}")); return };
        let mut buf = vec![0u32; 4096];
        loop {
            let mut n = 0;
            if let Err(e) = ReadDirectoryChangesW(h, buf.as_mut_ptr().cast(), 16384, false, FILE_NOTIFY_CHANGE_LAST_WRITE|FILE_NOTIFY_CHANGE_SIZE|FILE_NOTIFY_CHANGE_FILE_NAME, Some(&mut n), None, None) { log(format!("DIR {e}")); return }
            let b = buf.as_ptr() as *const u8; let mut o = 0usize; let mut names = vec![];
            while n > 0 { let i = &*(b.add(o) as *const FILE_NOTIFY_INFORMATION);
                names.push(String::from_utf16_lossy(std::slice::from_raw_parts(i.FileName.as_ptr(), i.FileNameLength as usize/2)));
                if i.NextEntryOffset == 0 { break } o += i.NextEntryOffset as usize }
            log(format!("DIR {names:?}"));
        }
    });
    let l = UserNotificationListener::Current()?;
    log(format!("access before: {:?}", l.GetAccessStatus()));
    let op = l.RequestAccessAsync()?; std::thread::sleep(Duration::from_secs(3));
    log(format!("request status {:?} result {:?}", op.Status(), op.GetResults()));
    log(format!("access after: {:?}", l.GetAccessStatus()));
    log(format!("NotificationChanged: {:?}", l.NotificationChanged(&TypedEventHandler::new(|_, _| { log("CHANGED EVENT".into()); Ok(()) }))));
    let mgr = ToastNotificationManager::GetDefault()?;
    log(format!("mode: {:?}", mgr.NotificationMode()));
    log(format!("ModeChanged: {:?}", mgr.NotificationModeChanged(&TypedEventHandler::new(|m: Ref<ToastNotificationManagerForUser>, _| { log(format!("MODE EVENT {:?}", m.as_ref().map(|m| m.NotificationMode()))); Ok(()) }))));
    let mut seen = std::collections::HashSet::new();
    while T0.get().unwrap().elapsed() < Duration::from_secs(75) {
        let t = Instant::now();
        match l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|o| o.get()) {
            Ok(v) => for n in v { let id = n.Id()?; if seen.insert(id) {
                let app = n.AppInfo().and_then(|a| Ok((a.DisplayInfo()?.DisplayName()?, a.AppUserModelId()?)));
                let texts: Vec<String> = n.Notification().and_then(|x| x.Visual()).and_then(|v| v.GetBinding(&KnownNotificationBindings::ToastGeneric()?)).and_then(|b| b.GetTextElements()).map(|v| v.into_iter().filter_map(|t| t.Text().ok()).map(|t| t.to_string()).collect()).unwrap_or_default();
                log(format!("READ id={id} app={app:?} texts={texts:?} created={:?} read took {:?}", n.CreationTime(), t.elapsed()));
            } },
            Err(e) => log(format!("READ ERR {e}")),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    log(format!("mode at end: {:?}", mgr.NotificationMode()));
    Ok(())
}
