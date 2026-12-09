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
        eCapture, eCommunications, eMultimedia, eRender, AudioSessionStateActive, IAudioSessionControl2,
        IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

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
            let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
            if capture {
                en.GetDefaultAudioEndpoint(eCapture, eCommunications)
            } else {
                en.GetDefaultAudioEndpoint(eRender, eMultimedia)
            }
            .map_err(|_| if capture { "No microphone found." } else { "No speakers found." }.to_string())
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
        screentime::process_exe(pid).map(|e| screentime::pretty(&e)).unwrap_or_else(|| format!("App {pid}"))
    }

    fn sessions() -> Result<Vec<(u32, ISimpleAudioVolume, bool)>, String> {
        let d = device(false)?;
        let mut out = vec![];
        unsafe {
            let mgr: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None).map_err(|e| e.to_string())?;
            let list = mgr.GetSessionEnumerator().map_err(|e| e.to_string())?;
            for i in 0..list.GetCount().map_err(|e| e.to_string())? {
                let Ok(ctl) = list.GetSession(i) else { continue };
                let Ok(ctl2) = ctl.cast::<IAudioSessionControl2>() else { continue };
                let pid = ctl2.GetProcessId().unwrap_or(0);
                let active = ctl.GetState().map(|s| s == AudioSessionStateActive).unwrap_or(false);
                let Ok(simple) = ctl.cast::<ISimpleAudioVolume>() else { continue };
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
        m.mic_muted = endpoint(true).ok().and_then(|mic| unsafe { mic.GetMute().ok().map(|b| b.as_bool()) });
        let mut apps: Vec<AppVolume> = vec![];
        for (pid, s, active) in sessions()? {
            let (volume, muted) = unsafe { (s.GetMasterVolume().unwrap_or(1.0), s.GetMute().map(|b| b.as_bool()).unwrap_or(false)) };
            // One row per process; browsers open several sessions.
            if let Some(existing) = apps.iter_mut().find(|a| a.pid == pid) {
                existing.active |= active;
                continue;
            }
            apps.push(AppVolume { pid, name: process_name(pid), volume, muted, active });
        }
        apps.sort_by(|a, b| b.active.cmp(&a.active).then(a.name.cmp(&b.name)));
        m.apps = apps;
        Ok(m)
    }

    pub fn set_master(v: f32) -> Result<(), String> {
        let ep = endpoint(false)?;
        unsafe { ep.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null()).map_err(|e| e.to_string()) }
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
                unsafe { s.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null()).map_err(|e| e.to_string())? };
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

#[cfg(not(windows))]
mod imp {
    use super::*;
    pub fn mixer() -> Result<Mixer, String> {
        Err("Only on Windows".into())
    }
    pub fn set_master(_v: f32) -> Result<(), String> {
        Err("Only on Windows".into())
    }
    pub fn set_master_mute(_on: bool) -> Result<(), String> {
        Err("Only on Windows".into())
    }
    pub fn set_mic_mute(_on: bool) -> Result<(), String> {
        Err("Only on Windows".into())
    }
    pub fn set_app_volume(_pid: u32, _v: f32) -> Result<(), String> {
        Err("Only on Windows".into())
    }
    pub fn set_app_mute(_pid: u32, _on: bool) -> Result<(), String> {
        Err("Only on Windows".into())
    }
}
