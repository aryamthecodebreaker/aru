//! The Windows side: the process list, signatures, services, scheduled tasks,
//! connections and the record of microphone and camera use. Nothing here needs
//! an administrator, and nothing goes online.

use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};
use windows::core::{Interface, BSTR, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, HANDLE, HWND, TRUST_E_BAD_DIGEST, TRUST_E_NOSIGNATURE, TRUST_E_PROVIDER_UNKNOWN, TRUST_E_SUBJECT_FORM_UNKNOWN, UNICODE_STRING};
use windows::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCP6TABLE_OWNER_PID, MIB_TCPTABLE_OWNER_PID, MIB_TCP_STATE_ESTAB, TCP_TABLE_OWNER_PID_CONNECTIONS};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::Security::Cryptography::Catalog::{
    CryptCATAdminAcquireContext2, CryptCATAdminCalcHashFromFileHandle2, CryptCATAdminEnumCatalogFromHash, CryptCATAdminReleaseCatalogContext, CryptCATAdminReleaseContext,
    CryptCATCatalogInfoFromContext, CATALOG_INFO,
};
use windows::Win32::Security::Cryptography::{CertGetNameStringW, CERT_CONTEXT, CERT_NAME_ATTR_TYPE, CERT_NAME_SIMPLE_DISPLAY_TYPE};
use windows::Win32::Security::WinTrust::{
    WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_CATALOG_INFO, WINTRUST_DATA,
    WINTRUST_DATA_0, WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL, WTD_CHOICE_CATALOG, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
};
use windows::Win32::Storage::FileSystem::{CreateFileW, QueryDosDeviceW, FILE_FLAGS_AND_ATTRIBUTES, FILE_GENERIC_READ, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, STGM_READ};
use windows::Win32::System::Registry::{RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
use windows::Win32::System::TaskScheduler::{ITaskFolder, ITaskService, TaskScheduler, TASK_ENUM_HIDDEN};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{IShellLinkW, SHLoadIndirectString, ShellLink};

use super::*;
use crate::system::procs::{group_key, plain_name, version_text, windowed_pids};
use crate::system::startup_apps::{self, command_exe, expand, utf16, values};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn com() {
    // SAFETY: a thread that has COM already is left as it is.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Windows' own folder, from Windows rather than from a variable that any
/// program could have changed.
fn windows_dir() -> &'static str {
    static DIR: OnceLock<String> = OnceLock::new();
    DIR.get_or_init(|| {
        let mut buf = [0u16; 260];
        let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut buf)) } as usize;
        if n == 0 || n > buf.len() { "C:\\Windows".into() } else { String::from_utf16_lossy(&buf[..n]) }
    })
}

pub fn places() -> &'static Places {
    static AT: OnceLock<Places> = OnceLock::new();
    AT.get_or_init(|| {
        let windows = windows_dir().to_lowercase();
        let mut temp = vec![format!("{windows}\\temp")];
        if let Some(local) = dirs::data_local_dir() {
            temp.push(local.join("Temp").to_string_lossy().to_lowercase());
        }
        // It can be moved, and may be written the short way (C:\Users\ALEXAN~1).
        let own = std::env::temp_dir();
        for t in [Some(own.clone()), std::fs::canonicalize(own).ok()].into_iter().flatten() {
            let t = t.to_string_lossy().trim_start_matches("\\\\?\\").trim_end_matches('\\').to_lowercase();
            // A bare drive as the temp folder would flag everything on it.
            if t.matches('\\').count() > 0 && !t.ends_with(':') && !temp.contains(&t) {
                temp.push(t);
            }
        }
        Places { windows, temp }
    })
}

/// `C:\Program Files\WindowsApps`: only Windows itself writes there.
fn store_dir() -> &'static str {
    static DIR: OnceLock<String> = OnceLock::new();
    DIR.get_or_init(|| format!("{}:\\program files\\windowsapps", windows_dir().chars().next().unwrap_or('C').to_ascii_lowercase()))
}

// ------------------------------------------------------------- who made it

#[derive(Default)]
struct Checked {
    /// By path in lower case, with the file's size and time when checked.
    makers: HashMap<String, (Stamp, Maker)>,
    waiting: VecDeque<String>,
    working: bool,
    /// When the panel last asked. Nobody asking: stop.
    asked: Option<Instant>,
}

type Stamp = (u64, Option<SystemTime>);

fn checked() -> &'static Mutex<Checked> {
    static C: OnceLock<Mutex<Checked>> = OnceLock::new();
    C.get_or_init(Default::default)
}

fn stamp(exe: &str) -> Option<Stamp> {
    let m = std::fs::metadata(exe).ok()?;
    m.is_file().then(|| (m.len(), m.modified().ok()))
}

