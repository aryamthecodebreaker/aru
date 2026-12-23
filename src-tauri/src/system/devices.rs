//! Batteries of connected Bluetooth devices: headphones, mice, keyboards.
//! The notch says how full one is when it connects and warns once when it
//! runs low; the System panel lists them.
//!
//! Aru only reads what the system already knows. It never searches for
//! devices and never connects to one. A device that connects or leaves wakes
//! this up. Windows and macOS don't announce a battery going down, so there
//! Aru also looks again every few minutes; Linux does announce it.

use std::collections::HashMap;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::AppHandle;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Device {
    /// Its Bluetooth address: two mice can share a name.
    pub id: String,
    pub name: String,
    /// 0..=100. The emptier bud, for a pair of them.
    pub battery: u8,
    /// Each part of a set: "Left 80%, right 75%, case 50%".
    pub parts: Option<String>,
}

#[derive(Default, Debug, PartialEq)]
pub struct Scan {
    pub found: Vec<Device>,
    /// Something is connected that hasn't said its level. Most need a few
    /// seconds after connecting; some never do.
    pub silent: bool,
    /// Windows only: the last level of each device that is off now, by id.
    /// Windows keeps showing it after the device is back, until the device
    /// says a new one.
    pub leftover: Vec<(String, u8)>,
}

/// At or under this, a device gets its one warning.
const LOW: u8 = 15;
/// Charged past this, it may be warned about again.
const CHARGED: u8 = 30;
/// Mice drop off when they sleep and come back at a touch: that isn't news
/// each time.
const QUIET: Duration = Duration::from_secs(3 * 3600);
/// How long a device that just connected may take to say a new level, where
/// the first one read can be left over from last time.
const PATIENCE: Duration = Duration::from_secs(if cfg!(windows) { 15 } else { 0 });

#[derive(Default)]
struct Known {
    connected: bool,
    warned: bool,
    announced: Option<Instant>,
    /// Its level when it was last seen switched off.
    leftover: Option<u8>,
    /// Just connected: since when, and the level at the last look.
    arriving: Option<(Instant, Option<u8>)>,
}

/// Decides what is worth a word: (title, body).
pub struct Tracker {
    known: HashMap<String, Known>,
    patience: Duration,
}

impl Tracker {
    pub fn new(patience: Duration) -> Self {
        Tracker { known: HashMap::new(), patience }
    }

    /// A device just connected and its level can't be trusted yet: look again soon.
    pub fn waiting(&self) -> bool {
        self.known.values().any(|k| k.arriving.is_some())
    }

    pub fn stop_waiting(&mut self) {
        self.known.values_mut().for_each(|k| k.arriving = None);
    }

    /// `starting`: Aru is still finding out what was connected before it ran,
    /// which isn't news.
    pub fn step(&mut self, scan: &Scan, now: Instant, starting: bool) -> Vec<(String, String)> {
        for (id, k) in self.known.iter_mut() {
            if !scan.found.iter().any(|d| d.id == *id) {
                k.connected = false;
                k.arriving = None;
            }
        }
        for (id, level) in &scan.leftover {
            self.known.entry(id.clone()).or_default().leftover = Some(*level);
        }
        let mut out = vec![];
        for d in &scan.found {
            let k = self.known.entry(d.id.clone()).or_default();
            let mut arrived = !std::mem::replace(&mut k.connected, true);
            if arrived && !starting && !self.patience.is_zero() {
                k.arriving = Some((now, None));
            }
            if let Some((since, last)) = k.arriving {
                // Believe a level once it isn't the old one and has held for
                // two looks. One that never moves is right after all.
                let settled = last == Some(d.battery) && k.leftover != Some(d.battery);
                if !settled && now.saturating_duration_since(since) < self.patience {
                    k.arriving = Some((since, Some(d.battery)));
                    continue;
                }
                k.arriving = None;
                arrived = true;
            }
            if d.battery >= CHARGED {
                k.warned = false;
            }
            if d.battery <= LOW && !k.warned {
                k.warned = true;
                k.announced = Some(now);
                out.push((d.name.clone(), format!("Battery low: {}% left", d.battery)));
            } else if arrived {
                let recent = k.announced.is_some_and(|t| now.saturating_duration_since(t) < QUIET);
                k.announced = Some(now);
                if !starting && !recent {
                    out.push((d.name.clone(), d.parts.clone().unwrap_or_else(|| format!("Connected, {}% battery", d.battery))));
                }
            }
        }
        out
    }
}

