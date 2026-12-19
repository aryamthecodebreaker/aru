//! Volume panel: default speaker volume and mute, microphone mute, and each
//! app's own volume (Windows audio sessions).

use serde::Serialize;

#[derive(Serialize, Debug, Clone)]
pub struct AppVolume {
    pub pid: u32,
    pub name: String,
    /// 0..=1
    pub volume: f32,
    pub muted: bool,
    pub active: bool,
}

#[derive(Serialize, Debug, Clone, Default)]
pub struct Mixer {
    pub volume: f32,
    pub muted: bool,
    pub mic_muted: Option<bool>,
    pub apps: Vec<AppVolume>,
}

pub use imp::{mixer, set_app_mute, set_app_volume, set_master, set_master_mute, set_mic_mute};

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::system::screentime;
    use windows::core::Interface;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        eCapture, eCommunications, eMultimedia, eRender, AudioSessionStateActive,
        IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
        ISimpleAudioVolume, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    fn com() {
        // Already-initialised threads (the UI thread is STA) return an error
        // we can ignore; COM is usable either way.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
    }

    fn device(capture: bool) -> Result<IMMDevice, String> {
        com();
        unsafe {
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| e.to_string())?;
            if capture {
                en.GetDefaultAudioEndpoint(eCapture, eCommunications)
            } else {
                en.GetDefaultAudioEndpoint(eRender, eMultimedia)
            }
            .map_err(|_| {
                if capture {
                    "No microphone found."
                } else {
                    "No speakers found."
                }
                .to_string()
            })
        }
    }

    fn endpoint(capture: bool) -> Result<IAudioEndpointVolume, String> {
        let d = device(capture)?;
        unsafe { d.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string()) }
    }

    fn process_name(pid: u32) -> String {
        if pid == 0 {
            return "System sounds".into();
        }
        screentime::process_exe(pid)
            .map(|e| screentime::pretty(&e))
            .unwrap_or_else(|| format!("App {pid}"))
    }

    fn sessions() -> Result<Vec<(u32, ISimpleAudioVolume, bool)>, String> {
        let d = device(false)?;
        let mut out = vec![];
        unsafe {
            let mgr: IAudioSessionManager2 =
                d.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())?;
            let list = mgr.GetSessionEnumerator().map_err(|e| e.to_string())?;
            for i in 0..list.GetCount().map_err(|e| e.to_string())? {
                let Ok(ctl) = list.GetSession(i) else {
                    continue;
                };
                let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let pid = ctl2.GetProcessId().unwrap_or(0);
                let active = ctl
                    .GetState()
                    .map(|s| s == AudioSessionStateActive)
                    .unwrap_or(false);
                let Ok(simple) = ctl.cast::<ISimpleAudioVolume>() else {
                    continue;
                };
                out.push((pid, simple, active));
            }
        }
        Ok(out)
    }

    pub fn mixer() -> Result<Mixer, String> {
        let ep = endpoint(false)?;
        let mut m = Mixer::default();
        unsafe {
            m.volume = ep.GetMasterVolumeLevelScalar().map_err(|e| e.to_string())?;
            m.muted = ep.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        }
        m.mic_muted = endpoint(true)
            .ok()
            .and_then(|mic| unsafe { mic.GetMute().ok().map(|b| b.as_bool()) });
        let mut apps: Vec<AppVolume> = vec![];
        for (pid, s, active) in sessions()? {
            let (volume, muted) = unsafe {
                (
                    s.GetMasterVolume().unwrap_or(1.0),
                    s.GetMute().map(|b| b.as_bool()).unwrap_or(false),
                )
            };
            // One row per process; browsers open several sessions.
            if let Some(existing) = apps.iter_mut().find(|a| a.pid == pid) {
                existing.active |= active;
                continue;
            }
            apps.push(AppVolume {
                pid,
                name: process_name(pid),
                volume,
                muted,
                active,
            });
        }
        apps.sort_by(|a, b| b.active.cmp(&a.active).then(a.name.cmp(&b.name)));
        m.apps = apps;
        Ok(m)
    }

    pub fn set_master(v: f32) -> Result<(), String> {
        let ep = endpoint(false)?;
        unsafe {
            ep.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null())
                .map_err(|e| e.to_string())
        }
    }

    pub fn set_master_mute(on: bool) -> Result<(), String> {
        let ep = endpoint(false)?;
        unsafe { ep.SetMute(on, std::ptr::null()).map_err(|e| e.to_string()) }
    }

    pub fn set_mic_mute(on: bool) -> Result<(), String> {
        let ep = endpoint(true)?;
        unsafe { ep.SetMute(on, std::ptr::null()).map_err(|e| e.to_string()) }
    }

    pub fn set_app_volume(pid: u32, v: f32) -> Result<(), String> {
        for (p, s, _) in sessions()? {
            if p == pid {
                unsafe {
                    s.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null())
                        .map_err(|e| e.to_string())?
                };
            }
        }
        Ok(())
    }

    pub fn set_app_mute(pid: u32, on: bool) -> Result<(), String> {
        for (p, s, _) in sessions()? {
            if p == pid {
                unsafe { s.SetMute(on, std::ptr::null()).map_err(|e| e.to_string())? };
            }
        }
        Ok(())
    }
}

