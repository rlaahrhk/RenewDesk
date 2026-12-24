//! 퀵패널에 쓰는 소리·밝기·무선·배터리·화면 설정.
use crate::avatar;
use serde::Serialize;
use std::sync::Mutex;
use windows::core::{s, w, Result, GUID, HSTRING};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Networking::Connectivity::NetworkInformation;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::*;
use windows::Win32::UI::ColorSystem::{GetDeviceGammaRamp, SetDeviceGammaRamp};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_registry::CURRENT_USER;

const THEME_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

pub fn com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

#[derive(Serialize)]
pub struct Battery {
    percent: u8,
    charging: bool,
    minutes: Option<u32>,
}

#[derive(Serialize)]
pub struct Status {
    battery: Option<Battery>,
    network: Option<String>,
    wifi: bool,
    volume: Option<u32>,
    muted: bool,
    mic_muted: Option<bool>,
}

#[derive(Serialize)]
pub struct Panel {
    user: String,
    avatar: Option<String>,
    avatar_custom: bool,
    dark: bool,
    night: bool,
    brightness: Option<u32>,
    wifi_on: Option<bool>,
    bluetooth_on: Option<bool>,
    bluetooth_device: Option<String>,
}

pub fn endpoint(flow: EDataFlow) -> Result<IAudioEndpointVolume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices.GetDefaultAudioEndpoint(flow, eConsole)?.Activate(CLSCTX_ALL, None)
    }
}

fn battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    // 128: 배터리 없음, 255: 알 수 없음
    if s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
        return None;
    }
    Some(Battery {
        percent: s.BatteryLifePercent,
        charging: s.ACLineStatus == 1,
        minutes: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60),
    })
}

pub fn status() -> Status {
    com();
    let profile = NetworkInformation::GetInternetConnectionProfile().ok();
    let out = endpoint(eRender).ok();
    unsafe {
        Status {
            battery: battery(),
            network: profile.as_ref().and_then(|p| p.ProfileName().ok()).map(|n| n.to_string()),
            wifi: profile.as_ref().and_then(|p| p.IsWlanConnectionProfile().ok()).unwrap_or(false),
            volume: out.as_ref().and_then(|v| v.GetMasterVolumeLevelScalar().ok()).map(|v| (v * 100.0).round() as u32),
            muted: out.as_ref().and_then(|v| v.GetMute().ok()).is_some_and(|m| m.as_bool()),
            mic_muted: endpoint(eCapture).ok().and_then(|v| v.GetMute().ok()).map(|m| m.as_bool()),
        }
    }
}

fn radio(kind: RadioKind) -> Option<Radio> {
    let all = Radio::GetRadiosAsync().ok()?.get().ok()?;
    all.into_iter().find(|r| r.Kind().is_ok_and(|k| k == kind))
}

fn radio_on(kind: RadioKind) -> Option<bool> {
    radio(kind)?.State().ok().map(|s| s == RadioState::On)
}

fn bluetooth_device() -> Option<String> {
    let query = BluetoothDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected).ok()?;
    let found = DeviceInformation::FindAllAsyncAqsFilter(&query).ok()?.get().ok()?;
    found.into_iter().next()?.Name().ok().map(|n| n.to_string())
}

pub fn panel() -> Panel {
    com();
    let bluetooth_on = radio_on(RadioKind::Bluetooth);
    Panel {
        user: std::env::var("USERNAME").unwrap_or_default(),
        avatar: avatar::current(),
        avatar_custom: avatar::is_custom(),
        dark: is_dark(),
        night: NIGHT.lock().unwrap().is_some(),
        brightness: brightness(None),
        wifi_on: radio_on(RadioKind::WiFi),
        bluetooth_on,
        bluetooth_device: bluetooth_on.filter(|on| *on).and_then(|_| bluetooth_device()),
    }
}

pub fn toggle_radio(kind: &str) -> std::result::Result<(), String> {
    com();
    let kind = if kind == "wifi" { RadioKind::WiFi } else { RadioKind::Bluetooth };
    let r = radio(kind).ok_or("무선 장치를 찾지 못했습니다.")?;
    let next = if r.State().is_ok_and(|s| s == RadioState::On) { RadioState::Off } else { RadioState::On };
    r.SetStateAsync(next).and_then(|op| op.get()).map(|_| ()).map_err(|e| e.message())
}