/// How often to look again while something is connected.
const RECHECK: Option<Duration> = if cfg!(target_os = "linux") { None } else { Some(Duration::from_secs(if cfg!(windows) { 300 } else { 600 })) };
/// Connecting takes a moment, and the level comes a little later still.
const SETTLE: Duration = Duration::from_secs(3);

pub fn start(app: &AppHandle) {
    let app = app.clone();
    let spawned = std::thread::Builder::new().name("aru-devices".into()).spawn(move || {
        let (tx, rx) = channel::<()>();
        imp::watch(tx.clone());
        let mut tracker = Tracker::new(PATIENCE);
        let mut connected = false;
        // Looks left at a device that hasn't said its level yet.
        let mut asks = 2;
        let mut starting = true;
        loop {
            // `tx` lives here too, so the channel never closes.
            let woke = match if tracker.waiting() { Some(SETTLE) } else if asks > 0 { Some(SETTLE * 2) } else if connected { RECHECK } else { None } {
                Some(d) => rx.recv_timeout(d) != Err(RecvTimeoutError::Timeout),
                None => rx.recv().is_ok(),
            };
            crate::life::guarded(|| {
                if woke {
                    std::thread::sleep(SETTLE);
                    while rx.try_recv().is_ok() {}
                    asks = 2;
                }
                asks -= i32::from(asks > 0);
                // Switched off: don't look at all.
                if !crate::notch::alert_on(&app, "device") {
                    asks = 0;
                    tracker.stop_waiting();
                    return;
                }
                let scan = scan();
                connected = !scan.found.is_empty() || (scan.silent && cfg!(target_os = "macos"));
                if !scan.silent {
                    asks = 0;
                }
                for (title, body) in tracker.step(&scan, Instant::now(), starting) {
                    crate::notch::alert(&app, "device", title, body, None);
                }
                starting &= asks > 0;
            });
        }
    });
    if let Err(e) = spawned {
        crate::life::log(&format!("aru-devices: {e}"));
    }
}

/// Every connected device that has a level, by name.
pub fn scan() -> Scan {
    let mut s = imp::scan();
    s.found.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    s
}

// ------------------------------------------------------------------ Windows

/// One Bluetooth entry in Windows' device tree. A device has several: itself
/// (`BTHENUM\DEV_<address>`, or `BTHLE\DEV_<address>`), which knows its name
/// and whether it's connected, and one per service, one of which (hands-free)
/// has the battery level of a headset.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Debug, Default)]
struct Node {
    instance: String,
    name: Option<String>,
    connected: Option<bool>,
    battery: Option<u8>,
}

