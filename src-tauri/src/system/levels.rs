//! Speaker volume and screen brightness, as they change: the pill shows the
//! new level for a moment (`notch:level`).
//!
//! Nothing here polls. Each system tells Aru when a level changes: Core Audio
//! callbacks and a WMI event on Windows, Core Audio listeners on a Mac,
//! `pactl subscribe` and the kernel's backlight file on Linux. While nobody
//! touches a level, every thread here is asleep.
//!
//! Not covered: a Mac's own screen brightness (macOS keeps it behind private
//! APIs) and external monitors (they don't report changes).

use std::sync::mpsc::{channel, Sender};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};

/// What the notch shows. `value` is a percentage; Linux can go past 100.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Level {
    pub kind: &'static str,
    pub value: i32,
    pub muted: bool,
}

/// What a system reported. (A Mac doesn't report its brightness.)
#[cfg_attr(target_os = "macos", allow(dead_code))]
#[derive(Clone, Debug, PartialEq)]
pub enum Reading {
    /// Where the volume stands on a speaker Aru just started to follow (at
    /// start, or when headphones took over): remembered, not shown.
    VolumeIs { value: i32, muted: bool },
    Volume { value: i32, muted: bool },
    BrightnessIs(i32),
    Brightness(i32),
}

/// Screens with a light sensor drift by a point or two all day; a key press
/// moves a lot more.
const BRIGHTNESS_STEP: i32 = 3;

/// Decides which readings are news. Systems also report a level that didn't
/// change (Linux does whenever a sound starts), and those stay quiet.
#[derive(Default)]
pub struct Tracker {
    volume: Option<(i32, bool)>,
    brightness: Option<i32>,
}

impl Tracker {
    pub fn step(&mut self, r: Reading) -> Option<Level> {
        match r {
            Reading::VolumeIs { value, muted } => {
                self.volume = Some((value, muted));
                None
            }
            Reading::BrightnessIs(value) => {
                self.brightness = Some(value);
                None
            }
            Reading::Volume { value, muted } => {
                let before = self.volume.replace((value, muted));
                (before != Some((value, muted))).then_some(Level { kind: "volume", value, muted })
            }
            Reading::Brightness(value) => {
                let before = self.brightness.replace(value);
                before.is_none_or(|b| (value - b).abs() >= BRIGHTNESS_STEP).then_some(Level { kind: "brightness", value, muted: false })
            }
        }
    }

    /// A burst (a held key, a dragged slider): only the newest of each kind.
    pub fn burst(&mut self, readings: impl IntoIterator<Item = Reading>) -> Vec<Level> {
        let mut out: Vec<Level> = vec![];
        for level in readings.into_iter().filter_map(|r| self.step(r)) {
            out.retain(|l| l.kind != level.kind);
            out.push(level);
        }
        out
    }
}

/// A 0..1 volume as a percentage. (Linux reports percentages itself.)
#[cfg_attr(target_os = "linux", allow(dead_code))]
fn percent(v: f32) -> i32 {
    (v * 100.0).round() as i32
}

pub fn start(app: &AppHandle) {
    let (tx, rx) = channel::<Reading>();
    imp::watch(tx);
    let app = app.clone();
    spawn("aru-levels", move || {
        let mut tracker = Tracker::default();
        while let Ok(first) = rx.recv() {
            crate::life::guarded(|| {
                for level in tracker.burst(std::iter::once(first).chain(rx.try_iter())) {
                    if crate::notch::alert_on(&app, level.kind) {
                        let _ = app.emit_to(crate::notch::LABEL, "notch:level", level);
                    }
                }
            });
            // A dragged slider reports far more often than anyone can read.
            std::thread::sleep(Duration::from_millis(40));
        }
    });
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(f) {
        crate::life::log(&format!("{name}: {e}"));
    }
}

/// Windows' own answers about the built-in screen (its `ROOT\WMI` part).
#[cfg(windows)]
pub mod wmi {
    use windows::core::{Result, BSTR, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
        RPC_C_IMP_LEVEL_IMPERSONATE,
    };
    use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::System::Wmi::{IEnumWbemClassObject, IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_INFINITE};

