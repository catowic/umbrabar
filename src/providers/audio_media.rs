use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use windows::core::{GUID, Interface, PCWSTR};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, DEVICE_STATE_ACTIVE, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
};
use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToStringAlloc};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

#[derive(Debug, Clone)]
pub struct AudioDeviceItem {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Default)]
pub struct VolumeMetrics {
    pub available: bool,
    pub percent: u32,
    pub muted: bool,
    pub active_device_name: String,
    pub devices: Vec<AudioDeviceItem>,
}

pub struct AudioController;

impl AudioController {
    fn with_endpoint<F, R>(f: F) -> Option<R>
    where
        F: FnOnce(&IAudioEndpointVolume, &IMMDevice, &IMMDeviceEnumerator) -> windows::core::Result<R>,
    {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .ok()?;
            let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
            f(&endpoint, &device, &enumerator).ok()
        }
    }

    unsafe fn read_device_id(dev: &IMMDevice) -> String {
        let Ok(pw) = dev.GetId() else {
            return String::new();
        };
        let s = pw.to_string().unwrap_or_default();
        CoTaskMemFree(Some(pw.0 as *const _));
        s
    }

    unsafe fn read_device_friendly_name(dev: &IMMDevice) -> String {
        let Ok(store) = dev.OpenPropertyStore(STGM_READ) else {
            return "Ses Cihazı".to_string();
        };
        let Ok(mut prop) = store.GetValue(&PKEY_Device_FriendlyName) else {
            return "Ses Cihazı".to_string();
        };
        let name = if let Ok(pw) = PropVariantToStringAlloc(&prop) {
            let s = pw.to_string().unwrap_or_else(|_| "Ses Cihazı".to_string());
            CoTaskMemFree(Some(pw.0 as *const _));
            s
        } else {
            "Ses Cihazı".to_string()
        };
        let _ = PropVariantClear(&mut prop);
        name
    }

    unsafe fn list_output_devices(
        enumerator: &IMMDeviceEnumerator,
        default_id: &str,
    ) -> Vec<AudioDeviceItem> {
        let mut out = Vec::new();
        let Ok(coll) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return out;
        };
        let count = coll.GetCount().unwrap_or(0);
        for i in 0..count {
            if let Ok(dev) = coll.Item(i) {
                let id = Self::read_device_id(&dev);
                let name = Self::read_device_friendly_name(&dev);
                let is_default = !default_id.is_empty() && id == default_id;
                out.push(AudioDeviceItem {
                    id,
                    name,
                    is_default,
                });
            }
        }
        out
    }

    pub fn sample() -> VolumeMetrics {
        Self::with_endpoint(|ep, default_dev, enumerator| unsafe {
            let scalar = ep.GetMasterVolumeLevelScalar()?;
            let muted = ep.GetMute()?.as_bool();
            let default_id = Self::read_device_id(default_dev);
            let active_device_name = Self::read_device_friendly_name(default_dev);
            let devices = Self::list_output_devices(enumerator, &default_id);
            Ok(VolumeMetrics {
                available: true,
                percent: (scalar * 100.0).round().clamp(0.0, 100.0) as u32,
                muted,
                active_device_name,
                devices,
            })
        })
        .unwrap_or_default()
    }

    pub fn toggle_mute() -> Option<VolumeMetrics> {
        let ok = Self::with_endpoint(|ep, _, _| unsafe {
            let muted = ep.GetMute()?.as_bool();
            ep.SetMute(!muted, std::ptr::null())?;
            Ok(())
        });
        ok.map(|_| Self::sample())
    }

    pub fn adjust_volume(delta_pct: i32) -> Option<VolumeMetrics> {
        let ok = Self::with_endpoint(|ep, _, _| unsafe {
            let current = (ep.GetMasterVolumeLevelScalar()? * 100.0).round() as i32;
            let next = (current + delta_pct).clamp(0, 100);
            let scalar = next as f32 / 100.0;
            ep.SetMasterVolumeLevelScalar(scalar, std::ptr::null())?;
            Ok(())
        });
        ok.map(|_| Self::sample())
    }

    pub fn set_volume_percent(pct: u32) -> Option<VolumeMetrics> {
        let clamped = pct.min(100);
        let ok = Self::with_endpoint(|ep, _, _| unsafe {
            let scalar = clamped as f32 / 100.0;
            ep.SetMasterVolumeLevelScalar(scalar, std::ptr::null())?;
            if clamped > 0 && ep.GetMute()?.as_bool() {
                let _ = ep.SetMute(false, std::ptr::null());
            }
            Ok(())
        });
        ok.map(|_| Self::sample())
    }

    /// Windows IPolicyConfig COM arayüzü üzerinden varsayılan ses çıkış cihazını değiştirir.
    pub fn set_default_device(device_id: &str) -> Option<VolumeMetrics> {
        if device_id.is_empty() {
            return None;
        }
        unsafe {
            let clsid_policy_config = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
            let iid_ipolicy_config = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);

            let unk: windows::core::IUnknown =
                CoCreateInstance(&clsid_policy_config, None, CLSCTX_ALL).ok()?;
            let mut raw_ifc: *mut core::ffi::c_void = std::ptr::null_mut();
            if unk.query(&iid_ipolicy_config, &mut raw_ifc).is_err() || raw_ifc.is_null() {
                return None;
            }

            let vtbl = *(raw_ifc as *const *const usize);
            type ReleaseFn = unsafe extern "system" fn(*mut core::ffi::c_void) -> u32;
            type SetDefaultEndpointFn = unsafe extern "system" fn(
                *mut core::ffi::c_void,
                PCWSTR,
                u32,
            ) -> windows::core::HRESULT;

            let set_default: SetDefaultEndpointFn = core::mem::transmute(*vtbl.add(13));
            let release: ReleaseFn = core::mem::transmute(*vtbl.add(2));

            let id_w: Vec<u16> = device_id.encode_utf16().chain(std::iter::once(0)).collect();
            // 0 = eConsole, 1 = eMultimedia, 2 = eCommunications
            for role in [0u32, 1u32, 2u32] {
                let _ = set_default(raw_ifc, PCWSTR(id_w.as_ptr()), role);
            }
            release(raw_ifc);
        }
        Some(Self::sample())
    }
}