pub fn set_volume(percent: u32) -> std::result::Result<(), String> {
    com();
    let run = || unsafe {
        let v = endpoint(eRender)?;
        v.SetMasterVolumeLevelScalar(percent.min(100) as f32 / 100.0, std::ptr::null())?;
        v.SetMute(percent == 0, std::ptr::null())
    };
    run().map_err(|e| e.message())
}

pub fn toggle_mute(mic: bool) -> std::result::Result<(), String> {
    com();
    let run = || unsafe {
        let v = endpoint(if mic { eCapture } else { eRender })?;
        v.SetMute(!v.GetMute()?.as_bool(), std::ptr::null())
    };
    run().map_err(|e| e.message())
}

/// 주 모니터 밝기(DDC/CI). `set`이 있으면 바꾸고, 지원하지 않으면 None.
pub fn brightness(set: Option<u32>) -> Option<u32> {
    // DDC 통신은 겹치면 실패하므로 한 번에 하나만 보낸다.
    static LOCK: Mutex<()> = Mutex::new(());
    let _guard = LOCK.lock().unwrap();
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut count = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count).ok()?;
        let mut list = vec![PHYSICAL_MONITOR::default(); count as usize];
        GetPhysicalMonitorsFromHMONITOR(monitor, &mut list).ok()?;
        let mut result = None;
        for m in &list {
            let (mut min, mut now, mut max) = (0, 0, 0);
            let ok = (0..2).any(|_| GetMonitorBrightness(m.hPhysicalMonitor, &mut min, &mut now, &mut max) != 0);
            if !ok || max <= min {
                continue;
            }
            if let Some(p) = set {
                now = min + (max - min) * p.min(100) / 100;
                SetMonitorBrightness(m.hPhysicalMonitor, now);
            }
            result = Some((now - min) * 100 / (max - min));
            break;
        }
        let _ = DestroyPhysicalMonitors(&list);
        result
    }
}

pub type Ramp = [[u16; 256]; 3];
static NIGHT: Mutex<Option<Box<Ramp>>> = Mutex::new(None);

pub fn gamma() -> Option<Box<Ramp>> {
    let mut ramp: Box<Ramp> = Box::new([[0; 256]; 3]);
    unsafe {
        let dc = GetDC(None);
        let ok = GetDeviceGammaRamp(dc, ramp.as_mut_ptr() as *mut _).as_bool();
        ReleaseDC(None, dc);
        ok.then_some(ramp)
    }
}

pub fn set_gamma(ramp: &Ramp) -> bool {
    unsafe {
        let dc = GetDC(None);
        let ok = SetDeviceGammaRamp(dc, ramp.as_ptr() as *const _).as_bool();
        ReleaseDC(None, dc);
        ok
    }
}

pub fn warm(original: &Ramp) -> Ramp {
    let mut r = *original;
    for (channel, factor) in r.iter_mut().zip([1.0, 0.86, 0.68]) {
        channel.iter_mut().for_each(|v| *v = (*v as f32 * factor) as u16);
    }
    r
}

/// 화면 색을 따뜻하게 바꾼다. 원래 색 보정값은 끌 때 그대로 되돌린다.
pub fn toggle_night() -> std::result::Result<bool, String> {
    let mut night = NIGHT.lock().unwrap();
    if let Some(original) = night.take() {
        set_gamma(&original);
        return Ok(false);
    }
    let original = gamma().ok_or("이 화면은 색 조절을 지원하지 않습니다.")?;
    if !set_gamma(&warm(&original)) {
        return Err("이 화면은 색 조절을 지원하지 않습니다.".into());
    }
    *night = Some(original);
    Ok(true)
}

pub fn night_off() {
    if let Some(original) = NIGHT.lock().unwrap().take() {
        set_gamma(&original);
    }
}

