//! THROWAWAY measurements on Windows. Never merge.
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{FILETIME, HANDLE};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

fn times(h: HANDLE) -> f64 {
    let (mut a, mut b, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { let _ = GetProcessTimes(h, &mut a, &mut b, &mut k, &mut u); }
    let f = |x: FILETIME| ((x.dwHighDateTime as u64) << 32 | x.dwLowDateTime as u64) as f64 / 1e4;
    f(k) + f(u)
}
fn cpu() -> f64 { times(unsafe { GetCurrentProcess() }) }

/// first, median, max wall ms and mean cpu ms
fn b<T>(name: &str, n: usize, mut f: impl FnMut() -> T) {
    let t = Instant::now();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { std::hint::black_box(f()); }));
    let first = t.elapsed().as_secs_f64() * 1e3;
    if r.is_err() { println!("BENCH {name}: PANIC"); return; }
    if n < 2 { println!("BENCH {name}: once {first:.3} ms"); return; }
    let c = cpu();
    let mut v: Vec<f64> = (1..n).map(|_| { let t = Instant::now(); std::hint::black_box(f()); t.elapsed().as_secs_f64() * 1e3 }).collect();
    let c = (cpu() - c) / v.len() as f64;
    v.sort_by(f64::total_cmp);
    println!("BENCH {name}: first {first:.3} median {:.3} max {:.3} ms, cpu {c:.3} ms (n={n})", v[v.len() / 2], v[v.len() - 1]);
}

fn put(p: &Path, s: &str) { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, s).unwrap(); }

fn part(n: &str) -> bool { std::env::var("PARTS").map_or(true, |p| p.split(',').any(|x| x == n)) }

#[test]
#[ignore]
fn winbench() {
    let base = std::env::temp_dir().join("aruwinbench");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    if part("launcher") { launcher(); }
    if part("small") { small(); }
    if part("procs") { procs(); }
    if part("bright") { bright(); }
    if part("fiu") { file_in_use(&base); }
    if part("reg") { registry(&base); }
    if part("db") { db(&base); }
    if part("shot") { shot(); }
    if part("vault") { vault(&base); }
    if part("two") { two(&base); }
    if part("poll") { pollers(&base); }
}