    /// # Safety
    /// COM calls: what this returns stays on the calling thread.
    pub unsafe fn connect() -> Result<IWbemServices> {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
        let none = BSTR::new();
        let wmi = locator.ConnectServer(&BSTR::from("ROOT\\WMI"), &none, &none, &none, 0, &none, None)?;
        CoSetProxyBlanket(&wmi, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
        Ok(wmi)
    }

    /// Sleeps until there is one.
    ///
    /// # Safety
    /// As for `connect`.
    pub unsafe fn next(list: &IEnumWbemClassObject) -> Result<Option<IWbemClassObject>> {
        let mut row = [None];
        let mut got = 0;
        list.Next(WBEM_INFINITE, &mut row, &mut got).ok()?;
        Ok(row[0].take())
    }

    /// # Safety
    /// As for `connect`.
    pub unsafe fn number(o: &IWbemClassObject, name: PCWSTR) -> Option<i32> {
        let mut v = VARIANT::default();
        o.Get(name, 0, &mut v, None, None).ok()?;
        i32::try_from(&v).ok()
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{implement, BSTR, PCWSTR};
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl};
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
        AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};
    use windows::Win32::System::Wmi::{WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY};

    use super::wmi::{connect, next, number};

    pub fn watch(tx: Sender<Reading>) {
        let volume = tx.clone();
        spawn("aru-volume-watch", move || {
            if let Err(e) = follow_volume(volume) {
                crate::life::log(&format!("levels: volume: {e}"));
            }
        });
        spawn("aru-brightness-watch", move || follow_brightness(tx));
    }

    /// Runs on an audio thread of Windows', so it only passes the level on.
    #[implement(IAudioEndpointVolumeCallback)]
    struct Changed(Sender<Reading>);
    impl IAudioEndpointVolumeCallback_Impl for Changed_Impl {
        fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
            // SAFETY: Windows keeps `data` valid for the length of the call.
            if let Some(d) = unsafe { data.as_ref() } {
                let _ = self.0.send(Reading::Volume { value: percent(d.fMasterVolume), muted: d.bMuted.as_bool() });
            }
            Ok(())
        }
    }

    /// Says when another speaker becomes the default.
    #[implement(IMMNotificationClient)]
    struct Speakers(Sender<()>);
    impl IMMNotificationClient_Impl for Speakers_Impl {
        fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _id: &PCWSTR) -> windows::core::Result<()> {
            if flow == eRender && role == eMultimedia {
                let _ = self.0.send(());
            }
            Ok(())
        }
        fn OnDeviceStateChanged(&self, _id: &PCWSTR, _state: DEVICE_STATE) -> windows::core::Result<()> {
            Ok(())
        }
        fn OnDeviceAdded(&self, _id: &PCWSTR) -> windows::core::Result<()> {
            Ok(())
        }
        fn OnDeviceRemoved(&self, _id: &PCWSTR) -> windows::core::Result<()> {
            Ok(())
        }
        fn OnPropertyValueChanged(&self, _id: &PCWSTR, _key: &PROPERTYKEY) -> windows::core::Result<()> {
            Ok(())
        }
    }

    fn follow_volume(tx: Sender<Reading>) -> windows::core::Result<()> {
        let (moved, speaker) = channel();
        // SAFETY: COM calls on this thread's own apartment. The callbacks are
        // reference counted and taken back before their speaker is let go.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let client: IMMNotificationClient = Speakers(moved).into();
            devices.RegisterEndpointNotificationCallback(&client)?;
            loop {
                // No speaker at all is fine: wait until there is one.
                let bound = follow_speaker(&devices, &tx).ok();
                if speaker.recv().is_err() {
                    return Ok(());
                }
                if let Some((endpoint, callback)) = bound {
                    let _ = endpoint.UnregisterControlChangeNotify(&callback);
                }
            }
        }
    }

    unsafe fn follow_speaker(devices: &IMMDeviceEnumerator, tx: &Sender<Reading>) -> windows::core::Result<(IAudioEndpointVolume, IAudioEndpointVolumeCallback)> {
        let endpoint: IAudioEndpointVolume = devices.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let _ = tx.send(Reading::VolumeIs { value: percent(endpoint.GetMasterVolumeLevelScalar()?), muted: endpoint.GetMute()?.as_bool() });
        let callback: IAudioEndpointVolumeCallback = Changed(tx.clone()).into();
        endpoint.RegisterControlChangeNotify(&callback)?;
        Ok((endpoint, callback))
    }

    /// A laptop's own screen. On a PC without one the query fails, and this ends.
    fn follow_brightness(tx: Sender<Reading>) {
        // Signing in starts Aru before Windows has all its services up.
        for wait in [30, 120, 0] {
            match brightness_events(&tx) {
                Ok(()) => return,
                Err(e) if wait == 0 => crate::life::log(&format!("levels: screen brightness isn't reported here ({e})")),
                Err(_) => std::thread::sleep(Duration::from_secs(wait)),
            }
        }
    }

    fn brightness_events(tx: &Sender<Reading>) -> windows::core::Result<()> {
        // SAFETY: COM calls on this thread's own apartment; every out pointer
        // points at a local that outlives the call.
        unsafe {
            let wmi = connect()?;
            let flags = WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_FORWARD_ONLY;
            let wql = BSTR::from("WQL");
            let now = wmi.ExecQuery(&wql, &BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness"), flags, None)?;
            let Some(level) = next(&now)?.and_then(|o| number(&o, windows::core::w!("CurrentBrightness"))) else { return Ok(()) };
            let _ = tx.send(Reading::BrightnessIs(level));
            let changes = wmi.ExecNotificationQuery(&wql, &BSTR::from("SELECT * FROM WmiMonitorBrightnessEvent"), flags, None)?;
            while let Some(o) = next(&changes)? {
                if let Some(level) = number(&o, windows::core::w!("Brightness")) {
                    if tx.send(Reading::Brightness(level)).is_err() {
                        break;
                    }
                }
            }
            Ok(())
        }
    }
}

