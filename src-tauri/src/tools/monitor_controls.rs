//! Monitor controls: change external monitor brightness, contrast, volume and input.
//! Called from the UI as `api.tool("monitor-controls", action, args)`. Owner: "Build window and keyboard tools".
//!
//! External screens are driven over DDC/CI (the monitor's own settings, the
//! ones its buttons change); a laptop's built-in screen through WMI, and
//! through PowerShell where that fails. Windows only: macOS keeps DDC behind private APIs.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;

use super::wk;

pub const BRIGHTNESS: u8 = 0x10;
pub const CONTRAST: u8 = 0x12;
pub const INPUT: u8 = 0x60;
pub const VOLUME: u8 = 0x62;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Level {
    pub value: u32,
    pub max: u32,
}

#[derive(Serialize, Clone, Debug)]
pub struct Screen {
    /// Pass back to "set".
    pub id: String,
    pub name: String,
    pub internal: bool,
    pub brightness: Option<Level>,
    pub contrast: Option<Level>,
    pub volume: Option<Level>,
    /// The current input and the ones the monitor says it has.
    pub input: Option<u32>,
    pub inputs: Vec<u32>,
}

/// VCP codes and their allowed values from a DDC capabilities string, e.g.
/// `(prot(monitor)type(lcd)vcp(10 12 60(0F 11 12) 62)mccs_ver(2.2))`.
pub fn parse_caps(caps: &str) -> Vec<(u8, Vec<u32>)> {
    let lower = caps.to_ascii_lowercase();
    let Some(start) = lower.find("vcp(") else { return Vec::new() };
    let bytes = lower.as_bytes();
    let mut i = start + 4;
    let mut depth = 1;
    let mut out: Vec<(u8, Vec<u32>)> = Vec::new();
    let mut tok = String::new();
    let mut inner: Option<Vec<u32>> = None;
    let flush = |tok: &mut String, inner: &mut Option<Vec<u32>>, out: &mut Vec<(u8, Vec<u32>)>| {
        if tok.is_empty() {
            return;
        }
        if let Ok(v) = u32::from_str_radix(tok, 16) {
            match inner.as_mut() {
                Some(list) => list.push(v),
                None => {
                    if v <= 0xFF {
                        out.push((v as u8, Vec::new()));
                    }
                }
            }
        }
        tok.clear();
    };
    while i < bytes.len() && depth > 0 {
        let c = bytes[i] as char;
        match c {
            '(' => {
                flush(&mut tok, &mut inner, &mut out);
                depth += 1;
                if depth == 2 {
                    inner = Some(Vec::new());
                }
            }
            ')' => {
                flush(&mut tok, &mut inner, &mut out);
                depth -= 1;
                if depth == 1 {
                    if let (Some(list), Some(last)) = (inner.take(), out.last_mut()) {
                        last.1 = list;
                    }
                }
            }
            c if c.is_ascii_hexdigit() => tok.push(c),
            _ => flush(&mut tok, &mut inner, &mut out),
        }
        i += 1;
    }
    out
}

/// What people call an input source value (MCCS 0x60).
pub fn input_name(v: u32) -> String {
    match v & 0xFF {
        0x01 => "VGA".into(),
        0x02 => "VGA 2".into(),
        0x03 => "DVI".into(),
        0x04 => "DVI 2".into(),
        0x0F => "DisplayPort".into(),
        0x10 => "DisplayPort 2".into(),
        0x11 => "HDMI".into(),
        0x12 => "HDMI 2".into(),
        0x13 => "HDMI 3".into(),
        0x1B => "USB-C".into(),
        0x19 | 0x1A => "Thunderbolt".into(),
        x => format!("Input {x:02X}"),
    }
}

static CHANGES: Newest = Newest::new();

/// A dragged slider sends changes faster than some screens take them. For each
/// slider (screen and code) one runs at a time, and of those waiting only the
/// newest is still wanted, so the screen always ends where the slider did.
struct Newest {
    lines: Mutex<BTreeMap<(String, u8), Line>>,
    moved: Condvar,
}

#[derive(Default)]
struct Line {
    newest: u64,
    busy: bool,
}

