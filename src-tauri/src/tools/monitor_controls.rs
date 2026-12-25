//! Monitor controls: change external monitor brightness, contrast, volume and input.
//! Called from the UI as `api.tool("monitor-controls", action, args)`. Owner: "Build window and keyboard tools".
//!
//! External screens are driven over DDC/CI (the monitor's own settings, the
//! ones its buttons change); a laptop's built-in screen through WMI, and
//! through PowerShell where that fails. Windows only: macOS keeps DDC behind private APIs.

use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex};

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
        let mut lines = self.lines.lock().unwrap();
        let line = lines.entry(slider.clone()).or_default();
        line.newest += 1;
        let mine = line.newest;
        self.moved.notify_all();
        loop {
            let line = lines.entry(slider.clone()).or_default();
            if line.newest != mine {
                return Ok(());
            }
            if !line.busy {
                line.busy = true;
                break;
            }
            lines = self.moved.wait(lines).unwrap();
        }
        drop(lines);
        let _turn = Turn(self, slider);
        change()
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
            wmi.ExecMethod(&BSTR::try_from(&path)?, &method, WBEM_GENERIC_FLAG_TYPE(0), None, &args, None, None)
        }
    }

    /// Says once in the log that PowerShell does it here.
    fn fell_back(e: &windows::core::Error) {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| crate::life::log(&format!("monitor controls: using PowerShell for the built-in screen ({e})")));
    }

    fn internal() -> Option<Screen> {
        let v = match brightness() {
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
            let Err(e) = set_brightness(value) else { return Ok(()) };
            fell_back(&e);
            let cmd = format!(
                "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop | Select-Object -First 1) | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1; Brightness={value}}} | Out-Null"
            );
            let st = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command", &cmd])
                .creation_flags_hidden()
                .status()
                .map_err(|e| e.to_string())?;
            return if st.success() { Ok(()) } else { Err("Windows didn't change the brightness".into()) };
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
}