/// What is known about a file now. Reading a big program takes a while, so the
/// rest is done by a thread of its own, and the panel asks again.
fn maker(exe: &str) -> Maker {
    let Some(st) = stamp(exe) else { return Maker::only(Trust::Unreadable) };
    let key = exe.to_lowercase();
    let mut c = lock(checked());
    match c.makers.get(&key) {
        Some((s, m)) if *s == st => return m.clone(),
        _ => {}
    }
    if !c.waiting.contains(&key) {
        c.waiting.push_back(key);
    }
    Maker::only(Trust::Checking)
}

/// Called by each look: keeps the checking going while there is any.
fn keep_checking() -> usize {
    let mut c = lock(checked());
    c.asked = Some(Instant::now());
    let left = c.waiting.len();
    if left > 0 && !c.working {
        c.working = std::thread::Builder::new().name("who-made-it".into()).spawn(|| crate::life::guarded(work)).is_ok();
    }
    left
}

fn work() {
    /// Whatever happens to this thread, the next look may start another.
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            lock(checked()).working = false;
        }
    }
    let _done = Done;
    com();
    // SAFETY: only this thread's own priority.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
    loop {
        let exe = {
            let mut c = lock(checked());
            if c.asked.is_none_or(|t| t.elapsed() > Duration::from_secs(12)) {
                c.waiting.clear();
                return;
            }
            // Taken off once done, so "still checking" counts it until then.
            match c.waiting.front() {
                Some(e) => e.clone(),
                None => return,
            }
        };
        let st = stamp(&exe);
        let m = find_maker(&exe);
        let mut c = lock(checked());
        c.waiting.retain(|w| *w != exe);
        if let Some(st) = st {
            c.makers.insert(exe, (st, m));
        }
    }
}

fn find_maker(exe: &str) -> Maker {
    if inside(&exe.to_lowercase(), store_dir()) {
        return Maker { trust: Trust::Package, name: package_maker(exe).or_else(|| version_text(exe, "CompanyName")) };
    }
    let (trust, name) = signature(exe);
    Maker { trust, name: if trust == Trust::Unsigned { version_text(exe, "CompanyName") } else { name } }
}

/// Who published the package a file is in, from its manifest.
fn package_maker(exe: &str) -> Option<String> {
    let rest = exe.get(store_dir().len() + 1..)?;
    let folder = &exe[..store_dir().len() + 1 + rest.find('\\')?];
    let text = std::fs::read_to_string(format!("{folder}\\AppxManifest.xml")).ok()?;
    let from = text.find("<PublisherDisplayName>")? + 22;
    let raw = text[from..].split('<').next()?.trim();
    let name = quick_xml::escape::unescape(raw).ok()?.trim().to_string();
    // "ms-resource:…" is a name kept somewhere else.
    (!name.is_empty() && !name.starts_with("ms-resource:") && name.len() <= 80).then_some(name)
}