fn launcher() {
    use crate::launcher as l;
    let t = Instant::now();
    let apps = l::apps();
    println!("BENCH launcher first apps(): {:.1} ms, {} apps", t.elapsed().as_secs_f64() * 1e3, apps.len());
    b("launcher list again", 8, l::imp::list_apps);
    for round in ["first", "second"] {
        let mut v: Vec<f64> = apps.iter().take(60).map(|a| { let t = Instant::now(); std::hint::black_box(l::imp::icon_png(&a.id, 64)); t.elapsed().as_secs_f64() * 1e3 }).collect();
        println!("BENCH icons {round} worst five first: {:?}", v.iter().take(5).collect::<Vec<_>>());
        v.sort_by(f64::total_cmp);
        println!("BENCH icons {round}: {} icons, total {:.1}, median {:.2}, max {:.2} ms", v.len(), v.iter().sum::<f64>(), v[v.len() / 2], v[v.len() - 1]);
    }
    let t = Instant::now();
    std::thread::scope(|s| for a in apps.iter().rev().take(12) { s.spawn(|| l::icon(&a.id)); });
    println!("BENCH 12 icons at once, never seen: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    for _ in 0..3 {
        let t = Instant::now();
        std::thread::scope(|s| for a in apps.iter().rev().take(12) { s.spawn(|| l::imp::icon_png(&a.id, 64)); });
        println!("BENCH 12 icons at once, known to Windows: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
    }
}

fn small() {
    use crate::system::*;
    b("screentime::foreground_app", 200, screentime::foreground_app);
    b("screentime::idle_secs", 200, screentime::idle_secs);
    b("clipboard sequence", 200, clipboard::native::sequence);
    let _ = clipboard::native::write_text("hello there");
    b("clipboard read_text", 100, clipboard::native::read_text);
    let _ = clipboard::native::write_text(&"long text ".repeat(150_000));
    b("clipboard read_text 1.5M chars", 10, clipboard::native::read_text);
    b("media::now_playing", 50, || media::now_playing(false));
    b("screens::win::list", 100, crate::screens::win::list);
    b("screens::win::names", 50, crate::screens::win::names);
    b("notch::fullscreen_app", 100, || crate::notch::fullscreen_app((0, 0, 1920, 1080)));
    b("stats::read", 50, stats::read);
    b("devices::scan", 20, devices::scan);
    b("audio::mixer", 20, || println_err(audio::mixer().map(|_| ())));
    b("startup_apps::list", 20, startup_apps::list);
    b("env_vars::list", 20, crate::tools::env_vars::list);
    b("win::app_windows", 50, crate::tools::wk::win::app_windows);
    b("appsets::capture", 20, crate::tools::wk::appsets::capture);
    b("chrome_binary", 50, crate::chrome::binary);
    b("notifs quiet", 20, crate::notifs::imp::quiet);
    b("notifs read", 20, || crate::notifs::imp::read().map_err(|e| println!("notifs {e}")).ok().map(|v| v.len()));
    let _ = crate::secrets::write("winbench", &"s".repeat(1200));
    b("secrets::read", 100, || crate::secrets::read("winbench"));
    b("secrets::read missing", 100, || crate::secrets::read("winbench-none"));
    let _ = crate::secrets::delete("winbench");
}
fn println_err(r: Result<(), String>) { if let Err(e) = r { println!("audio: {e}") } }

fn procs() {
    use crate::{system::procs, terminal};
    let s = procs::snapshot;
    let t = Instant::now(); let one = s();
    println!("BENCH procs first snapshot {:.1} ms, {} processes {} groups", t.elapsed().as_secs_f64() * 1e3, one.processes, one.groups.len());
    b("procs::snapshot", 20, s);
    let me = std::process::id();
    b("terminal::running_of 1", 50, || terminal::running_of(vec![me]));
    b("terminal::running_since", 50, || terminal::running_since("opencode"));
    b("terminal::host_of", 50, || terminal::host_of(me));
}

fn ps(cmd: &str) -> (f64, f64, bool, String) {
    use std::os::windows::{io::AsRawHandle, process::CommandExt};
    let t = Instant::now();
    let mut c = std::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", cmd]).creation_flags(0x0800_0000).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().unwrap();
    let mut out = String::new();
    use std::io::Read;
    c.stdout.take().unwrap().read_to_string(&mut out).unwrap();
    let ok = c.wait().unwrap().success();
    (t.elapsed().as_secs_f64() * 1e3, times(HANDLE(c.as_raw_handle())), ok, out.trim().to_string())
}

mod wmi {
    use windows::core::{BSTR, PCWSTR};
    use windows::Win32::System::Com::*;
    use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::System::Wmi::*;
    pub fn connect(ns: &str) -> windows::core::Result<IWbemServices> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let none = BSTR::new();
            let w = locator.ConnectServer(&BSTR::from(ns), &none, &none, &none, 0, &none, None)?;
            CoSetProxyBlanket(&w, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
            Ok(w)
        }
    }
    /// First row's `prop` as text, or the error.
    pub fn first(w: &IWbemServices, q: &str, prop: PCWSTR) -> String {
        unsafe {
            let r = || -> windows::core::Result<Option<IWbemClassObject>> {
                let e = w.ExecQuery(&BSTR::from("WQL"), &BSTR::from(q), WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_FORWARD_ONLY, None)?;
                let mut row = [None]; let mut n = 0;
                e.Next(WBEM_INFINITE, &mut row, &mut n).ok()?;
                Ok(row[0].take())
            };
            match r() {
                Ok(Some(o)) => { let mut v = VARIANT::default(); let _ = o.Get(prop, 0, &mut v, None, None); BSTR::try_from(&v).map(|b| b.to_string()).unwrap_or("?".into()) }
                Ok(None) => "no rows".into(),
                Err(e) => format!("{e}"),
            }
        }
    }
    /// A method with no inputs on one instance: the same calls WmiSetBrightness takes.
    pub fn owner(w: &IWbemServices, pid: u32) -> String {
        unsafe {
            let mut out: Option<IWbemClassObject> = None;
            let r = w.ExecMethod(&BSTR::from(format!("Win32_Process.Handle=\"{pid}\"")), &BSTR::from("GetOwner"), Default::default(), None, None, Some(&mut out), None);
            match (r, out) {
                (Ok(()), Some(o)) => { let mut v = VARIANT::default(); let _ = o.Get(windows::core::w!("User"), 0, &mut v, None, None); BSTR::try_from(&v).map(|b| b.to_string()).unwrap_or("?".into()) }
                (r, _) => format!("{r:?}"),
            }
        }
    }
}