/// The 12 hex digits of the address in an instance id such as
/// `BTHENUM\DEV_38184C123456\7&2A&0&BLUETOOTHDEVICE_38184C123456` or
/// `BTHENUM\{0000111E-...}_VID&0002054C_PID&0D58\7&2A&0&38184C123456_C00000000`.
#[cfg_attr(not(windows), allow(dead_code))]
fn address(instance: &str) -> Option<String> {
    let mac = |s: &str| (s.len() == 12 && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_ascii_uppercase());
    let mut parts = instance.split('\\').skip(1);
    let kind = parts.next()?;
    if let Some(a) = kind.strip_prefix("DEV_") {
        return mac(a);
    }
    mac(parts.next()?.rsplit('&').next()?.split('_').next()?)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn from_nodes(nodes: &[Node]) -> Scan {
    let mut out = Scan::default();
    let level = |d: &Node, id: &String| {
        let own = d.battery.or_else(|| nodes.iter().filter(|n| address(&n.instance).as_ref() == Some(id)).find_map(|n| n.battery));
        own.filter(|b| *b <= 100)
    };
    for d in nodes.iter().filter(|n| n.instance.contains("\\DEV_") && n.connected != Some(true)) {
        let Some(id) = address(&d.instance) else { continue };
        if let Some(battery) = level(d, &id) {
            out.leftover.push((id, battery));
        }
    }
    let low_energy = |n: &Node| n.instance.starts_with("BTHLE");
    let mut seen: Vec<&Node> = vec![];
    for d in nodes.iter().filter(|n| n.instance.contains("\\DEV_") && n.connected == Some(true)) {
        let Some(id) = address(&d.instance) else { continue };
        match level(d, &id) {
            // Some headsets show up twice, as a classic and a low-energy
            // device. Two of the same kind are two devices.
            Some(_) if seen.iter().any(|x| x.name == d.name && low_energy(x) != low_energy(d)) => {}
            Some(battery) => {
                seen.push(d);
                out.found.push(Device { id, name: d.name.clone().unwrap_or_else(|| "Bluetooth device".into()), battery, parts: None });
            }
            None => out.silent = true,
        }
    }
    out
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows::core::{GUID, HSTRING, PCWSTR};
    use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
    use windows::Devices::Enumeration::{DeviceInformation, DeviceWatcher};
    use windows::Foundation::TypedEventHandler;
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_DevNode_PropertyW, CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW, CM_Locate_DevNodeW, CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT,
        CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS,
    };
    use windows::Win32::Devices::Properties::DEVPROPTYPE;
    use windows::Win32::Foundation::DEVPROPKEY;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    /// DEVPKEY_Device_FriendlyName
    const NAME: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    /// The level the Settings app shows (a byte, in percent), and whether the
    /// device is connected (a boolean byte). Neither is in Microsoft's docs.
    const BATTERY: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };
    const CONNECTED: DEVPROPKEY = DEVPROPKEY { fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29), pid: 15 };

    /// Told when a paired device connects or leaves.
    pub fn watch(tx: Sender<()>) {
        // SAFETY: this thread belongs to `start`, and stays for good.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let connected = BluetoothConnectionStatus::Connected;
        for query in [BluetoothDevice::GetDeviceSelectorFromConnectionStatus(connected), BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(connected)] {
            match query.and_then(|q| listen(&q, &tx)) {
                // Letting go of it would end the watching.
                Ok(watcher) => std::mem::forget(watcher),
                Err(e) => crate::life::log(&format!("devices: Windows doesn't report Bluetooth devices ({e})")),
            }
        }
    }

    fn listen(query: &HSTRING, tx: &Sender<()>) -> windows::core::Result<DeviceWatcher> {
        let w = DeviceInformation::CreateWatcherAqsFilter(query)?;
        let t = tx.clone();
        w.Added(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(());
            Ok(())
        }))?;
        let t = tx.clone();
        w.Removed(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(());
            Ok(())
        }))?;
        // Windows sends the two above only if this one is taken as well.
        w.Updated(&TypedEventHandler::new(|_, _| Ok(())))?;
        w.Start()?;
        Ok(w)
    }

    fn instances(enumerator: &str) -> Vec<Vec<u16>> {
        let filter = HSTRING::from(enumerator);
        let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
        let mut len = 0u32;
        // SAFETY: the buffer is as long as the call is told.
        unsafe {
            if CM_Get_Device_ID_List_SizeW(&mut len, &filter, flags) != CR_SUCCESS || len == 0 {
                return vec![];
            }
            let mut buf = vec![0u16; len as usize];
            if CM_Get_Device_ID_ListW(&filter, &mut buf, flags) != CR_SUCCESS {
                return vec![];
            }
            buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(|s| s.iter().copied().chain([0]).collect()).collect()
        }
    }

    fn property(node: u32, key: &DEVPROPKEY) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; 512];
        let mut len = buf.len() as u32;
        let mut kind = DEVPROPTYPE::default();
        // SAFETY: Windows writes at most `len` bytes, and says how many.
        let r = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, Some(buf.as_mut_ptr()), &mut len, 0) };
        buf.truncate(len as usize);
        (r == CR_SUCCESS && !buf.is_empty()).then_some(buf)
    }

    fn text(b: Vec<u8>) -> String {
        let wide: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
        String::from_utf16_lossy(&wide)
    }

    pub fn scan() -> Scan {
        let mut nodes = vec![];
        for id in ["BTHENUM", "BTHLE"].into_iter().flat_map(instances) {
            let mut node = 0u32;
            // SAFETY: `id` ends in a zero.
            if unsafe { CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
                continue;
            }
            let byte = |key| property(node, key).map(|b| b[0]);
            nodes.push(Node {
                instance: String::from_utf16_lossy(&id[..id.len() - 1]).to_ascii_uppercase(),
                name: property(node, &NAME).map(text).filter(|n| !n.is_empty()),
                connected: byte(&CONNECTED).map(|b| b != 0),
                battery: byte(&BATTERY),
            });
        }
        from_nodes(&nodes)
    }
}

// --------------------------------------------------------------------- macOS