/// A file of our own opening, closed when done with.
struct File(HANDLE);
impl Drop for File {
    fn drop(&mut self) {
        // SAFETY: opened by `open`, and closed only here.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn open(path: &HSTRING) -> Option<File> {
    // SAFETY: a plain read that lets everyone else carry on with the file.
    unsafe { CreateFileW(path, FILE_GENERIC_READ.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }.ok().map(File)
}

fn signature(exe: &str) -> (Trust, Option<String>) {
    let path = HSTRING::from(exe);
    let Some(file) = open(&path) else { return (Trust::Unreadable, None) };
    let mut info = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: PCWSTR(path.as_ptr()), hFile: file.0, ..Default::default() };
    let own = verify(WINTRUST_DATA { dwUnionChoice: WTD_CHOICE_FILE, Anonymous: WINTRUST_DATA_0 { pFile: &mut info }, ..Default::default() });
    if own.0 != Trust::Unsigned {
        return own;
    }
    // Most of Windows' own files are signed in lists kept beside them.
    in_catalog(&path, &file).unwrap_or(own)
}

/// Asks Windows about a signature, using only what is on this computer: no
/// revocation lists or certificates are fetched.
fn verify(mut data: WINTRUST_DATA) -> (Trust, Option<String>) {
    data.cbStruct = size_of::<WINTRUST_DATA>() as u32;
    data.dwUIChoice = WTD_UI_NONE;
    data.fdwRevocationChecks = WTD_REVOKE_NONE;
    data.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL;
    data.dwStateAction = WTD_STATEACTION_VERIFY;
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let none = HWND(usize::MAX as *mut c_void); // INVALID_HANDLE_VALUE: nobody to ask
    // SAFETY: `data` and what it points to outlive both calls, and the second
    // one gives back what the first one kept.
    unsafe {
        let r = WinVerifyTrust(none, &mut action, &mut data as *mut _ as *mut c_void);
        let name = signer(data.hWVTStateData);
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(none, &mut action, &mut data as *mut _ as *mut c_void);
        let no_signature = [TRUST_E_NOSIGNATURE, TRUST_E_SUBJECT_FORM_UNKNOWN, TRUST_E_PROVIDER_UNKNOWN];
        let trust = match r {
            0 => Trust::Signed,
            r if no_signature.iter().any(|e| e.0 == r) => Trust::Unsigned,
            r if r == TRUST_E_BAD_DIGEST.0 => Trust::Changed,
            _ => Trust::Untrusted,
        };
        (trust, name)
    }
}

unsafe fn signer(state: HANDLE) -> Option<String> {
    let data = WTHelperProvDataFromStateData(state);
    if data.is_null() {
        return None;
    }
    let signer = WTHelperGetProvSignerFromChain(data, 0, false, 0);
    if signer.is_null() {
        return None;
    }
    let cert = WTHelperGetProvCertFromChain(signer, 0);
    if cert.is_null() || (*cert).pCert.is_null() {
        return None;
    }
    // The company, or for a person's certificate their name.
    let company = c"2.5.4.10";
    cert_name((*cert).pCert, CERT_NAME_ATTR_TYPE, Some(company.as_ptr() as *const c_void)).or_else(|| cert_name((*cert).pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, None))
}

unsafe fn cert_name(cert: *const CERT_CONTEXT, kind: u32, of: Option<*const c_void>) -> Option<String> {
    let mut buf = [0u16; 256];
    // Counts the closing zero, so 1 is "nothing".
    let n = CertGetNameStringW(cert, kind, 0, of, Some(&mut buf)) as usize;
    let s = String::from_utf16_lossy(&buf[..n.saturating_sub(1).min(buf.len())]).trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// None when no list on this computer has the file.
fn in_catalog(path: &HSTRING, file: &File) -> Option<(Trust, Option<String>)> {
    // Lists are by SHA-256 now; some drivers and older parts still by SHA-1.
    ["SHA256", "SHA1"].iter().find_map(|hash| catalog_with(hash, path, file))
}

fn catalog_with(algorithm: &str, path: &HSTRING, file: &File) -> Option<(Trust, Option<String>)> {
    struct Admin(isize);
    impl Drop for Admin {
        fn drop(&mut self) {
            // SAFETY: got from CryptCATAdminAcquireContext2, let go only here.
            unsafe {
                let _ = CryptCATAdminReleaseContext(self.0, 0);
            }
        }
    }
    // SAFETY: every buffer is as long as said, and lives through its call.
    unsafe {
        let mut admin = 0isize;
        CryptCATAdminAcquireContext2(&mut admin, None, &HSTRING::from(algorithm), None, None).ok()?;
        let admin = Admin(admin);
        let mut len = 64u32;
        let mut hash = [0u8; 64];
        CryptCATAdminCalcHashFromFileHandle2(admin.0, file.0, &mut len, Some(hash.as_mut_ptr()), None).ok()?;
        let hash = &mut hash[..len as usize];
        let found = CryptCATAdminEnumCatalogFromHash(admin.0, hash, None, None);
        if found == 0 {
            return None;
        }
        let mut info = CATALOG_INFO { cbStruct: size_of::<CATALOG_INFO>() as u32, ..Default::default() };
        let known = CryptCATCatalogInfoFromContext(found, &mut info, 0);
        let _ = CryptCATAdminReleaseCatalogContext(admin.0, found, 0);
        known.ok()?;
        let tag = HSTRING::from(hash.iter().map(|b| format!("{b:02X}")).collect::<String>());
        let mut cat = WINTRUST_CATALOG_INFO {
            cbStruct: size_of::<WINTRUST_CATALOG_INFO>() as u32,
            pcwszCatalogFilePath: PCWSTR(info.wszCatalogFile.as_ptr()),
            pcwszMemberTag: PCWSTR(tag.as_ptr()),
            pcwszMemberFilePath: PCWSTR(path.as_ptr()),
            hMemberFile: file.0,
            pbCalculatedFileHash: hash.as_mut_ptr(),
            cbCalculatedFileHash: hash.len() as u32,
            hCatAdmin: admin.0,
            ..Default::default()
        };
        Some(verify(WINTRUST_DATA { dwUnionChoice: WTD_CHOICE_CATALOG, Anonymous: WINTRUST_DATA_0 { pCatalog: &mut cat }, ..Default::default() }))
    }
}

// ---------------------------------------------------------- what's running

/// The file of a process Windows won't let us open (services, mostly), which
/// it still tells anyone who asks by number.
fn path_by_number(pid: u32) -> Option<String> {
    use windows::Wdk::System::SystemInformation::{NtQuerySystemInformation, SYSTEM_INFORMATION_CLASS};
    #[repr(C)]
    struct IdInformation {
        pid: usize,
        image: UNICODE_STRING,
    }
    const BY_ID: SYSTEM_INFORMATION_CLASS = SYSTEM_INFORMATION_CLASS(88);
    let mut buf = vec![0u16; 2048];
    let mut ask = IdInformation { pid: pid as usize, image: UNICODE_STRING { Length: 0, MaximumLength: (buf.len() * 2) as u16, Buffer: PWSTR(buf.as_mut_ptr()) } };
    // SAFETY: the name goes in `buf`, whose size is given.
    let r = unsafe { NtQuerySystemInformation(BY_ID, &mut ask as *mut _ as *mut c_void, size_of::<IdInformation>() as u32, std::ptr::null_mut()) };
    if r.is_err() || ask.image.Length == 0 {
        return None;
    }
    from_device(&String::from_utf16_lossy(&buf[..(ask.image.Length as usize / 2).min(buf.len())]))
}

/// `\Device\HarddiskVolume3\x` -> `C:\x`.
fn from_device(path: &str) -> Option<String> {
    /// When they were read, and each drive with its device.
    type Drives = (Option<Instant>, Vec<(String, String)>);
    static DRIVES: OnceLock<Mutex<Drives>> = OnceLock::new();
    let mut d = lock(DRIVES.get_or_init(Default::default));
    // Drives come and go, but rarely.
    if d.0.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
        *d = (Some(Instant::now()), ('A'..='Z').filter_map(|c| Some((format!("{c}:"), device_of(c)?))).collect());
    }
    d.1.iter().find_map(|(drive, device)| path.strip_prefix(device.as_str()).filter(|r| r.starts_with('\\')).map(|r| format!("{drive}{r}")))
}

fn device_of(letter: char) -> Option<String> {
    let mut buf = [0u16; 512];
    // SAFETY: the buffer's length goes along with it.
    let n = unsafe { QueryDosDeviceW(&HSTRING::from(format!("{letter}:")), Some(&mut buf)) } as usize;
    // Several names may follow each other; the first is the one in use.
    (n > 0).then(|| utf16_z(&buf)).filter(|s| !s.is_empty())
}

fn utf16_z(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
}

pub fn look() -> Result<Look, String> {
    // A fresh list each time, so nothing is kept once the panel is closed.
    let mut sys = System::new_with_specifics(RefreshKind::nothing());
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always).with_cmd(UpdateKind::Always));
    let windowed = windowed_pids();
    let net = connections();
    let used = uses_on_record();
    let me = std::process::id();
    let at = places();

    let mut all: HashMap<String, Program> = HashMap::new();
    for (pid, p) in sys.processes() {
        let pid = pid.as_u32();
        // "System Idle Process" is the time nobody uses.
        if pid == 0 {
            continue;
        }
        let file = p.name().to_string_lossy().to_string();
        let exe = p.exe().map(|e| e.to_string_lossy().to_string()).filter(|e| e.contains(":\\")).or_else(|| path_by_number(pid));
        let key = group_key(&file, exe.as_deref());
        let g = all.entry(key.clone()).or_insert_with(|| {
            let low = exe.as_deref().unwrap_or_default().to_lowercase();
            // No file: the kernel's own ("System", "Registry", "Memory Compression").
            let kernel = exe.is_none() && (pid == 4 || p.parent().is_some_and(|x| x.as_u32() == 4)) && !file.to_lowercase().ends_with(".exe");
            let maker = match &exe {
                _ if kernel => Maker::only(Trust::Windows),
                Some(e) => maker(e),
                None => Maker::only(Trust::Unreadable),
            };
            Program {
                name: exe.as_deref().and_then(name_of).unwrap_or_else(|| plain_name(&key, &file)),
                flags: exe.as_deref().map(|e| file_flags(e, maker.trust, at)).unwrap_or_default(),
                in_windows: kernel || inside(&low, &at.windows),
                added: exe.as_deref().and_then(added),
                key,
                file: file.clone(),
                exe: exe.clone(),
                pids: vec![],
                app: false,
                me: false,
                maker,
                commands: vec![],
                since: u64::MAX,
                mic: false,
                camera: false,
                servers: vec![],
            }
        });
        g.pids.push(pid);
        g.app |= windowed.contains(&pid);
        g.me |= pid == me;
        g.since = g.since.min(p.start_time());
        let cmd = p.cmd().iter().map(|a| quoted(&a.to_string_lossy())).collect::<Vec<_>>().join(" ");
        if hidden_script(&file, &cmd) && !g.flags.contains(&Flag::Hidden) {
            g.flags.push(Flag::Hidden);
            // The one to look at goes first.
            g.commands.insert(0, cut(&cmd));
        } else if !cmd.is_empty() && g.commands.len() < 6 && !g.commands.contains(&cut(&cmd)) {
            g.commands.push(cut(&cmd));
        }
        for s in net.get(&pid).into_iter().flatten() {
            if !g.servers.contains(s) && g.servers.len() < 50 {
                g.servers.push(s.clone());
            }
        }
    }

    let mut programs: Vec<Program> = all.into_values().collect();
    for g in &mut programs {
        g.pids.sort_unstable();
        g.servers.sort();
        // Aru isn't signed (a certificate costs money), and says so in the panel.
        if g.me {
            g.flags.clear();
        }
    }
    let uses = uses(used, &mut programs);
    programs.sort_by_key(|g| (g.name.to_lowercase(), g.key.clone()));
    Ok(Look { programs, uses, checking: keep_checking() })
}