fn bright() {
    use crate::tools::monitor_controls as m;
    b("monitor_controls list", 6, || println!("  list -> {:?}", m::imp::list().map(|v| v.len())));
    b("monitor_controls set internal", 6, || println!("  set -> {:?}", m::imp::set("internal", m::BRIGHTNESS, 50)));
    let me = std::process::id();
    let real = format!("(Get-CimInstance -Namespace root/CIMV2 -ClassName Win32_Process -Filter 'Handle={me}' -ErrorAction Stop | Select-Object -First 1) | Invoke-CimMethod -MethodName GetOwner | % User");
    for i in 0..6 { let (w, c, ok, out) = ps(&real); println!("BENCH powershell CIM method that works #{i}: wall {w:.0} ms cpu {c:.0} ms ok={ok} {out}"); }
    let (w, c, ..) = ps("exit 0"); println!("BENCH powershell empty: wall {w:.0} cpu {c:.0}");
    b("native WMI connect root/WMI + brightness query", 10, || { let w = wmi::connect("ROOT\\WMI").unwrap(); wmi::first(&w, "SELECT CurrentBrightness FROM WmiMonitorBrightness", windows::core::w!("CurrentBrightness")) });
    let w = wmi::connect("ROOT\\WMI").unwrap();
    println!("  says {}", wmi::first(&w, "SELECT CurrentBrightness FROM WmiMonitorBrightness", windows::core::w!("CurrentBrightness")));
    b("native WMI method, new connection each time", 10, || { let w = wmi::connect("ROOT\\CIMV2").unwrap(); wmi::owner(&w, me) });
    let w = wmi::connect("ROOT\\CIMV2").unwrap();
    println!("  owner {}", wmi::owner(&w, me));
    b("native WMI method, kept connection", 20, || wmi::owner(&w, me));
    // A 3 second drag: one change each 150 ms, as the slider sends them.
    for native in [false, true] {
        let done = std::sync::Mutex::new(Vec::new());
        let t = Instant::now();
        std::thread::scope(|s| {
            for i in 0..20u32 {
                let (done, real) = (&done, &real);
                s.spawn(move || {
                    let began = Instant::now();
                    let c = if native { let w = wmi::connect("ROOT\\CIMV2").unwrap(); wmi::owner(&w, me); 0.0 } else { ps(real).1 };
                    done.lock().unwrap().push((i, t.elapsed().as_millis(), began.elapsed().as_millis(), c));
                });
                std::thread::sleep(Duration::from_millis(150));
            }
        });
        let d = done.into_inner().unwrap();
        let order: Vec<u32> = d.iter().map(|x| x.0).collect();
        let late = order.windows(2).filter(|w| w[1] < w[0]).count();
        println!("BENCH drag 20 changes native={native}: all done {} ms after start, child cpu {:.0} ms, slowest one {} ms, finished out of order {late}, last to finish #{}, order {order:?}", d.last().unwrap().1, d.iter().map(|x| x.3).sum::<f64>(), d.iter().map(|x| x.2).max().unwrap(), order.last().unwrap());
    }
}

fn file_in_use(base: &Path) {
    use crate::tools::file_in_use as f;
    let d = base.join("fiu");
    for (name, n) in [("one", 1), ("twenty", 20), ("twohundred", 200), ("thousand", 1000), ("fivethousand", 5000)] {
        let dir = d.join(name);
        for i in 0..n { put(&dir.join(format!("{}/f{i}.txt", i / 100)), "x"); }
        let arg = [dir.to_string_lossy().into_owned()];
        b(&format!("file_in_use {n} files, none open"), 2, || f::find(&arg).map(|r| r.holders.len()));
        // Held by this very process: found, then left out, but looked up the same.
        let held: Vec<fs::File> = (0..n.min(200)).map(|i| fs::File::open(dir.join(format!("{}/f{i}.txt", i / 100))).unwrap()).take(3).collect();
        b(&format!("file_in_use {n} files, 3 open"), 2, || f::find(&arg).map(|r| r.checked));
        drop(held);
    }
}