fn is_dark() -> bool {
    CURRENT_USER.open(THEME_KEY).and_then(|k| k.get_u32("AppsUseLightTheme")).is_ok_and(|v| v == 0)
}

/// Windows 강조색. `color`는 설정한 색, `light`는 검은 바탕 위 표시용 밝은 단계.
#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Accent {
    color: [u8; 3],
    light: [u8; 3],
}

/// 팔레트는 RGBA 8칸이며 밝은 단계 3개 다음에 설정한 색이 온다.
fn parse_palette(p: &[u8]) -> Option<Accent> {
    let at = |i: usize| p.get(i * 4..i * 4 + 3)?.try_into().ok();
    Some(Accent { color: at(3)?, light: at(1)? })
}

pub fn accent() -> Option<Accent> {
    let key = CURRENT_USER.open(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent").ok()?;
    parse_palette(&key.get_value("AccentPalette").ok()?)
}

pub fn toggle_dark() -> std::result::Result<(), String> {
    let light = is_dark() as u32;
    let key = CURRENT_USER.create(THEME_KEY).map_err(|e| e.to_string())?;
    key.set_u32("AppsUseLightTheme", light).map_err(|e| e.to_string())?;
    key.set_u32("SystemUsesLightTheme", light).map_err(|e| e.to_string())?;
    let name = HSTRING::from("ImmersiveColorSet");
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(name.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            200,
            None,
        );
    }
    Ok(())
}

/// Windows 설정의 전원 모드. 공개 헤더에 없는 함수라 실행 중에 찾아 부른다.
const POWER_MODES: [(&str, u128); 3] = [
    ("saver", 0x961cc777_2547_4f9d_8174_7d86181b8a7a),
    ("balanced", 0),
    ("best", 0xded574b5_45a0_4f42_8737_46345c09c238),
];

/// 균형 구성표를 쓰지 않거나 모르는 값이면 None.
pub fn power_mode() -> Option<&'static str> {
    type Get = unsafe extern "system" fn(*mut GUID) -> u32;
    let mut mode = GUID::zeroed();
    unsafe {
        let get: Get = std::mem::transmute(GetProcAddress(LoadLibraryW(w!("powrprof.dll")).ok()?, s!("PowerGetActualOverlayScheme"))?);
        if get(&mut mode) != 0 {
            return None;
        }
    }
    POWER_MODES.iter().find(|(_, id)| GUID::from_u128(*id) == mode).map(|(name, _)| *name)
}

pub fn set_power_mode(name: &str) -> std::result::Result<(), String> {
    type Set = unsafe extern "system" fn(GUID) -> u32;
    const FAILED: &str = "전원 모드를 바꾸지 못했습니다.";
    let (_, id) = POWER_MODES.iter().find(|(n, _)| *n == name).ok_or(FAILED)?;
    let done = unsafe {
        let library = LoadLibraryW(w!("powrprof.dll")).map_err(|e| e.message())?;
        let set: Set = std::mem::transmute(GetProcAddress(library, s!("PowerSetActiveOverlayScheme")).ok_or(FAILED)?);
        set(GUID::from_u128(*id))
    };
    if done == 0 { Ok(()) } else { Err(FAILED.into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palette_reads_fourth_and_second_colors() {
        let p: Vec<u8> = (0..32).collect();
        assert_eq!(parse_palette(&p), Some(Accent { color: [12, 13, 14], light: [4, 5, 6] }));
        assert_eq!(parse_palette(&p[..8]), None);
    }
    #[test]
    #[ignore = "이 컴퓨터의 전원 모드를 잠깐 바꿨다가 되돌린다"]
    fn real_power_mode() {
        let before = power_mode().unwrap();
        for (name, _) in POWER_MODES {
            set_power_mode(name).unwrap();
            println!("{name} -> {:?}", power_mode());
        }
        set_power_mode(before).unwrap();
        assert_eq!(power_mode(), Some(before));
    }
    #[test]
    fn warm_keeps_red_and_lowers_blue_most() {
        let r = warm(&[[1000; 256]; 3]);
        assert_eq!(r[0][255], 1000);
        assert!(r[1][255] < r[0][255] && r[2][255] < r[1][255]);
    }
}