/// Its own name for itself, "Google Chrome". Kept: reading it opens the file.
fn name_of(exe: &str) -> Option<String> {
    static NAMES: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let names = NAMES.get_or_init(Default::default);
    if let Some(n) = lock(names).get(exe) {
        return n.clone();
    }
    let n = version_text(exe, "FileDescription");
    lock(names).insert(exe.to_string(), n.clone());
    n
}

fn added(exe: &str) -> Option<u64> {
    std::fs::metadata(exe).ok()?.created().ok()?.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs())
}

fn quoted(a: &str) -> String {
    if a.contains(' ') && !a.contains('"') { format!("\"{a}\"") } else { a.to_string() }
}

// --------------------------------------------------------------- internet

/// Addresses out on the internet each process is connected to.
fn connections() -> HashMap<u32, Vec<String>> {
    let mut out: HashMap<u32, Vec<String>> = HashMap::new();
    let mut add = |pid: u32, ip: IpAddr, port: u32| {
        if on_internet(ip) {
            let port = u16::from_be(port as u16);
            out.entry(pid).or_default().push(std::net::SocketAddr::new(ip, port).to_string());
        }
    };
    if let Some(buf) = tcp_table(AF_INET.0 as u32) {
        // SAFETY: Windows filled the buffer with this table, `dwNumEntries` long.
        unsafe {
            let t = buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID;
            for r in std::slice::from_raw_parts((&raw const (*t).table).cast::<windows::Win32::NetworkManagement::IpHelper::MIB_TCPROW_OWNER_PID>(), (*t).dwNumEntries as usize) {
                if r.dwState == MIB_TCP_STATE_ESTAB.0 as u32 {
                    add(r.dwOwningPid, IpAddr::V4(Ipv4Addr::from(r.dwRemoteAddr.to_ne_bytes())), r.dwRemotePort);
                }
            }
        }
    }
    if let Some(buf) = tcp_table(AF_INET6.0 as u32) {
        // SAFETY: as above.
        unsafe {
            let t = buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID;
            for r in std::slice::from_raw_parts((&raw const (*t).table).cast::<windows::Win32::NetworkManagement::IpHelper::MIB_TCP6ROW_OWNER_PID>(), (*t).dwNumEntries as usize) {
                if r.dwState == MIB_TCP_STATE_ESTAB.0 as u32 {
                    add(r.dwOwningPid, IpAddr::V6(Ipv6Addr::from(r.ucRemoteAddr)), r.dwRemotePort);
                }
            }
        }
    }
    out
}