impl Newest {
    const fn new() -> Self {
        Newest { lines: Mutex::new(BTreeMap::new()), moved: Condvar::new() }
    }

    /// Runs `change` when its turn comes. Ok at once if a newer one takes its
    /// place: that one reports how it went.
    fn run(&self, slider: (String, u8), change: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        self.turn(slider, change).map(|_| ())
    }

    /// As `run`. Gives this change's number if it ran.
    fn turn(&self, slider: (String, u8), change: impl FnOnce() -> Result<(), String>) -> Result<Option<u64>, String> {
        let mut lines = self.lines.lock().unwrap();
        let line = lines.entry(slider.clone()).or_default();
        line.newest += 1;
        let mine = line.newest;
        self.moved.notify_all();
        loop {
            let line = lines.entry(slider.clone()).or_default();
            if line.newest != mine {
                return Ok(None);
            }
            if !line.busy {
                line.busy = true;
                break;
            }
            lines = self.moved.wait(lines).unwrap();
        }
        drop(lines);
        let _turn = Turn(self, slider);
        change().map(|()| Some(mine))
    }

    /// Runs `check` once the slider has rested for `rest` after change `mine`.
    /// Not at all if a newer change comes first.
    fn at_rest(&self, slider: (String, u8), mine: u64, rest: Duration, check: impl FnOnce()) {
        let until = Instant::now() + rest;
        let mut lines = self.lines.lock().unwrap();
        loop {
            let line = lines.entry(slider.clone()).or_default();
            if line.newest != mine {
                return;
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                line.busy = true;
                break;
            }
            lines = self.moved.wait_timeout(lines, left).unwrap().0;
        }
        drop(lines);
        let _turn = Turn(self, slider);
        check();
    }
}

/// Lets the next change go, also when this one panicked.
struct Turn<'a>(&'a Newest, (String, u8));

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        if let Some(line) = self.0.lines.lock().unwrap().get_mut(&self.1) {
            line.busy = false;
        }
        self.0.moved.notify_all();
    }
}

/// The sliders' changes come at most this far apart during a drag (150 ms), and then some.
const REST: Duration = Duration::from_millis(400);

/// Asking Windows itself about the built-in screen takes milliseconds.
#[cfg_attr(not(windows), allow(dead_code))]
static DIRECT: Direct = Direct::new(Duration::from_secs(4));

/// Calls into Windows that may never answer. The first one that takes longer
/// than `limit` is left behind on its own thread, and no more are made until
/// Aru restarts: PowerShell does it from then on.
#[cfg_attr(not(windows), allow(dead_code))]
struct Direct {
    limit: Duration,
    given_up: AtomicBool,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Direct {
    const fn new(limit: Duration) -> Self {
        Direct { limit, given_up: AtomicBool::new(false) }
    }

    fn given_up(&self) -> bool {
        self.given_up.load(Ordering::SeqCst)
    }

    fn give_up(&self) {
        self.given_up.store(true, Ordering::SeqCst);
    }

    fn ask<T: Send + 'static>(&self, call: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
        if self.given_up() {
            return Err("Windows didn't do it earlier".into());
        }
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("brightness".into())
            .spawn(move || {
                let _ = tx.send(call());
            })
            .map_err(|e| e.to_string())?;
        rx.recv_timeout(self.limit).unwrap_or_else(|_| {
            self.give_up();
            Err("Windows didn't answer".into())
        })
    }
}

/// Whether the screen is somewhere else than asked. Screens round to the
/// nearest of their own steps, on some laptops more than 10 apart.
#[cfg_attr(not(windows), allow(dead_code))]
fn elsewhere(asked: u32, now: u32) -> bool {
    asked.min(100).abs_diff(now) > 15
}