/// `system_profiler SPBluetoothDataType -json`: connected devices are under
/// `device_connected`, each as `{"AirPods": {"device_batteryLevelLeft": "80%"}}`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn from_profiler(json: &str) -> Scan {
    let mut out = Scan::default();
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return out };
    let adapters = v["SPBluetoothDataType"].as_array().into_iter().flatten();
    for (name, d) in adapters.filter_map(|a| a["device_connected"].as_array()).flatten().filter_map(|d| d.as_object()).flatten() {
        let level = |part: &str| d[format!("device_batteryLevel{part}")].as_str()?.trim_end_matches('%').trim().parse::<u8>().ok().filter(|p| *p <= 100);
        let (left, right, case) = (level("Left"), level("Right"), level("Case"));
        let Some(battery) = level("Main").or_else(|| left.into_iter().chain(right).min()) else {
            out.silent = true;
            continue;
        };
        let parts: Vec<String> = [("left", left), ("right", right), ("case", case)].into_iter().filter_map(|(n, p)| Some(format!("{n} {}%", p?))).collect();
        let parts = (parts.len() > 1).then(|| parts.join(", ")).map(|p| p[..1].to_uppercase() + &p[1..]);
        out.found.push(Device { id: d["device_address"].as_str().unwrap_or(name).to_string(), name: name.clone(), battery, parts });
    }
    out
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use crate::system::levels::coreaudio::{Bell, DEVICES, SYSTEM};

    /// Asking macOS for Bluetooth events needs a permission prompt. Headphones
    /// also show up as a sound device, and Core Audio reports those freely;
    /// mice and keyboards are picked up by the regular look.
    pub fn watch(tx: Sender<()>) {
        Bell::new(tx).attach(SYSTEM, DEVICES);
    }

    pub fn scan() -> Scan {
        std::process::Command::new("/usr/sbin/system_profiler")
            .args(["SPBluetoothDataType", "-json"])
            .output()
            .map(|o| from_profiler(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    }
}

// --------------------------------------------------------------------- Linux

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use zbus::blocking::{fdo, Connection, MessageIterator};
    use zbus::zvariant::OwnedValue;
    use zbus::{names::OwnedInterfaceName, MatchRule};

    const BLUEZ: &str = "org.bluez";
    const DEVICE: &str = "org.bluez.Device1";
    const BATTERY: &str = "org.bluez.Battery1";
    type Props = HashMap<String, OwnedValue>;

    /// BlueZ says when a device connects and when its level changes.
    pub fn watch(tx: Sender<()>) {
        std::thread::spawn(move || {
            if let Err(e) = listen(&tx) {
                crate::life::log(&format!("devices: no Bluetooth news on this system ({e})"));
            }
        });
    }

    fn listen(tx: &Sender<()>) -> zbus::Result<()> {
        let bus = Connection::system()?;
        let rule = MatchRule::builder().msg_type(zbus::message::Type::Signal).sender(BLUEZ)?.build();
        for m in MessageIterator::for_match_rule(rule, &bus, Some(64))? {
            if matters(&m?) && tx.send(()).is_err() {
                break;
            }
        }
        Ok(())
    }

    /// While something is searching for devices, BlueZ reports the signal
    /// strength of everything nearby several times a second. Not our business.
    fn matters(m: &zbus::Message) -> bool {
        let header = m.header();
        match header.member().map(|m| m.as_str()) {
            Some("PropertiesChanged") => m
                .body()
                .deserialize::<(String, Props, Vec<String>)>()
                .is_ok_and(|(interface, changed, _)| interface == BATTERY || (interface == DEVICE && changed.contains_key("Connected"))),
            Some("InterfacesAdded") => {
                m.body().deserialize::<(zbus::zvariant::OwnedObjectPath, HashMap<String, Props>)>().is_ok_and(|(_, added)| added.contains_key(BATTERY))
            }
            _ => false,
        }
    }

    pub fn scan() -> Scan {
        read().unwrap_or_default()
    }

    fn read() -> zbus::Result<Scan> {
        let bus = Connection::system()?;
        // Asking BlueZ directly would start it on a PC that has it stopped.
        if !fdo::DBusProxy::new(&bus)?.name_has_owner(BLUEZ.try_into()?)? {
            return Ok(Scan::default());
        }
        let objects = fdo::ObjectManagerProxy::new(&bus, BLUEZ, "/")?.get_managed_objects()?;
        let mut out = Scan::default();
        for interfaces in objects.values() {
            let part = |name: &str| interfaces.iter().find(|(k, _): &(&OwnedInterfaceName, _)| k.as_str() == name).map(|(_, v)| v);
            let Some(d) = part(DEVICE) else { continue };
            if !d.get("Connected").is_some_and(|v| bool::try_from(v).unwrap_or(false)) {
                continue;
            }
            let word = |k: &str| d.get(k).and_then(|v| <&str>::try_from(v).ok()).map(str::to_string);
            let level = part(BATTERY).and_then(|b| b.get("Percentage")).and_then(|v| u8::try_from(v).ok()).filter(|p| *p <= 100);
            match level {
                Some(battery) => out.found.push(Device {
                    id: word("Address").unwrap_or_default(),
                    name: word("Alias").or_else(|| word("Name")).unwrap_or_else(|| "Bluetooth device".into()),
                    battery,
                    parts: None,
                }),
                None => out.silent = true,
            }
        }
        Ok(out)
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod imp {
    use super::*;
    pub fn watch(_tx: Sender<()>) {}
    pub fn scan() -> Scan {
        Scan::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str, battery: u8) -> Device {
        Device { id: name.into(), name: name.into(), battery, parts: None }
    }

    fn on(found: &[Device]) -> Scan {
        Scan { found: found.to_vec(), ..Scan::default() }
    }

    #[test]
    fn waits_for_the_level_of_today() {
        let look = |t: &mut Tracker, level, now| t.step(&on(&[dev("Buds", level)]), now, false);
        let after = |s| Instant::now() + Duration::from_secs(s);
        let off = Scan { leftover: vec![("Buds".into(), 50)], ..Scan::default() };
        let mut t = Tracker::new(Duration::from_secs(15));
        t.step(&off, after(0), true);
        assert!(!t.waiting());
        // Windows still says 50% from yesterday; the buds then say 40%.
        assert!(look(&mut t, 50, after(3)).is_empty());
        assert!(look(&mut t, 50, after(6)).is_empty());
        assert!(t.waiting());
        assert!(look(&mut t, 40, after(9)).is_empty(), "one look isn't enough");
        assert_eq!(look(&mut t, 40, after(12)), [("Buds".to_string(), "Connected, 40% battery".to_string())]);
        assert!(!t.waiting());
        assert!(look(&mut t, 40, after(15)).is_empty());

        // Still at the old level when time is up: it was right.
        let mut t = Tracker::new(Duration::from_secs(15));
        t.step(&off, after(0), true);
        assert!(look(&mut t, 50, after(3)).is_empty());
        assert_eq!(look(&mut t, 50, after(19)), [("Buds".to_string(), "Connected, 50% battery".to_string())]);

        // A low level from last time is no reason to warn, and leaving ends the wait.
        let mut t = Tracker::new(Duration::from_secs(15));
        t.step(&Scan { leftover: vec![("Buds".into(), 5)], ..Scan::default() }, after(0), true);
        assert!(look(&mut t, 5, after(3)).is_empty());
        assert!(t.step(&off, after(6), false).is_empty());
        assert!(!t.waiting());
    }

    #[test]
    fn says_it_once_when_a_device_connects() {
        let mut t = Tracker::new(Duration::ZERO);
        let t0 = Instant::now();
        assert!(t.step(&on(&[dev("Mouse", 60)]), t0, true).is_empty(), "already there at the start");
        assert_eq!(t.step(&on(&[dev("Mouse", 60), dev("Buds", 80)]), t0, false), [("Buds".to_string(), "Connected, 80% battery".to_string())]);
        assert!(t.step(&on(&[dev("Mouse", 59), dev("Buds", 79)]), t0, false).is_empty());
        // A mouse that sleeps and wakes up all day.
        assert!(t.step(&on(&[]), t0 + Duration::from_secs(60), false).is_empty());
        assert!(t.step(&on(&[dev("Buds", 79)]), t0 + Duration::from_secs(90), false).is_empty());
        assert!(t.step(&on(&[]), t0 + Duration::from_secs(120), false).is_empty());
        assert_eq!(t.step(&on(&[dev("Buds", 70)]), t0 + QUIET + Duration::from_secs(120), false).len(), 1, "the next day it is news again");
    }

    #[test]
    fn warns_once_when_low() {
        let mut t = Tracker::new(Duration::ZERO);
        let now = Instant::now();
        t.step(&on(&[dev("Buds", 20)]), now, false);
        assert_eq!(t.step(&on(&[dev("Buds", 15)]), now, false), [("Buds".to_string(), "Battery low: 15% left".to_string())]);
        assert!(t.step(&on(&[dev("Buds", 10)]), now, false).is_empty());
        assert!(t.step(&on(&[dev("Buds", 20)]), now, false).is_empty());
        assert!(t.step(&on(&[dev("Buds", 14)]), now, false).is_empty(), "hovering around the limit");
        assert!(t.step(&on(&[dev("Buds", 90)]), now, false).is_empty());
        assert_eq!(t.step(&on(&[dev("Buds", 12)]), now, false).len(), 1, "charged since: warn again");
    }

    #[test]
    fn windows_device_tree() {
        let node = |instance: &str, name: &str, connected, battery| Node { instance: instance.into(), name: Some(name.into()), connected, battery };
        let nodes = [
            node(r"BTHENUM\DEV_38184C123456\7&2A&0&BLUETOOTHDEVICE_38184C123456", "WH-1000XM4", Some(true), None),
            node(r"BTHENUM\{0000110B-0000-1000-8000-00805F9B34FB}_VID&0002054C_PID&0D58\7&2A&0&38184C123456_C00000000", "WH-1000XM4", None, None),
            node(r"BTHENUM\{0000111E-0000-1000-8000-00805F9B34FB}_VID&0002054C_PID&0D58\7&2A&0&38184C123456_C00000000", "WH-1000XM4 Hands-Free AG", None, Some(80)),
            // Off: its last level is still there, and out of date.
            node(r"BTHENUM\DEV_001122334455\7&2A&0&BLUETOOTHDEVICE_001122334455", "Old speaker", Some(false), Some(40)),
            node(r"BTHLE\DEV_D1D2D3D4D5D6\8&1&0&D1D2D3D4D5D6", "MX Master 3", Some(true), Some(55)),
            node(r"BTHENUM\DEV_AABBCCDDEEFF\7&2A&0&BLUETOOTHDEVICE_AABBCCDDEEFF", "Phone", Some(true), None),
        ];
        let s = from_nodes(&nodes);
        assert_eq!(s.found.iter().map(|d| (d.name.as_str(), d.battery)).collect::<Vec<_>>(), [("WH-1000XM4", 80), ("MX Master 3", 55)]);
        assert!(s.silent, "the phone says nothing");
        assert_eq!(s.leftover, [("001122334455".to_string(), 40)]);
        // One headset seen as both kinds is one device; two mice of a kind are two.
        let twins = [
            node(r"BTHENUM\DEV_000000000001\1", "Headset", Some(true), Some(70)),
            node(r"BTHLE\DEV_000000000002\1", "Headset", Some(true), Some(70)),
            node(r"BTHLE\DEV_000000000003\1", "Mouse", Some(true), Some(90)),
            node(r"BTHLE\DEV_000000000004\1", "Mouse", Some(true), Some(9)),
        ];
        assert_eq!(from_nodes(&twins).found.iter().map(|d| (d.name.as_str(), d.battery)).collect::<Vec<_>>(), [("Headset", 70), ("Mouse", 90), ("Mouse", 9)]);
        assert_eq!(address(r"BTHENUM\BTHMODEM\1"), None);
        assert_eq!(address("BTHENUM"), None);
    }

    #[test]
    fn mac_profiler_report() {
        let s = from_profiler(
            r#"{"SPBluetoothDataType":[{"controller_properties":{},"device_connected":[
              {"AirPods Pro":{"device_address":"AA:BB","device_batteryLevelCase":"50%","device_batteryLevelLeft":"80%","device_batteryLevelRight":"75%"}},
              {"Magic Mouse":{"device_address":"CC:DD","device_batteryLevelMain":"62%"}},
              {"Speaker":{"device_address":"EE:FF"}}],
              "device_not_connected":[{"Old":{"device_batteryLevelMain":"9%"}}]}]}"#,
        );
        assert_eq!(s.found.len(), 2);
        assert_eq!((s.found[0].battery, s.found[0].parts.as_deref()), (75, Some("Left 80%, right 75%, case 50%")));
        assert_eq!((s.found[1].name.as_str(), s.found[1].battery, s.found[1].parts.clone()), ("Magic Mouse", 62, None));
        assert!(s.silent);
        assert_eq!(from_profiler("not json"), Scan::default());
    }

    /// What is connected to this computer right now.
    /// `cargo test --lib devices -- --ignored --nocapture`
    #[test]
    #[ignore = "prints this computer's own devices"]
    fn this_computer() {
        println!("{:?}", scan());
    }
}