/// `get volume settings` prints e.g. "output volume:50, input volume:75,
/// alert volume:100, output muted:false" (output volume is "missing value"
/// on outputs macOS can't set, like some HDMI screens).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn parse_volume_settings(s: &str) -> (Option<f32>, Option<f32>, bool) {
    let field = |name: &str| {
        s.split(',').find_map(|p| {
            p.trim()
                .strip_prefix(name)
                .map(|v| v.trim_start_matches(':').trim().to_string())
        })
    };
    let pct = |v: Option<String>| {
        v.and_then(|v| v.parse::<f32>().ok())
            .map(|n| (n / 100.0).clamp(0.0, 1.0))
    };
    (
        pct(field("output volume")),
        pct(field("input volume")),
        field("output muted").as_deref() == Some("true"),
    )
}

/// macOS has no per-app volume, so the mixer lists no apps there; the
/// speaker and microphone go through AppleScript's `volume` commands.
#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use crate::system::macos::osascript;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Microphone level to go back to when unmuted (percent).
    static MIC_BEFORE: AtomicU32 = AtomicU32::new(75);

    pub fn mixer() -> Result<Mixer, String> {
        let (out, input, muted) = parse_volume_settings(&osascript("get volume settings")?);
        Ok(Mixer {
            volume: out.unwrap_or(0.0),
            muted,
            mic_muted: input.map(|v| v <= 0.0),
            apps: vec![],
        })
    }
    pub fn set_master(v: f32) -> Result<(), String> {
        let v = (v.clamp(0.0, 1.0) * 100.0).round() as u32;
        osascript(&format!(
            "set volume output volume {v} without output muted"
        ))
        .map(|_| ())
    }
    pub fn set_master_mute(on: bool) -> Result<(), String> {
        osascript(&format!("set volume output muted {on}")).map(|_| ())
    }
    pub fn set_mic_mute(on: bool) -> Result<(), String> {
        if on {
            if let (_, Some(now), _) = parse_volume_settings(&osascript("get volume settings")?) {
                if now > 0.0 {
                    MIC_BEFORE.store((now * 100.0).round() as u32, Ordering::SeqCst);
                }
            }
            osascript("set volume input volume 0").map(|_| ())
        } else {
            osascript(&format!(
                "set volume input volume {}",
                MIC_BEFORE.load(Ordering::SeqCst).max(1)
            ))
            .map(|_| ())
        }
    }
    pub fn set_app_volume(_pid: u32, _v: f32) -> Result<(), String> {
        Err("macOS has no per-app volume".into())
    }
    pub fn set_app_mute(_pid: u32, _on: bool) -> Result<(), String> {
        Err("macOS has no per-app volume".into())
    }
}