/// The parts of macOS's Core Audio that Aru listens to.
#[cfg(target_os = "macos")]
pub mod coreaudio {
    use std::ffi::c_void;
    use std::sync::mpsc::Sender;

    pub type Id = u32;
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Address {
        selector: u32,
        scope: u32,
        element: u32,
    }
    type Listener = unsafe extern "C" fn(Id, u32, *const Address, *mut c_void) -> i32;

    #[link(name = "CoreAudio", kind = "framework")]
    extern "C" {
        fn AudioObjectGetPropertyData(id: Id, address: *const Address, qualifier_size: u32, qualifier: *const c_void, size: *mut u32, data: *mut c_void) -> i32;
        fn AudioObjectAddPropertyListener(id: Id, address: *const Address, listener: Listener, client: *mut c_void) -> i32;
        fn AudioObjectRemovePropertyListener(id: Id, address: *const Address, listener: Listener, client: *mut c_void) -> i32;
    }
    // The main volume (`vmvc`) is answered by AudioToolbox.
    #[link(name = "AudioToolbox", kind = "framework")]
    extern "C" {}

    const fn code(s: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*s)
    }
    /// kAudioObjectSystemObject
    pub const SYSTEM: Id = 1;
    pub const DEFAULT_OUTPUT: Address = Address { selector: code(b"dOut"), scope: code(b"glob"), element: 0 };
    pub const DEVICES: Address = Address { selector: code(b"dev#"), scope: code(b"glob"), element: 0 };
    pub const VOLUME: Address = Address { selector: code(b"vmvc"), scope: code(b"outp"), element: 0 };
    pub const MUTE: Address = Address { selector: code(b"mute"), scope: code(b"outp"), element: 0 };

    /// `T` must be the property's own type (a UInt32 or a Float32 here).
    pub fn get<T: Copy + Default>(id: Id, address: Address) -> Option<T> {
        let mut v = T::default();
        let mut size = std::mem::size_of::<T>() as u32;
        // SAFETY: `v` is `size` bytes, and Core Audio writes no more than that.
        let err = unsafe { AudioObjectGetPropertyData(id, &address, 0, std::ptr::null(), &mut size, &mut v as *mut T as *mut c_void) };
        (err == 0 && size as usize == std::mem::size_of::<T>()).then_some(v)
    }

    /// Sends `()` each time one of the properties it is attached to changes.
    /// Never freed: macOS may still be calling it as it is taken off, and on
    /// more than one thread, which a `Sender` allows (it is `Sync`).
    #[derive(Clone, Copy)]
    pub struct Bell(&'static Sender<()>);

    impl Bell {
        pub fn new(tx: Sender<()>) -> Self {
            Bell(Box::leak(Box::new(tx)))
        }
        fn client(self) -> *mut c_void {
            self.0 as *const Sender<()> as *mut c_void
        }
        pub fn attach(self, id: Id, address: Address) -> bool {
            // SAFETY: the client pointer lives as long as the app.
            unsafe { AudioObjectAddPropertyListener(id, &address, ring, self.client()) == 0 }
        }
        pub fn detach(self, id: Id, address: Address) {
            // SAFETY: as in `attach`.
            unsafe {
                AudioObjectRemovePropertyListener(id, &address, ring, self.client());
            }
        }
    }

    unsafe extern "C" fn ring(_id: Id, _n: u32, _addresses: *const Address, client: *mut c_void) -> i32 {
        let _ = (*(client as *const Sender<()>)).send(());
        0
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::coreaudio::{get, Bell, Id, DEFAULT_OUTPUT, MUTE, SYSTEM, VOLUME};
    use super::*;

    fn read(id: Id) -> Option<(i32, bool)> {
        // Some outputs (many HDMI screens) have no volume macOS can change.
        let v = get::<f32>(id, VOLUME)?;
        Some((percent(v), get::<u32>(id, MUTE).unwrap_or(0) != 0))
    }

    pub fn watch(tx: Sender<Reading>) {
        spawn("aru-volume-watch", move || {
            let (ring, rang) = channel();
            let bell = Bell::new(ring);
            if !bell.attach(SYSTEM, DEFAULT_OUTPUT) {
                return crate::life::log("levels: macOS doesn't report volume changes");
            }
            let mut following: Option<Id> = None;
            loop {
                let output = get::<Id>(SYSTEM, DEFAULT_OUTPUT).filter(|id| *id != 0);
                let switched = output != following;
                if switched {
                    for address in [VOLUME, MUTE] {
                        if let Some(old) = following {
                            bell.detach(old, address);
                        }
                        if let Some(new) = output {
                            bell.attach(new, address);
                        }
                    }
                    following = output;
                }
                if let Some((value, muted)) = output.and_then(read) {
                    let r = if switched { Reading::VolumeIs { value, muted } } else { Reading::Volume { value, muted } };
                    if tx.send(r).is_err() {
                        return;
                    }
                }
                if rang.recv().is_err() {
                    return;
                }
            }
        });
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::system::audio;
    use crate::system::linux::has;
    use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    use std::path::Path;
    use std::process::Stdio;

    pub fn watch(tx: Sender<Reading>) {
        if has("pactl") {
            let volume = tx.clone();
            spawn("aru-volume-watch", move || follow_volume(volume));
        }
        if let Some(dir) = screen(Path::new("/sys/class/backlight")) {
            spawn("aru-brightness-watch", move || {
                if let Err(e) = follow_brightness(&dir, &tx) {
                    crate::life::log(&format!("levels: brightness: {e}"));
                }
            });
        }
    }

    /// `pactl subscribe` ends when the sound server does (an update, a
    /// restart), so it is started again, less and less often.
    fn follow_volume(tx: Sender<Reading>) {
        let mut wait = Duration::from_secs(5);
        loop {
            let began = std::time::Instant::now();
            if let Err(e) = volume_events(&tx) {
                crate::life::log(&format!("levels: volume: {e}"));
            }
            if began.elapsed() > Duration::from_secs(60) {
                wait = Duration::from_secs(5);
            }
            std::thread::sleep(wait);
            wait = (wait * 2).min(Duration::from_secs(600));
        }
    }

    fn volume_events(tx: &Sender<Reading>) -> Result<(), String> {
        let mut cmd = crate::system::linux::command("pactl");
        cmd.arg("subscribe").env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
        // SAFETY: prctl is safe to call between fork and exec. It ends pactl
        // with Aru, even if Aru is killed.
        unsafe {
            cmd.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let out = child.stdout.take().ok_or("no output")?;
        let (ring, rang) = channel();
        spawn("aru-volume-events", move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if about_speakers(&line) && ring.send(()).is_err() {
                    break;
                }
            }
        });
        let mut following = None;
        loop {
            if let Ok((sink, value, muted)) = audio::speaker() {
                let r = if following.as_ref() == Some(&sink) { Reading::Volume { value, muted } } else { Reading::VolumeIs { value, muted } };
                following = Some(sink);
                if tx.send(r).is_err() {
                    let _ = child.kill();
                }
            }
            if rang.recv().is_err() {
                break; // pactl has ended
            }
            // A held key sends many at once: one look answers them all.
            while rang.try_recv().is_ok() {}
        }
        let _ = child.wait();
        Ok(())
    }

    /// "Event 'change' on sink #1", or on the server (another default sink).
    pub fn about_speakers(line: &str) -> bool {
        line.contains("'change' on sink #") || line.contains("'change' on server")
    }

    /// The laptop screen's backlight. Some laptops list the same screen
    /// twice; the kernel says to prefer firmware, then platform, then raw.
    pub fn screen(class: &Path) -> Option<std::path::PathBuf> {
        let rank = |d: &Path| match std::fs::read_to_string(d.join("type")).unwrap_or_default().trim() {
            "firmware" => 0,
            "platform" => 1,
            _ => 2,
        };
        std::fs::read_dir(class).ok()?.flatten().map(|e| e.path()).filter(|d| brightness(d).is_some()).min_by_key(|d| (rank(d), d.clone()))
    }

    pub fn brightness(dir: &Path) -> Option<i32> {
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok()?.trim().parse::<f64>().ok();
        let (now, max) = (read("brightness")?, read("max_brightness")?);
        (max > 0.0).then(|| (now / max * 100.0).round() as i32)
    }

    /// The kernel wakes readers of `actual_brightness` whenever it changes,
    /// by the keys or by a slider.
    fn follow_brightness(dir: &Path, tx: &Sender<Reading>) -> std::io::Result<()> {
        let mut file = std::fs::File::open(dir.join("actual_brightness"))?;
        let mut text = String::new();
        let mut first = true;
        loop {
            // Reading it to the end is what arms the next wake-up.
            text.clear();
            file.seek(SeekFrom::Start(0))?;
            file.read_to_string(&mut text)?;
            if let Some(v) = brightness(dir) {
                let r = if std::mem::take(&mut first) { Reading::BrightnessIs(v) } else { Reading::Brightness(v) };
                if tx.send(r).is_err() {
                    return Ok(());
                }
            }
            let mut fd = libc::pollfd { fd: file.as_raw_fd(), events: libc::POLLPRI | libc::POLLERR, revents: 0 };
            // SAFETY: one valid pollfd, for the length of the call.
            if unsafe { libc::poll(&mut fd, 1, -1) } < 0 {
                let e = std::io::Error::last_os_error();
                if e.kind() != std::io::ErrorKind::Interrupted {
                    return Err(e);
                }
            }
            // A fade is many small steps: look at most 20 times a second.
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod imp {
    use super::*;
    pub fn watch(_tx: Sender<Reading>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vol(value: i32, muted: bool) -> Reading {
        Reading::Volume { value, muted }
    }

    /// Windows and macOS call back on their own threads, several at a time.
    #[test]
    fn callbacks_may_share_a_sender() {
        fn shared<T: Sync>() {}
        shared::<Sender<Reading>>();
        shared::<Sender<()>>();
    }

    #[test]
    fn only_a_change_is_shown() {
        let mut t = Tracker::default();
        assert_eq!(t.step(Reading::VolumeIs { value: 40, muted: false }), None, "starting up shows nothing");
        assert_eq!(t.step(vol(40, false)), None, "a sound starting reports the same level");
        assert_eq!(t.step(vol(42, false)), Some(Level { kind: "volume", value: 42, muted: false }));
        assert_eq!(t.step(vol(42, true)), Some(Level { kind: "volume", value: 42, muted: true }));
        assert_eq!(t.step(Reading::VolumeIs { value: 80, muted: false }), None, "headphones taking over");
        assert_eq!(t.step(vol(80, false)), None);
    }

    #[test]
    fn a_light_sensor_drifting_stays_quiet() {
        let mut t = Tracker::default();
        assert_eq!(t.step(Reading::BrightnessIs(50)), None);
        for v in [51, 52, 54, 55] {
            assert_eq!(t.step(Reading::Brightness(v)), None);
        }
        assert_eq!(t.step(Reading::Brightness(65)), Some(Level { kind: "brightness", value: 65, muted: false }));
    }

    #[test]
    fn a_burst_shows_where_it_ended() {
        let mut t = Tracker::default();
        t.step(Reading::VolumeIs { value: 40, muted: false });
        t.step(Reading::BrightnessIs(50));
        let shown = t.burst([vol(42, false), vol(44, false), Reading::Brightness(60), vol(46, false)]);
        assert_eq!(shown.iter().map(|l| (l.kind, l.value)).collect::<Vec<_>>(), [("brightness", 60), ("volume", 46)]);
        assert!(t.burst([vol(46, false)]).is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_events_and_backlight() {
        assert!(imp::about_speakers("Event 'change' on sink #1"));
        assert!(imp::about_speakers("Event 'change' on server #-1"));
        assert!(!imp::about_speakers("Event 'change' on sink-input #7"));
        assert!(!imp::about_speakers("Event 'new' on client #12"));

        let class = std::env::temp_dir().join(format!("aru-backlight-{}", std::process::id()));
        for (name, kind, now, max) in [("amdgpu_bl1", "raw", "32768", "65535"), ("acpi_video0", "firmware", "7", "10"), ("broken", "firmware", "", "0")] {
            let d = class.join(name);
            std::fs::create_dir_all(&d).unwrap();
            for (f, v) in [("type", kind), ("brightness", now), ("max_brightness", max)] {
                std::fs::write(d.join(f), format!("{v}\n")).unwrap();
            }
        }
        let picked = imp::screen(&class).unwrap();
        assert!(picked.ends_with("acpi_video0"));
        assert_eq!(imp::brightness(&picked), Some(70));
        assert_eq!(imp::brightness(&class.join("amdgpu_bl1")), Some(50));
        assert_eq!(imp::screen(&class.join("nothing")), None);
        let _ = std::fs::remove_dir_all(&class);
    }

    /// Prints what this computer reports for 25 seconds, to try its keys.
    /// `cargo test --lib prints_what -- --ignored --nocapture`
    #[test]
    #[ignore = "waits for you to change the volume or brightness"]
    fn prints_what_the_system_reports() {
        let (tx, rx) = channel();
        imp::watch(tx);
        let began = std::time::Instant::now();
        while let Some(left) = Duration::from_secs(25).checked_sub(began.elapsed()) {
            if let Ok(r) = rx.recv_timeout(left) {
                println!("{:>5} ms {r:?}", began.elapsed().as_millis());
            }
        }
    }

    /// Changes the real volume a little and back, and waits to be told.
    /// `cargo test --lib levels -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a sound device; changes the volume for a moment"]
    fn the_system_reports_a_real_change() {
        use crate::system::audio;
        let (tx, rx) = channel();
        imp::watch(tx);
        let wait = Duration::from_secs(8);
        let mut start = None;
        while let Ok(r) = rx.recv_timeout(wait) {
            println!("start: {r:?}");
            if matches!(r, Reading::VolumeIs { .. }) {
                start = Some(r);
                break;
            }
        }
        assert!(start.is_some(), "no volume to start from");
        std::thread::sleep(Duration::from_secs(1));
        let before = audio::mixer().unwrap().volume;
        let target = if before > 0.5 { before - 0.04 } else { before + 0.04 };
        audio::set_master(target).unwrap();
        let heard = std::iter::from_fn(|| rx.recv_timeout(wait).ok()).inspect(|r| println!("heard: {r:?}")).any(|r| matches!(r, Reading::Volume { value, .. } if value == percent(target)));
        audio::set_master(before).unwrap();
        assert!(heard, "the change was never reported");
    }
}