pub fn call(_app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    match action {
        "list" => wk::json(imp::list()?),
        "set" => {
            let id: String = wk::arg(&args, "id")?;
            let code: u8 = wk::arg(&args, "code")?;
            let value: u32 = wk::arg(&args, "value")?;
            if ![BRIGHTNESS, CONTRAST, INPUT, VOLUME].contains(&code) {
                return Err("Aru only changes brightness, contrast, volume and input".into());
            }
            if code == INPUT {
                imp::set(&id, code, value)?;
            } else if id == "internal" {
                let slider = (id.clone(), code);
                if let Some(mine) = CHANGES.turn(slider.clone(), || imp::set(&id, code, value))? {
                    CHANGES.at_rest(slider, mine, REST, || imp::check(value));
                }
            } else {
                CHANGES.run((id.clone(), code), || imp::set(&id, code, value))?;
            }
            Ok(Value::Null)
        }
        _ => Err(super::unknown("monitor-controls", action)),
    }
}

pub fn start(_app: &AppHandle) {}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::system::levels::wmi;
    use windows::core::{w, BOOL, BSTR};
    use windows::Win32::Devices::Display::{
        CapabilitiesRequestAndCapabilitiesReply, DestroyPhysicalMonitors, GetCapabilitiesStringLength, GetNumberOfPhysicalMonitorsFromHMONITOR,
        GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, SetVCPFeature, PHYSICAL_MONITOR,
    };
    use windows::Win32::Foundation::{E_UNEXPECTED, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::System::Wmi::{WBEM_E_NOT_SUPPORTED, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE};

    /// PowerShell needs half a second, several on a busy old PC.
    const POWERSHELL_LIMIT: Duration = Duration::from_secs(20);

    fn monitors() -> Vec<HMONITOR> {
        unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
            (*(data.0 as *mut Vec<HMONITOR>)).push(m);
            BOOL(1)
        }
        let mut out: Vec<HMONITOR> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize));
        }
        out
    }

    /// Run `f` on each physical monitor of each screen, then let them go.
    fn with_physical<T>(mut f: impl FnMut(String, &PHYSICAL_MONITOR) -> Option<T>) -> Vec<T> {
        let mut out = Vec::new();
        for (si, m) in monitors().into_iter().enumerate() {
            let mut n = 0u32;
            if unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n) }.is_err() || n == 0 {
                continue;
            }
            let mut phys = vec![PHYSICAL_MONITOR::default(); n as usize];
            if unsafe { GetPhysicalMonitorsFromHMONITOR(m, &mut phys) }.is_err() {
                continue;
            }
            for (pi, p) in phys.iter().enumerate() {
                if let Some(v) = f(format!("{si}:{pi}"), p) {
                    out.push(v);
                }
            }
            unsafe {
                let _ = DestroyPhysicalMonitors(&phys);
            }
        }
        out
    }

    fn get(p: &PHYSICAL_MONITOR, code: u8) -> Option<Level> {
        let (mut cur, mut max) = (0u32, 0u32);
        let ok = unsafe { GetVCPFeatureAndVCPFeatureReply(p.hPhysicalMonitor, code, None, &mut cur, Some(&mut max)) } != 0;
        (ok && max > 0).then_some(Level { value: cur, max })
    }

    fn caps(p: &PHYSICAL_MONITOR) -> Vec<(u8, Vec<u32>)> {
        let mut len = 0u32;
        if unsafe { GetCapabilitiesStringLength(p.hPhysicalMonitor, &mut len) } == 0 || len == 0 || len > 8192 {
            return Vec::new();
        }
        let mut buf = vec![0u8; len as usize];
        if unsafe { CapabilitiesRequestAndCapabilitiesReply(p.hPhysicalMonitor, &mut buf) } == 0 {
            return Vec::new();
        }
        parse_caps(&String::from_utf8_lossy(&buf))
    }

    /// The built-in screen's brightness; None where there is no such screen.
    fn brightness() -> windows::core::Result<Option<u32>> {
        // SAFETY: COM calls on this thread's own objects; every out pointer
        // points at a local that outlives the call.
        unsafe {
            let wmi = wmi::connect()?;
            let query = BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness");
            let list = wmi.ExecQuery(&BSTR::from("WQL"), &query, WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_FORWARD_ONLY, None);
            match list.and_then(|l| wmi::next(&l)) {
                Ok(Some(o)) => wmi::number(&o, w!("CurrentBrightness")).and_then(|v| u32::try_from(v).ok()).map(Some).ok_or_else(|| E_UNEXPECTED.into()),
                Ok(None) => Ok(None),
                // What a PC without one answers. PowerShell would hear the same.
                Err(e) if e.code().0 == WBEM_E_NOT_SUPPORTED.0 => Ok(None),
                Err(e) => Err(e),
            }
        }
    }

    fn set_brightness(value: u8) -> windows::core::Result<()> {
        // SAFETY: as in `brightness`.
        unsafe {
            let wmi = wmi::connect()?;
            let class = BSTR::from("WmiMonitorBrightnessMethods");
            let method = BSTR::from("WmiSetBrightness");
            let query = BSTR::from("SELECT * FROM WmiMonitorBrightnessMethods");
            let list = wmi.ExecQuery(&BSTR::from("WQL"), &query, WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_FORWARD_ONLY, None)?;
            let screen = wmi::next(&list)?.ok_or(E_UNEXPECTED)?;
            let mut path = VARIANT::default();
            screen.Get(w!("__PATH"), 0, &mut path, None, None)?;

            let mut about = None;
            wmi.GetObject(&class, WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut about), None)?;
            let mut takes = None;
            about.ok_or(E_UNEXPECTED)?.GetMethod(&method, 0, &mut takes, std::ptr::null_mut())?;
            let args = takes.ok_or(E_UNEXPECTED)?.SpawnInstance(0)?;
            args.Put(w!("Timeout"), 0, &VARIANT::from(1i32), 0)?;
            args.Put(w!("Brightness"), 0, &VARIANT::from(value), 0)?;
            // Stuck until now: PowerShell has already done this one.
            if DIRECT.given_up() {
                return Ok(());
            }
            wmi.ExecMethod(&BSTR::try_from(&path)?, &method, WBEM_GENERIC_FLAG_TYPE(0), None, &args, None, None)
        }
    }

    /// Says once in the log that PowerShell does it here.
    fn fell_back(e: &str) {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| crate::life::log(&format!("monitor controls: using PowerShell for the built-in screen ({e})")));
    }

    fn internal() -> Option<Screen> {
        let v = match DIRECT.ask(|| brightness().map_err(|e| e.to_string())) {
            Ok(v) => v?,
            Err(e) => {
                fell_back(&e);
                powershell_brightness()?
            }
        };
        Some(Screen {
            id: "internal".into(),
            name: "Built-in screen".into(),
            internal: true,
            brightness: Some(Level { value: v.min(100), max: 100 }),
            contrast: None,
            volume: None,
            input: None,
            inputs: Vec::new(),
        })
    }

    fn powershell_brightness() -> Option<u32> {
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction Stop | Select-Object -First 1).CurrentBrightness"])
            .creation_flags_hidden()
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse().ok()
    }

    fn powershell_set_brightness(value: u8) -> Result<(), String> {
        let cmd = format!(
            "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop | Select-Object -First 1) | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1; Brightness={value}}} | Out-Null"
        );
        let mut run = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &cmd])
            .creation_flags_hidden()
            .spawn()
            .map_err(|e| e.to_string())?;
        // What got Aru's own call stuck can get this one stuck too, and the next change waits for it.
        let until = Instant::now() + POWERSHELL_LIMIT;
        let st = loop {
            if let Some(st) = run.try_wait().map_err(|e| e.to_string())? {
                break st;
            }
            if Instant::now() >= until {
                let _ = run.kill();
                let _ = run.wait();
                return Err("Windows didn't change the brightness".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        if st.success() { Ok(()) } else { Err("Windows didn't change the brightness".into()) }
    }

    /// After a drag: where Windows said the change was done but the screen
    /// didn't move, PowerShell does it, now and from then on.
    pub fn check(value: u32) {
        if DIRECT.given_up() {
            return;
        }
        if let Ok(Some(now)) = DIRECT.ask(|| brightness().map_err(|e| e.to_string())) {
            if elsewhere(value, now) {
                DIRECT.give_up();
                fell_back(&format!("asked for {value}, still at {now}"));
                let _ = powershell_set_brightness(value.min(100) as u8);
            }
        }
    }

    trait Hidden {
        fn creation_flags_hidden(&mut self) -> &mut Self;
    }
    impl Hidden for std::process::Command {
        fn creation_flags_hidden(&mut self) -> &mut Self {
            use std::os::windows::process::CommandExt;
            self.creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        }
    }

    pub fn list() -> Result<Vec<Screen>, String> {
        let mut out: Vec<Screen> = Vec::new();
        out.extend(internal());
        let mut n = 0;
        out.extend(with_physical(|id, p| {
            n += 1;
            let brightness = get(p, BRIGHTNESS);
            let contrast = get(p, CONTRAST);
            let volume = get(p, VOLUME);
            let input = get(p, INPUT).map(|l| l.value & 0xFF);
            if brightness.is_none() && contrast.is_none() && input.is_none() {
                return None;
            }
            let caps = caps(p);
            let inputs = caps.iter().find(|(c, _)| *c == INPUT).map(|(_, v)| v.clone()).unwrap_or_default();
            let raw = p.szPhysicalMonitorDescription;
            let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
            let desc = String::from_utf16_lossy(&raw[..end]).trim().to_string();
            let name = if desc.is_empty() || desc.contains("Generic") { format!("Monitor {n}") } else { desc };
            Some(Screen { id, name, internal: false, brightness, contrast, volume, input, inputs })
        }));
        if out.is_empty() {
            return Err("No screen here can be changed from Windows. External monitors need DDC/CI switched on in their own menu.".into());
        }
        Ok(out)
    }

    pub fn set(id: &str, code: u8, value: u32) -> Result<(), String> {
        if id == "internal" {
            if code != BRIGHTNESS {
                return Err("The built-in screen only has brightness".into());
            }
            let value = value.min(100) as u8;
            let Err(e) = DIRECT.ask(move || set_brightness(value).map_err(|e| e.to_string())) else { return Ok(()) };
            fell_back(&e);
            return powershell_set_brightness(value);
        }
        let done = with_physical(|pid, p| (pid == id).then(|| unsafe { SetVCPFeature(p.hPhysicalMonitor, code, value) } != 0));
        match done.first() {
            Some(true) => Ok(()),
            Some(false) => Err("The monitor didn't accept that. Check DDC/CI is on in its menu.".into()),
            None => Err("That monitor isn't connected any more".into()),
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn list() -> Result<Vec<Screen>, String> {
        Err("Monitor controls are Windows only for now".into())
    }
    pub fn set(_id: &str, _code: u8, _value: u32) -> Result<(), String> {
        Err("Monitor controls are Windows only for now".into())
    }

    pub fn check(_: u32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_vcp_codes_from_capabilities() {
        let caps = "(prot(monitor)type(LCD)model(P2419H)cmds(01 02 03 07 0C E3 F3)vcp(02 04 05 08 10 12 14(05 08 0B 0C) 16 18 1A 52 60(0F 11 12) AA(01 02) AC AE B2 B6 C6 C8 C9 D6(01 04 05) DC(00 03 05) DF E0 E1 E2(00 1D 02 04 0E 12 14) F0(0C) F1 F2 FD)mswhql(1)asset_eep(40)mccs_ver(2.1))";
        let v = parse_caps(caps);
        assert!(v.iter().any(|(c, _)| *c == 0x10));
        assert_eq!(v.iter().find(|(c, _)| *c == 0x60).map(|(_, l)| l.clone()), Some(vec![0x0F, 0x11, 0x12]));
        assert_eq!(v.iter().find(|(c, _)| *c == 0x14).map(|(_, l)| l.len()), Some(4));
        assert!(!v.iter().any(|(c, _)| *c == 0x01), "cmds() are not vcp codes");
        assert!(parse_caps("garbage").is_empty());
    }

    #[test]
    fn names_inputs() {
        assert_eq!(input_name(0x11), "HDMI");
        assert_eq!(input_name(0x0F), "DisplayPort");
        assert_eq!(input_name(0x1B), "USB-C");
        assert_eq!(input_name(0x7E), "Input 7E");
    }

    /// Waits until `n` changes were asked for on `slider`.
    fn asked(q: &Newest, slider: &(String, u8), n: u64) {
        while q.lines.lock().unwrap().get(slider).is_none_or(|l| l.newest < n) {
            std::thread::yield_now();
        }
    }

    #[test]
    fn a_drag_on_a_slow_screen_skips_to_the_newest() {
        let q = Newest::new();
        let slider = ("internal".to_string(), BRIGHTNESS);
        let ran = Mutex::new(vec![]);
        // Held while the screen is still busy with the first change.
        let screen = Mutex::new(());
        let busy = screen.lock().unwrap();
        std::thread::scope(|s| {
            for i in 0..20u64 {
                let (q, slider, ran, screen) = (&q, &slider, &ran, &screen);
                s.spawn(move || {
                    let change = || {
                        ran.lock().unwrap().push(i);
                        drop(screen.lock().unwrap());
                        Ok(())
                    };
                    assert_eq!(q.run(slider.clone(), change), Ok(()));
                });
                asked(q, slider, i + 1);
                // The first is under way before the rest are asked for.
                while ran.lock().unwrap().is_empty() {
                    std::thread::yield_now();
                }
            }
            // Another slider doesn't wait for this one.
            assert_eq!(q.run(("0:0".into(), CONTRAST), || Err("no".into())), Err("no".into()));
            drop(busy);
        });
        assert_eq!(*ran.lock().unwrap(), [0, 19]);
    }

    #[test]
    fn a_change_that_fails_lets_the_next_one_go() {
        let q = Newest::new();
        let slider = ("0:0".to_string(), VOLUME);
        assert_eq!(q.run(slider.clone(), || Err("no".into())), Err("no".into()));
        let crashed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| q.run(slider.clone(), || panic!("on purpose"))));
        assert!(crashed.is_err());
        assert_eq!(q.run(slider, || Ok(())), Ok(()));
    }

    #[test]
    fn a_call_windows_never_answers_is_left_behind() {
        let direct = Direct::new(Duration::from_millis(50));
        assert_eq!(direct.ask(|| Ok(40)), Ok(40));
        assert_eq!(direct.ask(|| Err::<u32, _>("no".into())), Err("no".into()));
        assert!(!direct.given_up(), "an answer, even a no, is not stuck");

        let q = Newest::new();
        let slider = ("internal".to_string(), BRIGHTNESS);
        let (hold, stuck) = mpsc::channel::<()>();
        let set = |call: Box<dyn FnOnce() -> Result<(), String> + Send>| {
            let mut by_powershell = false;
            let done = q.run(slider.clone(), || {
                direct.ask(call).or_else(|_| {
                    by_powershell = true;
                    Ok(())
                })
            });
            (done, by_powershell)
        };
        assert_eq!(set(Box::new(move || stuck.recv().map_err(|e| e.to_string()))), (Ok(()), true));
        // The first is still stuck, and the slider works.
        assert_eq!(set(Box::new(|| panic!("asked again"))), (Ok(()), true));
        assert!(direct.given_up());
        drop(hold);
    }

    #[test]
    fn the_screen_is_looked_at_once_after_a_drag() {
        let q = Newest::new();
        let slider = ("internal".to_string(), BRIGHTNESS);
        let looked = Mutex::new(vec![]);
        std::thread::scope(|s| {
            for i in 1..=10u64 {
                let mine = q.turn(slider.clone(), || Ok(())).unwrap().unwrap();
                let (q, slider, looked) = (&q, slider.clone(), &looked);
                // Only the last rests: the others would wait for an hour.
                let rest = if i == 10 { Duration::ZERO } else { Duration::from_secs(3600) };
                s.spawn(move || q.at_rest(slider, mine, rest, || looked.lock().unwrap().push(i)));
            }
        });
        assert_eq!(*looked.lock().unwrap(), [10]);
        assert_eq!(q.run(slider, || Ok(())), Ok(()));
    }

    #[test]
    fn a_screen_that_rounds_to_its_own_steps_has_moved() {
        assert!(!elsewhere(47, 40) && !elsewhere(0, 14) && !elsewhere(200, 100));
        assert!(elsewhere(40, 100) && elsewhere(100, 80));
    }
}