/// Linux: PulseAudio or PipeWire (through its pulse server) via `pactl`,
/// with `wpctl` (PipeWire's own tool) for the main volume when pactl is missing.
#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::system::linux::{has, run};

    fn pactl(args: &[&str]) -> Result<String, String> {
        run("pactl", args)
    }

    pub fn mixer() -> Result<Mixer, String> {
        if !has("pactl") {
            let out = run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])
                .map_err(|_| "No sound server found (pactl or wpctl).".to_string())?;
            let (volume, muted) = parse_wpctl(&out).ok_or("unreadable volume")?;
            let mic = run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
                .ok()
                .and_then(|o| parse_wpctl(&o))
                .map(|v| v.1);
            return Ok(Mixer {
                volume,
                muted,
                mic_muted: mic,
                apps: vec![],
            });
        }
        let volume = parse_percent(&pactl(&["get-sink-volume", "@DEFAULT_SINK@"])?)
            .ok_or("unreadable volume")?;
        let muted = parse_yes(&pactl(&["get-sink-mute", "@DEFAULT_SINK@"])?);
        let mic_muted = pactl(&["get-source-mute", "@DEFAULT_SOURCE@"])
            .ok()
            .map(|o| parse_yes(&o));
        let apps = pactl(&["-f", "json", "list", "sink-inputs"])
            .ok()
            .map(|j| parse_sink_inputs(&j))
            .unwrap_or_default();
        Ok(Mixer {
            volume,
            muted,
            mic_muted,
            apps: apps.into_iter().map(|(_, a)| a).collect(),
        })
    }
    pub fn set_master(v: f32) -> Result<(), String> {
        let pct = (v.clamp(0.0, 1.0) * 100.0).round() as u32;
        if has("pactl") {
            pactl(&["set-sink-mute", "@DEFAULT_SINK@", "0"])?;
            pactl(&["set-sink-volume", "@DEFAULT_SINK@", &format!("{pct}%")]).map(|_| ())
        } else {
            run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"])?;
            run(
                "wpctl",
                &["set-volume", "@DEFAULT_AUDIO_SINK@", &format!("{pct}%")],
            )
            .map(|_| ())
        }
    }
    pub fn set_master_mute(on: bool) -> Result<(), String> {
        let v = if on { "1" } else { "0" };
        if has("pactl") {
            pactl(&["set-sink-mute", "@DEFAULT_SINK@", v]).map(|_| ())
        } else {
            run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", v]).map(|_| ())
        }
    }
    pub fn set_mic_mute(on: bool) -> Result<(), String> {
        let v = if on { "1" } else { "0" };
        if has("pactl") {
            pactl(&["set-source-mute", "@DEFAULT_SOURCE@", v]).map(|_| ())
        } else {
            run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", v]).map(|_| ())
        }
    }
    fn inputs_of(pid: u32) -> Result<Vec<u32>, String> {
        let j = pactl(&["-f", "json", "list", "sink-inputs"])?;
        let ids: Vec<u32> = parse_sink_inputs(&j)
            .into_iter()
            .filter(|(_, a)| a.pid == pid)
            .map(|(i, _)| i)
            .collect();
        if ids.is_empty() {
            Err("That app isn't playing sound any more.".into())
        } else {
            Ok(ids)
        }
    }
    pub fn set_app_volume(pid: u32, v: f32) -> Result<(), String> {
        let pct = format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as u32);
        for i in inputs_of(pid)? {
            pactl(&["set-sink-input-volume", &i.to_string(), &pct])?;
        }
        Ok(())
    }
    pub fn set_app_mute(pid: u32, on: bool) -> Result<(), String> {
        for i in inputs_of(pid)? {
            pactl(&[
                "set-sink-input-mute",
                &i.to_string(),
                if on { "1" } else { "0" },
            ])?;
        }
        Ok(())
    }
}

/// "Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: ..." -> 0.40
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_percent(s: &str) -> Option<f32> {
    let pcts: Vec<f32> = s
        .split('/')
        .filter_map(|p| p.trim().strip_suffix('%')?.trim().parse::<f32>().ok())
        .collect();
    (!pcts.is_empty())
        .then(|| (pcts.iter().sum::<f32>() / pcts.len() as f32 / 100.0).clamp(0.0, 1.5))
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_yes(s: &str) -> bool {
    s.split(':')
        .nth(1)
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("yes"))
}