/// u32s, so the table inside is aligned.
fn tcp_table(family: u32) -> Option<Vec<u32>> {
    let mut size = 32 * 1024u32;
    // It can grow between asking for its size and reading it.
    for _ in 0..4 {
        let mut buf = vec![0u32; size.div_ceil(4) as usize];
        // SAFETY: `size` is the buffer's size in bytes, or less.
        let r = unsafe { GetExtendedTcpTable(Some(buf.as_mut_ptr() as *mut c_void), &mut size, false, family, TCP_TABLE_OWNER_PID_CONNECTIONS, 0) };
        if r == ERROR_SUCCESS.0 {
            return Some(buf);
        }
        if r != ERROR_INSUFFICIENT_BUFFER.0 {
            return None;
        }
        size += 8 * 1024;
    }
    None
}

// ----------------------------------------------------- microphone and camera

struct Record {
    what: &'static str,
    /// `C:#a#b.exe`, or a package's family name.
    who: String,
    packaged: bool,
    from: u64,
    /// 0 while in use.
    to: u64,
}

const USES: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore";

fn uses_on_record() -> Vec<Record> {
    let mut out = vec![];
    for (what, name) in [("mic", "microphone"), ("camera", "webcam")] {
        // Services' use is kept apart, under the computer.
        for hive in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let top = format!("{USES}\\{name}");
            let mut read = |path: String, who: String, packaged: bool| {
                let v = values(hive, &path);
                let time = |n: &str| v.iter().find(|(k, _, _)| k == n).and_then(|(_, _, d)| Some(u64::from_le_bytes(d.get(..8)?.try_into().ok()?)));
                if let (Some(from), Some(to)) = (time("LastUsedTimeStart"), time("LastUsedTimeStop")) {
                    if from > 0 {
                        out.push(Record { what, who, packaged, from: unix_from(from), to: unix_from(to) });
                    }
                }
            };
            for k in subkeys(hive, &top) {
                if k != "NonPackaged" {
                    read(format!("{top}\\{k}"), k, true);
                }
            }
            for k in subkeys(hive, &format!("{top}\\NonPackaged")) {
                read(format!("{top}\\NonPackaged\\{k}"), k, false);
            }
        }
    }
    out
}

fn subkeys(hive: HKEY, path: &str) -> Vec<String> {
    let mut out = vec![];
    let mut key = HKEY::default();
    // SAFETY: the key is closed below, and the buffer's length goes with it.
    unsafe {
        if RegOpenKeyExW(hive, &HSTRING::from(path), None, KEY_READ | KEY_WOW64_64KEY, &mut key) != ERROR_SUCCESS {
            return out;
        }
        for i in 0..5000 {
            // The longest name a key can have, and its zero.
            let mut buf = [0u16; 256];
            let mut n = buf.len() as u32;
            if RegEnumKeyExW(key, i, Some(PWSTR(buf.as_mut_ptr())), &mut n, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&buf[..n as usize]));
        }
        let _ = RegCloseKey(key);
    }
    out
}

