//! 퀵패널의 소리 화면: 출력·입력 장치 고르기, 마이크와 앱별 음량.
use crate::{apps, system};
use serde::Serialize;
use std::ffi::c_void;
use windows::core::{Interface, Result, GUID, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;

#[derive(Serialize)]
struct Device {
    id: String,
    name: String,
    current: bool,
}

#[derive(Serialize)]
struct AppVolume {
    id: String,
    name: String,
    icon: Option<String>,
    volume: u32,
    muted: bool,
}

#[derive(Serialize)]
pub struct Sound {
    outputs: Vec<Device>,
    inputs: Vec<Device>,
    mic: Option<u32>,
    mic_muted: bool,
    apps: Vec<AppVolume>,
}

const NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
const SYSTEM: &str = "system";

pub fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

/// 셸이 만들어 준 글자를 옮기고 메모리를 돌려준다.
pub fn take(text: PWSTR) -> String {
    unsafe {
        let s = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as *const c_void));
        s
    }
}

fn percent(v: f32) -> u32 {
    (v * 100.0).round() as u32
}

pub fn name_of(device: &IMMDevice) -> Result<String> {
    unsafe { Ok(device.OpenPropertyStore(STGM_READ)?.GetValue(&NAME)?.to_string()) }
}

fn devices(flow: EDataFlow) -> Result<Vec<Device>> {
    unsafe {
        let all = enumerator()?;
        let current = all.GetDefaultAudioEndpoint(flow, eMultimedia).and_then(|d| d.GetId()).map(take).unwrap_or_default();
        let list = all.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        (0..list.GetCount()?)
            .map(|i| {
                let d = list.Item(i)?;
                let id = take(d.GetId()?);
                let name = name_of(&d)?;
                Ok(Device { current: id == current, id, name })
            })
            .collect()
    }
}

pub fn exe_of(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut path, mut len) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok()?;
        Some(String::from_utf16_lossy(&path[..len as usize]))
    }
}

/// 지금 출력 장치에서 소리를 내는 앱들. 한 앱이 여러 개를 열기도 해서 실행 파일로 묶는다.
fn sessions() -> Result<Vec<(String, ISimpleAudioVolume)>> {
    unsafe {
        let device = enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let list = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
        let mut found = Vec::new();
        for i in 0..list.GetCount()? {
            let s: IAudioSessionControl2 = list.GetSession(i)?.cast()?;
            if s.GetState()? == AudioSessionStateExpired {
                continue;
            }
            let id = if s.IsSystemSoundsSession() == S_OK { Some(SYSTEM.to_string()) } else { s.GetProcessId().ok().and_then(exe_of) };
            if let Some(id) = id {
                found.push((id, s.cast()?));
            }
        }
        Ok(found)
    }
}

fn app_volumes() -> Result<Vec<AppVolume>> {
    let mut list: Vec<AppVolume> = Vec::new();
    for (id, v) in sessions()? {
        if list.iter().any(|a| a.id == id) {
            continue;
        }
        let (name, icon) = if id == SYSTEM { ("시스템 소리".into(), None) } else { apps::describe_exe(&id) };
        let (volume, muted) = unsafe { (percent(v.GetMasterVolume()?), v.GetMute()?.as_bool()) };
        list.push(AppVolume { id, name, icon, volume, muted });
    }
    list.sort_by_key(|a| (a.id == SYSTEM, a.name.to_lowercase()));
    Ok(list)
}

/// 한 앱의 음량. 음소거면 0, 지금 출력 장치에서 소리를 내지 않으면 None.
pub fn app_level(app: &str) -> Option<u32> {
    let (_, v) = sessions().ok()?.into_iter().find(|(id, _)| id == app)?;
    unsafe { Some(if v.GetMute().ok()?.as_bool() { 0 } else { percent(v.GetMasterVolume().ok()?) }) }
}

pub fn get() -> Sound {
    let mic = system::endpoint(eCapture).ok();
    unsafe {
        Sound {
            outputs: devices(eRender).unwrap_or_default(),
            inputs: devices(eCapture).unwrap_or_default(),
            mic: mic.as_ref().and_then(|v| v.GetMasterVolumeLevelScalar().ok()).map(percent),
            mic_muted: mic.as_ref().and_then(|v| v.GetMute().ok()).is_some_and(|m| m.as_bool()),
            apps: app_volumes().unwrap_or_default(),
        }
    }
}

/// `kind`는 "mic" 또는 "app:실행 파일"
pub fn set_level(kind: &str, value: u32) -> Result<()> {
    let level = value.min(100) as f32 / 100.0;
    unsafe {
        if let Some(app) = kind.strip_prefix("app:") {
            for (_, v) in sessions()?.iter().filter(|(id, _)| id == app) {
                v.SetMasterVolume(level, std::ptr::null())?;
                v.SetMute(value == 0, std::ptr::null())?;
            }
            return Ok(());
        }
        let v = system::endpoint(eCapture)?;
        v.SetMasterVolumeLevelScalar(level, std::ptr::null())?;
        v.SetMute(value == 0, std::ptr::null())
    }
}

pub fn toggle_app_mute(app: &str) -> Result<()> {
    let all: Vec<_> = sessions()?.into_iter().filter(|(id, _)| id == app).collect();
    unsafe {
        let Some((_, first)) = all.first() else { return Ok(()) };
        let next = !first.GetMute()?.as_bool();
        all.iter().try_for_each(|(_, v)| v.SetMute(next, std::ptr::null()))
    }
}

/// 기본 장치를 바꾸는 공개 API가 없어, Windows 소리 설정이 쓰는 IPolicyConfig를 부른다.
pub fn set_default(id: &str) -> Result<()> {
    const POLICY_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const POLICY: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    /// IUnknown 3개와 형식·공유 방식·속성 함수 10개 다음이 SetDefaultEndpoint
    const SET_DEFAULT: usize = 13;
    type SetDefault = unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT;
    let id = HSTRING::from(id);
    unsafe {
        let client: windows::core::IUnknown = CoCreateInstance(&POLICY_CLIENT, None, CLSCTX_ALL)?;
        let mut raw = std::ptr::null_mut();
        client.query(&POLICY, &mut raw).ok()?;
        // 받은 참조는 IUnknown에 맡겨 놓아준다.
        let policy = windows::core::IUnknown::from_raw(raw);
        let table = *(policy.as_raw() as *const *const *const c_void);
        let set: SetDefault = std::mem::transmute(*table.add(SET_DEFAULT));
        [eConsole, eMultimedia, eCommunications].into_iter().try_for_each(|role| set(policy.as_raw(), PCWSTR(id.as_ptr()), role).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 지금 쓰는 장치를 다시 고르므로 들리는 소리는 바뀌지 않는다.
    #[test]
    #[ignore = "이 컴퓨터의 소리 장치를 쓴다"]
    fn real_devices() {
        system::com();
        let s = get();
        println!("{}", serde_json::to_string_pretty(&serde_json::json!({ "out": s.outputs, "in": s.inputs, "mic": s.mic, "apps": s.apps.iter().map(|a| (&a.name, a.volume, a.muted, a.icon.is_some())).collect::<Vec<_>>() })).unwrap());
        let now = devices(eRender).unwrap().into_iter().find(|d| d.current).unwrap();
        set_default(&now.id).unwrap();
        assert!(devices(eRender).unwrap().iter().any(|d| d.current && d.id == now.id));
    }
}