fn registry(base: &Path) {
    use crate::tools::registry_viewer as r;
    for kb in [64usize, 256, 1024, 2048] {
        // As regedit writes it: 25 bytes a line.
        let mut s = String::from("Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\AruBench]\r\n\"Blob\"=hex:");
        let lines = kb * 1024 / 25;
        for i in 0..lines { s.push_str(&"0a,".repeat(24)); s.push_str("ff"); s.push_str(if i + 1 < lines { ",\\\r\n  " } else { "\r\n" }); }
        b(&format!("registry parse, one {kb} KB binary value ({} KB of text)", s.len() / 1024), 1, || r::parse(&s));
    }
    let mut s = String::from("Windows Registry Editor Version 5.00\r\n");
    for k in 0..20 { s.push_str(&format!("\r\n[HKEY_CURRENT_USER\\Software\\AruBench\\K{k}]\r\n")); for v in 0..1000 { s.push_str(&format!("\"Value number {v}\"=dword:{v:08x}\r\n")); } }
    b("registry parse 20 keys x 1000 values", 3, || r::parse(&s));
    let p = base.join("bench.reg");
    fs::write(&p, &s).unwrap();
    println!("import {:?}", r::import(&p.to_string_lossy(), false));
    let mut parsed = r::parse(&s);
    b("registry compare 20 keys x 1000 values", 3, || r::compare(&mut parsed));
    b("read_key 1000 values", 5, || r::win::read_key("HKEY_CURRENT_USER\\Software\\AruBench\\K1").map(|v| v.len()));
    let _ = std::process::Command::new("reg.exe").args(["delete", "HKCU\\Software\\AruBench", "/f"]).output();
}

fn db(base: &Path) {
    for (name, sync) in [("FULL (today)", "FULL"), ("NORMAL", "NORMAL")] {
        let p = base.join(format!("{sync}.db"));
        b(&format!("db open {name}"), 2, || crate::db::open(&p).unwrap());
        let c = crate::db::open(&p).unwrap();
        c.pragma_update(None, "synchronous", sync).unwrap();
        b(&format!("screentime::add {name}"), 300, || crate::system::screentime::add(&c, "2026-12-25", "chrome.exe", 5).unwrap());
        let mut i = 0;
        b(&format!("clipboard::remember {name}"), 260, || { i += 1; crate::system::clipboard::remember(&c, &format!("copied text number {i}")).unwrap() });
        b(&format!("set_setting {name}"), 100, || { i += 1; crate::db::set_setting(&c, "x", &i.to_string()).unwrap() });
    }
}

fn shot() {
    use crate::tools::mouse_helpers::kit::{capture, geom::Mon};
    b("grab 1024x768", 10, || capture::grab(&Mon { x: 0, y: 0, w: 1024, h: 768, unit: 1.0 }).map(|_| ()));
    for (w, h) in [(1920u32, 1080u32), (3840, 2160)] {
        let img = image::RgbaImage::from_fn(w, h, |x, y| if (x / 9 + y / 17) % 5 == 0 { image::Rgba([20, (x * y % 90) as u8, 40, 255]) } else { image::Rgba([245, 245, 247, 255]) });
        b(&format!("png {w}x{h}"), 6, || capture::png(&img).map(|p| p.len()));
    }
}

fn vault(base: &Path) {
    let v = base.join("vault");
    for i in 0..5000 { put(&v.join(format!("Folder {}/Note {i}.md", i % 25)), &format!("# Note {i}\n{}", "Some ordinary words in a line of a note.\n".repeat(50))); }
    b("vault::search 5000 notes, no hit", 4, || crate::vault::search(&v, "zebra").len());
    b("vault::tree 5000 notes", 4, || crate::vault::tree(&v));
    let files: Vec<PathBuf> = (0..5000).map(|i| v.join(format!("Folder {}/Note {i}.md", i % 25))).collect();
    b("fs::metadata x5000", 4, || files.iter().filter(|p| fs::metadata(p).is_ok()).count());
    b("fs::metadata missing x5000", 4, || files.iter().filter(|p| fs::metadata(p.with_extension("db-wal")).is_ok()).count());
    b("read_to_string x5000", 4, || files.iter().map(|p| fs::read_to_string(p).unwrap().len()).sum::<usize>());
}