/// The last week's uses, newest first, with the ones going on marked on their
/// programs too. A program that crashed can leave its use open for ever, so
/// "now" also needs it to have been running since before that.
fn uses(records: Vec<Record>, programs: &mut [Program]) -> Vec<Use> {
    let week = now().saturating_sub(7 * 86_400);
    let mut out: Vec<Use> = vec![];
    for r in records {
        let its = |p: &Program| p.exe.as_deref().is_some_and(|e| if r.packaged { in_package(&r.who, e) } else { same_program(&r.who, e) });
        // A package can have several programs: the one that was there first.
        let user = programs.iter().position(|p| its(p) && !p.pids.is_empty() && was_running(p.since, r.from));
        let live = r.to < r.from && user.is_some();
        let of = user.or_else(|| programs.iter().position(its)).map(|i| &mut programs[i]);
        if !live && r.to.max(r.from) < week {
            continue;
        }
        let exe = if r.packaged { None } else { Some(r.who.replace('#', "\\")) };
        let name = match (&of, &exe) {
            (Some(p), _) => p.name.clone(),
            (None, Some(e)) => name_of(e).unwrap_or_else(|| plain_name("", base(e))),
            // "Microsoft.WindowsCamera_8wekyb3d8bbwe"
            (None, None) => r.who.split('_').next().unwrap_or(&r.who).rsplit('.').next().unwrap_or(&r.who).to_string(),
        };
        if let (Some(p), true) = (of, live) {
            p.mic |= r.what == "mic";
            p.camera |= r.what == "camera";
        }
        out.push(Use { what: r.what, name, exe, from: r.from, to: (!live).then_some(r.to.max(r.from)) });
    }
    out.sort_by_key(|u| (u.to.is_some(), std::cmp::Reverse(u.to.unwrap_or(u.from))));
    out
}

// ------------------------------------------------------- what starts by itself

/// A starter before anyone looked at its file.
#[derive(Clone)]
struct Raw {
    id: String,
    name: String,
    how: &'static str,
    when: Vec<&'static str>,
    command: String,
    exe: Option<String>,
    args: String,
}

pub fn starters(fresh: bool) -> Result<Vec<Starter>, String> {
    static LAST: OnceLock<Mutex<Vec<Raw>>> = OnceLock::new();
    let last = LAST.get_or_init(Default::default);
    // Reading them all takes a moment; checking who made them only needs the list.
    let kept = lock(last).clone();
    let raw = if fresh || kept.is_empty() {
        com();
        let mut raw = sign_ins();
        raw.extend(services());
        raw.extend(tasks()?);
        *lock(last) = raw.clone();
        raw
    } else {
        kept
    };
    let own = std::env::current_exe().ok().map(|p| p.to_string_lossy().to_lowercase());
    let at = places();
    let mut out: Vec<Starter> = raw
        .into_iter()
        .map(|r| {
            let me = own.is_some() && r.exe.as_deref().map(str::to_lowercase) == own;
            let runs = r.exe.as_deref().map(|e| really_runs(e, &r.args));
            // The file that says who is behind it.
            let exe = match &runs {
                Some(Runs::File(f)) => Some(f.clone()),
                _ => r.exe,
            };
            let maker = exe.as_deref().map_or(Maker::only(Trust::Unreadable), maker);
            let mut flags = exe.as_deref().map(|e| file_flags(e, maker.trust, at)).unwrap_or_default();
            if let Some(Runs::Script(s)) = &runs {
                // Windows' own scripts are in its own folder, where only an administrator can write.
                let s = expand(s).to_lowercase();
                flags.retain(|f| *f != Flag::Unsigned);
                if !inside(&s, &at.windows) {
                    flags.push(Flag::Script);
                }
            }
            if exe.as_deref().is_some_and(|e| hidden_script(base(e), &r.command)) {
                flags.push(Flag::Hidden);
            }
            if me {
                flags.clear();
            }
            Starter { added: exe.as_deref().and_then(added), id: r.id, name: r.name, how: r.how, when: r.when, command: cut(&r.command), exe, me, maker, flags }
        })
        .collect();
    keep_checking();
    out.sort_by_key(|s| (s.name.to_lowercase(), s.id.clone()));
    Ok(out)
}

fn after_exe(command: &str) -> String {
    let c = command.trim();
    match c.strip_prefix('"') {
        Some(rest) => rest.split_once('"').map_or("", |(_, a)| a).trim().to_string(),
        None => c.to_ascii_lowercase().find(".exe").map_or("", |i| &c[i + 4..]).trim().to_string(),
    }
}