#[derive(Debug, Clone, Default)]
pub struct MediaMetrics {
    pub has_session: bool,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
}

#[derive(Debug, Clone, Copy)]
pub enum MediaCommand {
    PlayPause,
    Next,
    Previous,
}

pub struct MediaProvider {
    state: Arc<Mutex<MediaMetrics>>,
    cmd_tx: Sender<MediaCommand>,
}

impl MediaProvider {
    pub fn spawn() -> Self {
        let state = Arc::new(Mutex::new(MediaMetrics::default()));
        let state_clone = Arc::clone(&state);
        let (cmd_tx, cmd_rx) = mpsc::channel::<MediaCommand>();

        thread::Builder::new()
            .name("zebar-smtc-media".to_string())
            .spawn(move || Self::worker_loop(state_clone, cmd_rx))
            .ok();

        Self { state, cmd_tx }
    }

    pub fn snapshot(&self) -> MediaMetrics {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn send(&self, cmd: MediaCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    fn worker_loop(state: Arc<Mutex<MediaMetrics>>, cmd_rx: Receiver<MediaCommand>) {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }

        let mut manager_opt: Option<GlobalSystemMediaTransportControlsSessionManager> = None;

        loop {
            if manager_opt.is_none() {
                if let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
                    if let Ok(mgr) = op.get() {
                        manager_opt = Some(mgr);
                    }
                }
            }

            // Bekleyen komutları hemen uygula
            while let Ok(cmd) = cmd_rx.try_recv() {
                if let Some(ref mgr) = manager_opt {
                    if let Ok(session) = mgr.GetCurrentSession() {
                        match cmd {
                            MediaCommand::PlayPause => {
                                if let Ok(op) = session.TryTogglePlayPauseAsync() {
                                    let _ = op.get();
                                }
                            }
                            MediaCommand::Next => {
                                if let Ok(op) = session.TrySkipNextAsync() {
                                    let _ = op.get();
                                }
                            }
                            MediaCommand::Previous => {
                                if let Ok(op) = session.TrySkipPreviousAsync() {
                                    let _ = op.get();
                                }
                            }
                        }
                    }
                }
                // Durum güncellemesinin yansıması için çok kısa bekle
                thread::sleep(Duration::from_millis(60));
            }

            // Oturum bilgisini oku
            let next_metrics = if let Some(ref mgr) = manager_opt {
                Self::query_session(mgr)
            } else {
                MediaMetrics::default()
            };

            if let Ok(mut guard) = state.lock() {
                *guard = next_metrics;
            }

            // 750ms bekle veya yeni medya komutu gelirse anında uyan!
            match cmd_rx.recv_timeout(Duration::from_millis(750)) {
                Ok(first_cmd) => {
                    if let Some(ref mgr) = manager_opt {
                        if let Ok(session) = mgr.GetCurrentSession() {
                            match first_cmd {
                                MediaCommand::PlayPause => {
                                    if let Ok(op) = session.TryTogglePlayPauseAsync() {
                                        let _ = op.get();
                                    }
                                }
                                MediaCommand::Next => {
                                    if let Ok(op) = session.TrySkipNextAsync() {
                                        let _ = op.get();
                                    }
                                }
                                MediaCommand::Previous => {
                                    if let Ok(op) = session.TrySkipPreviousAsync() {
                                        let _ = op.get();
                                    }
                                }
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(60));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn query_session(mgr: &GlobalSystemMediaTransportControlsSessionManager) -> MediaMetrics {
        let Ok(session) = mgr.GetCurrentSession() else {
            return MediaMetrics::default();
        };

        let is_playing = session
            .GetPlaybackInfo()
            .and_then(|info| info.PlaybackStatus())
            .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
            .unwrap_or(false);

        let (title, artist) = session
            .TryGetMediaPropertiesAsync()
            .and_then(|op| op.get())
            .map(|props| {
                let t = props
                    .Title()
                    .map(|s| s.to_string_lossy())
                    .unwrap_or_default();
                let a = props
                    .Artist()
                    .map(|s| s.to_string_lossy())
                    .unwrap_or_default();
                (t.trim().to_string(), a.trim().to_string())
            })
            .unwrap_or_default();

        if title.is_empty() && artist.is_empty() {
            return MediaMetrics::default();
        }

        MediaMetrics {
            has_session: true,
            is_playing,
            title,
            artist,
        }
    }
}