/// "Volume: 0.40 [MUTED]" -> (0.40, true)
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_wpctl(s: &str) -> Option<(f32, bool)> {
    let v = s.split_whitespace().nth(1)?.parse::<f32>().ok()?;
    Some((v, s.contains("[MUTED]")))
}

/// `pactl -f json list sink-inputs` -> (sink input index, app).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_sink_inputs(json: &str) -> Vec<(u32, AppVolume)> {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str::<serde_json::Value>(json)
    else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|it| {
            let idx = it.get("index")?.as_u64()? as u32;
            let props = it.get("properties")?;
            let pid = props
                .get("application.process.id")
                .and_then(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .or_else(|| v.as_u64().map(|n| n.to_string()))
                })?
                .parse()
                .ok()?;
            let name = props
                .get("application.name")
                .and_then(|v| v.as_str())
                .unwrap_or("App")
                .to_string();
            let vols: Vec<f32> = it
                .get("volume")
                .and_then(|v| v.as_object())
                .map(|o| {
                    o.values()
                        .filter_map(|c| {
                            c.get("value_percent")?
                                .as_str()?
                                .trim_end_matches('%')
                                .trim()
                                .parse::<f32>()
                                .ok()
                        })
                        .collect()
                })
                .unwrap_or_default();
            let volume = if vols.is_empty() {
                1.0
            } else {
                vols.iter().sum::<f32>() / vols.len() as f32 / 100.0
            };
            let muted = it.get("mute").and_then(|v| v.as_bool()).unwrap_or(false);
            let active = !it.get("corked").and_then(|v| v.as_bool()).unwrap_or(false);
            Some((
                idx,
                AppVolume {
                    pid,
                    name,
                    volume,
                    muted,
                    active,
                },
            ))
        })
        .collect()
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod imp {
    use super::*;
    pub fn mixer() -> Result<Mixer, String> {
        Err("Not on this system".into())
    }
    pub fn set_master(_v: f32) -> Result<(), String> {
        Err("Not on this system".into())
    }
    pub fn set_master_mute(_on: bool) -> Result<(), String> {
        Err("Not on this system".into())
    }
    pub fn set_mic_mute(_on: bool) -> Result<(), String> {
        Err("Not on this system".into())
    }
    pub fn set_app_volume(_pid: u32, _v: f32) -> Result<(), String> {
        Err("Not on this system".into())
    }
    pub fn set_app_mute(_pid: u32, _on: bool) -> Result<(), String> {
        Err("Not on this system".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_pactl_and_wpctl() {
        assert_eq!(parse_percent("Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: 26214 /  40% / -23.88 dB\n"), Some(0.4));
        assert!(parse_yes("Mute: yes\n"));
        assert!(!parse_yes("Mute: no\n"));
        assert_eq!(parse_wpctl("Volume: 0.40 [MUTED]\n"), Some((0.4, true)));
        let j = r#"[{"index":42,"corked":false,"mute":false,"volume":{"front-left":{"value":32768,"value_percent":"50%"},"front-right":{"value":32768,"value_percent":"50%"}},"properties":{"application.name":"Firefox","application.process.id":"1234"}}]"#;
        let a = parse_sink_inputs(j);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].0, 42);
        assert_eq!(a[0].1.pid, 1234);
        assert_eq!(a[0].1.name, "Firefox");
        assert!((a[0].1.volume - 0.5).abs() < 1e-6);
    }

    #[test]
    fn mac_volume_settings() {
        assert_eq!(
            parse_volume_settings(
                "output volume:50, input volume:75, alert volume:100, output muted:false"
            ),
            (Some(0.5), Some(0.75), false)
        );
        assert_eq!(
            parse_volume_settings(
                "output volume:missing value, input volume:0, alert volume:100, output muted:true"
            ),
            (None, Some(0.0), true)
        );
    }
}