/// "powershell.exe" alone is found where Windows would find it.
fn full_path(exe: &str) -> Option<String> {
    if exe.contains(":\\") || exe.starts_with("\\\\") {
        return Some(exe.to_string());
    }
    let name = if base(exe).contains('.') { exe.to_string() } else { format!("{exe}.exe") };
    let win = windows_dir();
    [format!("{win}\\System32\\{name}"), format!("{win}\\{name}"), format!("{win}\\System32\\WindowsPowerShell\\v1.0\\{name}")].into_iter().find(|p| std::path::Path::new(p).is_file())
}

/// The registry's Run lists and the Startup folders, but only what is switched on.
fn sign_ins() -> Vec<Raw> {
    startup_apps::list_all()
        .into_iter()
        .filter(|i| i.enabled)
        .map(|i| {
            let mut exe = i.exe.clone();
            let mut command = i.command.clone();
            let mut args = after_exe(&expand(&command));
            if let Some((to, with)) = exe.as_deref().filter(|e| e.to_lowercase().ends_with(".lnk")).and_then(shortcut) {
                command = format!("{} {with}", quoted(&to)).trim().to_string();
                (exe, args) = (Some(to), with);
            }
            Raw { id: format!("signin|{}", i.id), name: i.name, how: "signin", when: vec![], command, exe: exe.as_deref().and_then(full_path), args }
        })
        .collect()
}

/// Where a shortcut leads, and what it adds.
fn shortcut(lnk: &str) -> Option<(String, String)> {
    // SAFETY: the buffers' lengths go along with them.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
        let (mut to, mut with) = ([0u16; 1024], [0u16; 1024]);
        link.GetPath(&mut to, std::ptr::null_mut(), 0).ok()?;
        let _ = link.GetArguments(&mut with);
        let to = utf16_z(&to);
        (!to.is_empty()).then(|| (to, utf16_z(&with)))
    }
}

/// Services that start with Windows. Drivers aren't programs, and aren't here.
fn services() -> Vec<Raw> {
    const TOP: &str = "SYSTEM\\CurrentControlSet\\Services";
    let mut out = vec![];
    for id in subkeys(HKEY_LOCAL_MACHINE, TOP) {
        let v = values(HKEY_LOCAL_MACHINE, &format!("{TOP}\\{id}"));
        let raw = |n: &str| v.iter().find(|(k, _, _)| k.eq_ignore_ascii_case(n)).map(|(_, _, d)| d);
        let number = |n: &str| raw(n).and_then(|d| Some(u32::from_le_bytes(d.get(..4)?.try_into().ok()?)));
        let text = |n: &str| raw(n).map(|d| utf16(d)).filter(|s| !s.is_empty());
        let kind = number("Type").unwrap_or(0);
        // 0x10 and 0x20: a program. 0x80: one user's copy of another, named anew at each sign-in.
        if number("Start") != Some(2) || kind & 0x30 == 0 || kind & 0x80 != 0 {
            continue;
        }
        let Some(path) = text("ImagePath") else { continue };
        let command = service_path(&expand(&path), windows_dir());
        // Windows' shared host runs a library: that is who to look at.
        let library = text("ServiceDll").or_else(|| {
            let p = values(HKEY_LOCAL_MACHINE, &format!("{TOP}\\{id}\\Parameters"));
            p.iter().find(|(k, _, _)| k.eq_ignore_ascii_case("ServiceDll")).map(|(_, _, d)| utf16(d)).filter(|s| !s.is_empty())
        });
        let exe = command_exe(&command);
        let shared = exe.as_deref().is_some_and(|e| base(&e.to_lowercase()) == "svchost.exe");
        let args = after_exe(&command);
        let exe = if shared { library.map(|l| expand(&l)).or(exe) } else { exe };
        let name = text("DisplayName").map(|n| spelled_out(&n).unwrap_or(n)).filter(|n| !n.starts_with('@')).unwrap_or_else(|| id.clone());
        out.push(Raw { id: format!("service|{id}"), name, how: "service", when: vec![], command, exe: exe.as_deref().and_then(full_path), args });
    }
    out
}

/// "@%SystemRoot%\system32\x.dll,-101" -> "Windows Update".
fn spelled_out(name: &str) -> Option<String> {
    if !name.starts_with('@') {
        return Some(name.to_string());
    }
    let mut buf = [0u16; 512];
    // SAFETY: the buffer's length goes along with it.
    unsafe { SHLoadIndirectString(&HSTRING::from(name), &mut buf, None) }.ok()?;
    Some(utf16_z(&buf)).filter(|s| !s.is_empty())
}