fn pollers(base: &Path) {
    let home = base.join("home");
    std::env::set_var("USERPROFILE", &home);
    std::env::set_var("HOME", &home);
    std::env::set_var("LOCALAPPDATA", home.join("AppData/Local"));
    std::env::set_var("APPDATA", home.join("AppData/Roaming"));
    let now = || chrono::Utc::now().timestamp();
    let stamp = chrono::Utc::now().to_rfc3339();
    let today = chrono::Local::now().date_naive();
    let yes = |_: &str| true;
    b("codex_live, nothing there", 20, || crate::usage::codex_live(now()));
    b("agent_apps::live, nothing there", 20, || crate::agent_apps::live(now(), yes));
    b("claude_sessions::live, nothing there", 20, || crate::claude_sessions::live(now()));
    // Codex: 1000 logs over 100 days.
    for i in 0..1000 {
        let d = today - chrono::Duration::days(i / 10);
        put(&home.join(".codex/sessions").join(d.format("%Y/%m/%d").to_string()).join(format!("rollout-{i}.jsonl")), &format!("{{\"payload\":{{\"id\":\"{i}\",\"cwd\":\"C:/w\"}}}}\n{{\"timestamp\":\"{stamp}\",\"payload\":{{\"type\":\"task_complete\"}}}}\n"));
    }
    b("codex_live, 1000 logs", 40, || crate::usage::codex_live(now()));
    b("codex_completions_since, 1000 logs", 40, || crate::usage::codex_completions_since(0, now()));
    std::thread::sleep(Duration::from_secs(31));
    b("codex_live right after 30 s (walks)", 1, || crate::usage::codex_live(now()));
    // Claude: 20 sessions running (this process), 10 with nothing.
    let me = crate::terminal::running(std::process::id()).unwrap();
    for i in 0..30 {
        let ms = now() * 1000;
        put(&home.join(format!(".claude/sessions/{i}.json")), &format!("{{\"pid\":{},\"sessionId\":\"s{i}\",\"cwd\":\"C:/w{i}\",\"status\":\"busy\",\"startedAt\":{ms},\"statusUpdatedAt\":{ms},\"hostSessionId\":\"local_{i}\"}}", if i < 20 { me.pid } else { 999_999 }));
        put(&home.join(format!(".claude/projects/C--w{i}/s{i}.jsonl")), "{\"type\":\"user\",\"message\":{\"content\":\"hello there\"}}\n");
    }
    for i in 0..60 { put(&home.join(format!("AppData/Roaming/Claude/claude-code-sessions/acct/org{i}/x.json")), "{}"); }
    b("claude_sessions::live, 30 files, 20 live", 20, || println!("  {} rows", crate::claude_sessions::live(now()).len()));
    // Claude logs: 2000 in 50 projects.
    for i in 0..2000 { put(&home.join(format!(".claude/projects/p{}/{i}.jsonl", i % 50)), &format!("{{\"type\":\"assistant\",\"timestamp\":\"{stamp}\",\"cwd\":\"C:/w\",\"sessionId\":\"{i}\",\"message\":{{\"id\":\"m{i}\",\"content\":[]}}}}\n")); }
    let conn = std::sync::Mutex::new(crate::db::open(&base.join("stats.db")).unwrap());
    let dir = home.join(".claude/projects");
    b("claude_stats::index 2000 logs (first = first pass)", 10, || crate::claude_stats::index_dir(&conn, &dir));
    // Antigravity: 300 conversations, written now.
    for i in 0..300 {
        let p = home.join(format!(".gemini/antigravity/conversations/{i}.db"));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        let c = rusqlite::Connection::open(&p).unwrap();
        c.execute_batch("PRAGMA synchronous=OFF; CREATE TABLE steps(idx INTEGER PRIMARY KEY, step_type INT, status INT, metadata BLOB, step_payload BLOB); INSERT INTO steps VALUES(1,14,3,x'00',x'00');").unwrap();
    }
    b("agent_apps::live, 300 Antigravity chats", 20, || crate::agent_apps::live(now(), yes));
    b("antigravity::usage, 300 chats", 20, crate::antigravity::usage);
    for i in 0..300 { put(&home.join(format!(".copilot/session-state/s{i}/events.jsonl")), "{\"type\":\"session.start\",\"data\":{}}\n"); }
    b("agent_apps::live, + 300 Copilot sessions", 20, || crate::agent_apps::live(now(), yes));
    b("usage::snapshot", 20, || crate::usage::snapshot(base));
    // Chrome: a big Local State, 5 profiles.
    let ud = home.join("AppData/Local/Google/Chrome/User Data");
    let prof: Vec<String> = (0..5).map(|i| format!("\"Profile {i}\":{{\"name\":\"P{i}\"}}")).collect();
    put(&ud.join("Local State"), &format!("{{\"profile\":{{\"info_cache\":{{{}}}}},\"junk\":[{}0]}}", prof.join(","), "{\"a\":\"some text here\",\"b\":[1,2,3]},".repeat(30_000)));
    for i in 0..5 { put(&ud.join(format!("Profile {i}/Google Profile Picture.png")), &"x".repeat(40_000)); put(&ud.join(format!("Profile {i}/Preferences")), "{}"); }
    b("chrome::profiles, 1 MB Local State", 10, || crate::chrome::profiles().map(|v| v.len()));
    b("chrome_tabs::list", 10, || crate::tools::chrome_tabs::list(&Default::default()).map(|v| v.len()));
    let mut pend = crate::tools::chrome_tabs::Pending::new();
    pend.insert("Profile 1".into(), true);
    b("chrome_tabs::settle", 10, || crate::tools::chrome_tabs::settle(&mut pend));
}

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" { fn NtQueryInformationFile(h: HANDLE, io: *mut [usize; 2], buf: *mut u8, len: u32, class: u32) -> i32; }

/// Who has one file open, asked of the file system itself.
fn users_of(p: &str) -> Vec<u32> {
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle};
    let _ = std::ffi::OsStr::new(p).encode_wide();
    let Ok(f) = fs::OpenOptions::new().access_mode(0x80).share_mode(7).custom_flags(0x0200_0000).open(p) else { return vec![] };
    let mut buf = vec![0usize; 512];
    let mut io = [0usize; 2];
    let r = unsafe { NtQueryInformationFile(HANDLE(f.as_raw_handle()), &mut io, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, 47) };
    if r != 0 { println!("  NtQueryInformationFile {r:#x}"); return vec![]; }
    buf[1..1 + (buf[0] as u32 as usize).min(511)].iter().map(|p| *p as u32).collect()
}

fn peak_mb(h: HANDLE) -> f64 {
    use windows::Win32::System::ProcessStatus::*;
    let mut m = PROCESS_MEMORY_COUNTERS::default();
    unsafe { let _ = GetProcessMemoryInfo(h, &mut m, std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32); }
    m.PeakWorkingSetSize as f64 / 1048576.0
}

fn two(base: &Path) {
    use crate::system::procs as pr;
    use crate::tools::{file_in_use as f, registry_viewer as r};
    // Task manager's first look, in its parts.
    {
        use sysinfo::*;
        let kind = ProcessRefreshKind::nothing().with_cpu().with_memory().with_disk_usage().with_exe(UpdateKind::OnlyIfNotSet);
        let mut sys = System::new_with_specifics(RefreshKind::nothing());
        b("tm: refresh_cpu_all", 1, || sys.refresh_cpu_all());
        b("tm: first refresh_processes", 1, || sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind));
        println!("  sysinfo waits {:?}", sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        let mut exes: Vec<String> = sys.processes().values().filter_map(|p| p.exe().map(|e| e.to_string_lossy().into_owned())).collect();
        exes.sort(); exes.dedup();
        println!("  {} programs", exes.len());
        b("tm: display_name of every program (first, then again)", 5, || exes.iter().filter_map(|e| pr::imp::display_name(e)).count());
        b("tm: windowed_pids", 5, || pr::imp::windowed_pids().len());
    }
    b("tm: snapshot (first, then again)", 5, pr::snapshot);
    for kb in [256usize, 512, 1024] {
        let mut s = String::from("Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\AruBench]\r\n\"Blob\"=hex:");
        let lines = kb * 1024 / 25;
        for i in 0..lines { s.push_str(&"0a,".repeat(24)); s.push_str("ff"); s.push_str(if i + 1 < lines { ",\\\r\n  " } else { "\r\n" }); }
        let ser = |p: &r::Parsed| serde_json::to_string(p).unwrap();
        r::NEW_WAY.store(false, std::sync::atomic::Ordering::Relaxed);
        let old = ser(&r::parse(&s));
        b(&format!("reg {kb} KB old"), 3, || r::parse(&s));
        r::NEW_WAY.store(true, std::sync::atomic::Ordering::Relaxed);
        println!("  same result: {}", ser(&r::parse(&s)) == old);
        b(&format!("reg {kb} KB new"), 10, || r::parse(&s));
    }
    // What a PowerShell costs in memory.
    {
        use std::os::windows::{io::AsRawHandle, process::CommandExt};
        let mut c = std::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop | Select-Object -First 1) | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{Timeout=1; Brightness=50} | Out-Null"]).creation_flags(0x0800_0000).stderr(std::process::Stdio::null()).spawn().unwrap();
        let _ = c.wait();
        println!("BENCH one brightness PowerShell: peak {:.0} MB, cpu {:.0} ms", peak_mb(HANDLE(c.as_raw_handle())), times(HANDLE(c.as_raw_handle())));
    }
    let dir = base.join("fiu2");
    let files: Vec<String> = (0..200).map(|i| { let p = dir.join(format!("f{i}.txt")); put(&p, "x"); p.to_string_lossy().into_owned() }).collect();
    let arg = [dir.to_string_lossy().into_owned()];
    let mut kids: Vec<std::process::Child> = vec![];
    for more in [0, 150] {
        for _ in 0..more { kids.extend(std::process::Command::new("ping.exe").args(["-n", "600", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn()); }
        println!("--- {} processes", pr::snapshot().processes);
        let one = fs::File::open(&files[7]).unwrap();
        let two = fs::OpenOptions::new().read(true).open(&files[150]).unwrap();
        b("find: 200 files, 2 open", 4, || f::find(&arg).map(|r| r.checked));
        b("Restart Manager, 200 files at once", 4, || f::imp::holders_of(&files).map(|v| v.len()));
        b("Restart Manager, one file", 10, || f::imp::holders_of(&files[..1]).map(|v| v.len()));
        b("asking the file system about 200 files", 10, || files.iter().map(|p| users_of(p).len()).sum::<usize>());
        let me = std::process::id();
        let by_rm: Vec<usize> = (0..200).filter(|&i| f::imp::holders_of(&files[i..i + 1]).unwrap().iter().any(|h| h.0 == me)).collect();
        let by_fs: Vec<usize> = (0..200).filter(|&i| users_of(&files[i]).len() > 1 || !users_of(&files[i]).iter().all(|p| *p == me)).collect();
        println!("  Restart Manager says {by_rm:?}, file system says {by_fs:?}, raw {:?} {:?}", users_of(&files[7]), users_of(&files[8]));
        drop((one, two));
        b("terminal::running_of 1", 30, || crate::terminal::running_of(vec![me]));
        b("terminal::host_of", 30, || crate::terminal::host_of(me));
        b("procs::snapshot", 10, pr::snapshot);
    }
    for k in &mut kids { let _ = k.kill(); let _ = k.wait(); }
    // Ordinary pollers: a year of Antigravity chats, 3 Claude sessions.
    let home = base.join("home2");
    std::env::set_var("USERPROFILE", &home);
    std::env::set_var("APPDATA", home.join("AppData/Roaming"));
    let now = || chrono::Utc::now().timestamp();
    let ms = now() * 1000;
    let me = std::process::id();
    for i in 0..3 {
        put(&home.join(format!(".claude/sessions/{i}.json")), &format!("{{\"pid\":{me},\"sessionId\":\"s{i}\",\"cwd\":\"C:/w{i}\",\"status\":\"busy\",\"startedAt\":{ms},\"statusUpdatedAt\":{ms},\"hostSessionId\":\"local_{i}\"}}"));
        put(&home.join(format!(".claude/projects/C--w{i}/s{i}.jsonl")), "{\"type\":\"user\",\"message\":{\"content\":\"hello there\"}}\n");
    }
    for i in 0..3 { put(&home.join(format!("AppData/Roaming/Claude/claude-code-sessions/acct/org{i}/x.json")), "{}"); }
    b("claude_sessions::live, 3 sessions, 3 folders", 20, || crate::claude_sessions::live(now()).len());
    let old = std::time::SystemTime::now() - Duration::from_secs(20 * 86_400);
    for i in 0..300 { let p = home.join(format!(".gemini/antigravity/conversations/{i}.db")); put(&p, "x"); fs::File::options().write(true).open(&p).unwrap().set_modified(old).unwrap(); }
    b("agent_apps::live, 300 old Antigravity chats", 20, || crate::agent_apps::live(now(), |_| true).len());
}