/// Scheduled tasks that are on and have something to set them off. Windows
/// hides some from anyone but an administrator.
fn tasks() -> Result<Vec<Raw>, String> {
    let mut out = vec![];
    let mut seen = HashSet::new();
    // SAFETY: ordinary COM calls; each object lets go of itself.
    unsafe {
        let none = VARIANT::default();
        let list = || -> windows::core::Result<ITaskFolder> {
            let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            s.Connect(&none, &none, &none, &none)?;
            s.GetFolder(&BSTR::from("\\"))
        };
        let top = list().map_err(|e| format!("Windows didn't share its scheduled tasks ({})", e.message()))?;
        let mut folders = vec![top];
        while let Some(f) = folders.pop() {
            if let Ok(inner) = f.GetFolders(0) {
                for i in 1..=inner.Count().unwrap_or(0) {
                    folders.extend(inner.get_Item(&VARIANT::from(i)).ok());
                }
            }
            let Ok(tasks) = f.GetTasks(TASK_ENUM_HIDDEN.0) else { continue };
            for i in 1..=tasks.Count().unwrap_or(0) {
                let Ok(t) = tasks.get_Item(&VARIANT::from(i)) else { continue };
                let (Ok(path), Ok(name), Ok(xml)) = (t.Path(), t.Name(), t.Xml()) else { continue };
                let Some(task) = read_task(&xml.to_string()) else { continue };
                if !task.enabled || task.when.is_empty() || !seen.insert(path.to_string()) {
                    continue;
                }
                for (n, (program, args)) in task.runs.into_iter().enumerate() {
                    let program = expand(program.trim().trim_matches('"'));
                    let args = expand(&args);
                    let id = if n == 0 { format!("task|{path}") } else { format!("task|{path}|{n}") };
                    out.push(Raw { id, name: name.to_string(), how: "task", when: task.when.clone(), command: format!("{} {args}", quoted(&program)).trim().to_string(), exe: full_path(&program), args });
                }
            }
        }
    }
    Ok(out)
}

pub fn open_security() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(format!("{}\\explorer.exe", windows_dir()))
        .arg("windowsdefender:")
        .creation_flags(0x0800_0000)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for(exe: &str) -> Maker {
        // Up to a minute: Windows reads the whole file, on a thread that gives
        // way to others, and this test's own program is a big one.
        for _ in 0..1200 {
            let m = maker(exe);
            if m.trust != Trust::Checking {
                return m;
            }
            keep_checking();
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("nobody checked {exe}");
    }

    #[test]
    fn knows_who_made_a_file() {
        com();
        let win = windows_dir();
        // Signed in one of Windows' lists, and signed itself.
        for f in ["System32\\notepad.exe", "System32\\svchost.exe", "explorer.exe"] {
            let m = wait_for(&format!("{win}\\{f}"));
            assert_eq!(m.trust, Trust::Signed, "{f}");
            assert!(m.name.as_deref().is_some_and(|n| n.contains("Microsoft")), "{f}: {:?}", m.name);
        }
        // This test itself is signed by nobody.
        let own = std::env::current_exe().unwrap();
        assert_eq!(wait_for(&own.to_string_lossy()).trust, Trust::Unsigned);
        assert_eq!(maker("C:\\not\\here.exe").trust, Trust::Unreadable);
    }

    #[test]
    fn a_changed_file_is_noticed() {
        // explorer.exe carries its own signature; one byte makes it no longer true.
        let to = std::env::temp_dir().join("aru-changed.exe");
        let mut b = std::fs::read(format!("{}\\explorer.exe", windows_dir())).unwrap();
        let mid = b.len() / 2;
        b[mid] ^= 0xff;
        std::fs::write(&to, b).unwrap();
        let (trust, _) = signature(&to.to_string_lossy());
        let _ = std::fs::remove_file(&to);
        assert_eq!(trust, Trust::Changed);
    }

    #[test]
    fn sees_everything_running() {
        let l = look().unwrap();
        let me = l.programs.iter().find(|p| p.me).expect("this test");
        assert!(me.flags.is_empty() && me.pids.contains(&std::process::id()));
        let svc = l.programs.iter().find(|p| p.file.eq_ignore_ascii_case("svchost.exe")).expect("svchost");
        assert!(svc.in_windows, "{:?}", svc.exe);
        // Programs whose file nobody could find would be a hole in the list.
        let lost: Vec<_> = l.programs.iter().filter(|p| p.exe.is_none() && p.maker.trust != Trust::Windows).map(|p| &p.file).collect();
        assert!(lost.is_empty(), "{lost:?}");
    }

    #[test]
    fn lists_what_starts_by_itself() {
        let t = Instant::now();
        let s = starters(true).unwrap();
        println!("{} starters in {:?}", s.len(), t.elapsed());
        for how in ["service", "task"] {
            assert!(s.iter().filter(|x| x.how == how).count() > 5, "{how}");
        }
        assert!(s.iter().filter(|x| x.how == "service").all(|x| !x.name.starts_with('@')));
        for x in &s {
            if x.exe.is_none() {
                println!("no file: {} {} {}", x.how, x.name, x.command);
            }
        }
    }

    #[test]
    fn finds_drives() {
        let d = device_of(windows_dir().chars().next().unwrap()).unwrap();
        assert_eq!(from_device(&format!("{d}\\Windows\\x.exe")), Some(format!("{}\\Windows\\x.exe", &windows_dir()[..2])));
    }
}
