//! 퀵패널의 블루투스 화면: 기기 목록, 소리 기기 연결·해제, 페어링과 제거.
use crate::{sound, system};
use serde::Serialize;
use serde_json::json;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use windows::core::{Interface, GUID, HSTRING};
use windows::Devices::Bluetooth::*;
use windows::Devices::Enumeration::*;
use windows::Foundation::{IReference, TypedEventHandler};
use windows::Win32::Devices::Bluetooth::{BluetoothFindFirstRadio, BluetoothFindRadioClose, BLUETOOTH_FIND_RADIO_PARAMS};
use windows::Win32::Foundation::{CloseHandle, HANDLE, PROPERTYKEY};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::KernelStreaming::*;
use windows::Win32::System::Com::{CLSCTX_ALL, STGM_READ};
use windows::Win32::System::IO::DeviceIoControl;
use windows_collections::IIterable;

type Answer<T> = std::result::Result<T, String>;

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Device {
    id: String,
    name: String,
    /// audio, input, phone, other
    kind: &'static str,
    connected: bool,
}

fn message(e: windows::core::Error) -> String {
    let text = e.message();
    if text.is_empty() { format!("요청하지 못했습니다. ({:#010x})", e.code().0) } else { text }
}

fn find(query: &HSTRING) -> Vec<String> {
    let run = || DeviceInformation::FindAllAsyncAqsFilter(query)?.get();
    run().map(|all| all.into_iter().filter_map(|i| i.Id().ok()).map(|id| id.to_string()).collect()).unwrap_or_default()
}

fn classic(id: &str) -> windows::core::Result<BluetoothDevice> {
    BluetoothDevice::FromIdAsync(&HSTRING::from(id))?.get()
}

fn low_energy(id: &str) -> windows::core::Result<BluetoothLEDevice> {
    BluetoothLEDevice::FromIdAsync(&HSTRING::from(id))?.get()
}

fn kind_of(class: BluetoothMajorClass) -> &'static str {
    match class {
        BluetoothMajorClass::AudioVideo => "audio",
        BluetoothMajorClass::Peripheral => "input",
        BluetoothMajorClass::Phone => "phone",
        _ => "other",
    }
}

/// 페어링한 기기. 두 방식을 함께 쓰는 기기는 하나로 합친다.
pub fn paired() -> Vec<Device> {
    let mut found: Vec<(u64, Device)> = Vec::new();
    for id in BluetoothDevice::GetDeviceSelectorFromPairingState(true).map(|q| find(&q)).unwrap_or_default() {
        let read = || -> windows::core::Result<_> {
            let d = classic(&id)?;
            let kind = kind_of(d.ClassOfDevice()?.MajorClass()?);
            Ok((d.BluetoothAddress()?, Device { name: d.Name()?.to_string(), kind, connected: d.ConnectionStatus()? == BluetoothConnectionStatus::Connected, id: id.clone() }))
        };
        found.extend(read());
    }
    for id in BluetoothLEDevice::GetDeviceSelectorFromPairingState(true).map(|q| find(&q)).unwrap_or_default() {
        let read = || -> windows::core::Result<_> {
            let d = low_energy(&id)?;
            // 0x0F: 키보드·마우스·게임 패드, 0x25: 귀에 거는 소리 기기
            let kind = match d.Appearance().and_then(|a| a.RawValue()).unwrap_or(0) >> 6 {
                0x0F => "input",
                0x25 => "audio",
                0x01 => "phone",
                _ => "other",
            };
            Ok((d.BluetoothAddress()?, Device { name: d.Name()?.to_string(), kind, connected: d.ConnectionStatus()? == BluetoothConnectionStatus::Connected, id: id.clone() }))
        };
        if let Ok((address, d)) = read() {
            match found.iter_mut().find(|(a, _)| *a == address) {
                Some((_, known)) => known.connected |= d.connected,
                None => found.push((address, d)),
            }
        }
    }
    let mut list: Vec<Device> = found.into_iter().map(|(_, d)| d).collect();
    list.sort_by_key(|d| (!d.connected, d.name.to_lowercase()));
    list
}

/* ---------- 연결·해제 ---------- */

/// 같은 기기에서 나온 장치들은 이 번호가 같다.
fn container(id: &str) -> Option<GUID> {
    let key = HSTRING::from("System.Devices.Aep.ContainerId");
    let props = IIterable::<HSTRING>::from(vec![key.clone()]);
    let info = DeviceInformation::CreateFromIdAsyncAdditionalProperties(&HSTRING::from(id), &props).ok()?.get().ok()?;
    info.Properties().ok()?.Lookup(&key).ok()?.cast::<IReference<GUID>>().ok()?.Value().ok()
}

/// 이 기기의 소리 장치를 움직이는 드라이버 창구들. 연결이 끊긴 장치도 남아 있어 그대로 찾을 수 있다.
fn audio_controls(id: &str) -> windows::core::Result<Vec<IKsControl>> {
    const CONTAINER: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };
    let Some(target) = container(id).map(|g| format!("{g:?}")) else { return Ok(Vec::new()) };
    let all = sound::enumerator()?;
    let mut found = Vec::new();
    unsafe {
        let list = all.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATE_ACTIVE.0 | DEVICE_STATE_UNPLUGGED.0))?;
        for i in 0..list.GetCount()? {
            let endpoint = list.Item(i)?;
            let value = endpoint.OpenPropertyStore(STGM_READ)?.GetValue(&CONTAINER)?;
            let raw = &value.Anonymous.Anonymous;
            // 72: VT_CLSID
            if raw.vt.0 != 72 || raw.Anonymous.puuid.is_null() {
                continue;
            }
            let g = *(raw.Anonymous.puuid as *const GUID);
            if format!("{g:?}") != target {
                continue;
            }
            let control = || -> windows::core::Result<IKsControl> {
                let part: IPart = endpoint.Activate::<IDeviceTopology>(CLSCTX_ALL, None)?.GetConnector(0)?.GetConnectedTo()?.cast()?;
                let filter = sound::take(part.GetTopologyObject()?.GetDeviceId()?);
                all.GetDevice(&HSTRING::from(filter))?.Activate(CLSCTX_ALL, None)
            };
            found.extend(control());
        }
    }
    Ok(found)
}

/// 기기의 주소와 지금 연결됐는지.
fn state(id: &str) -> windows::core::Result<(u64, bool)> {
    let (address, status) = match classic(id) {
        Ok(d) => (d.BluetoothAddress()?, d.ConnectionStatus()?),
        Err(_) => {
            let d = low_energy(id)?;
            (d.BluetoothAddress()?, d.ConnectionStatus()?)
        }
    };
    Ok((address, status == BluetoothConnectionStatus::Connected))
}

/// 블루투스 어댑터에 이 기기와의 연결을 끊으라고 한다. 컨트롤러처럼 소리 장치가 없는 기기에 쓴다.
fn drop_link(address: u64) -> windows::core::Result<()> {
    const IOCTL_BTH_DISCONNECT_DEVICE: u32 = 0x41000C;
    let params = BLUETOOTH_FIND_RADIO_PARAMS { dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32 };
    unsafe {
        let mut radio = HANDLE::default();
        let search = BluetoothFindFirstRadio(&params, &mut radio)?;
        let _ = BluetoothFindRadioClose(search);
        let mut returned = 0;
        let input = Some(&address as *const u64 as *const _);
        let result = DeviceIoControl(radio, IOCTL_BTH_DISCONNECT_DEVICE, input, size_of::<u64>() as u32, None, 0, Some(&mut returned), None);
        let _ = CloseHandle(radio);
        result
    }
}

/// 연결 상태가 `on`이 될 때까지 기다린다.
fn settle(id: &str, on: bool) -> bool {
    let end = Instant::now() + Duration::from_secs(12);
    while Instant::now() < end {
        if state(id).is_ok_and(|(_, now)| now == on) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

pub fn connect(id: &str, on: bool) -> Answer<()> {
    /// 블루투스 소리 드라이버의 한 번짜리 명령: 0 다시 연결, 1 연결 끊기
    const BT_AUDIO: GUID = GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);
    let controls = audio_controls(id).map_err(message)?;
    if controls.is_empty() {
        if on {
            return Err("이 기기는 PC에서 연결할 수 없습니다. 기기의 전원을 켜 주세요.".into());
        }
        let (address, _) = state(id).map_err(message)?;
        drop_link(address).map_err(message)?;
        return if settle(id, false) { Ok(()) } else { Err("연결을 끊지 못했습니다.".into()) };
    }
    let mut property = KSIDENTIFIER::default();
    property.Anonymous.Anonymous = KSIDENTIFIER_0_0 { Set: BT_AUDIO, Id: !on as u32, Flags: KSPROPERTY_TYPE_GET };
    let mut sent = false;
    for c in &controls {
        let mut returned = 0;
        sent |= unsafe { c.KsProperty(&property, size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut returned) }.is_ok();
    }
    if !sent {
        return Err("기기가 요청을 받지 않았습니다.".into());
    }
    if settle(id, on) {
        return Ok(());
    }
    Err(if on { "연결하지 못했습니다. 기기가 켜져 있고 가까이 있는지 확인해 주세요." } else { "연결을 끊지 못했습니다." }.into())
}

/* ---------- 찾기·페어링 ---------- */

/// 화면을 떠나거나 새로 찾으면 번호가 바뀌어 앞선 찾기가 끝난다.
static SCAN: AtomicU32 = AtomicU32::new(0);

pub fn stop_scan() {
    SCAN.fetch_add(1, SeqCst);
}

pub fn scan(app: AppHandle) {
    let mine = SCAN.fetch_add(1, SeqCst) + 1;
    std::thread::spawn(move || {
        system::com();
        let found = Arc::new(Mutex::new(Vec::<Device>::new()));
        let queries = [BluetoothDevice::GetDeviceSelectorFromPairingState(false), BluetoothLEDevice::GetDeviceSelectorFromPairingState(false)];
        let watchers: Vec<DeviceWatcher> = queries
            .into_iter()
            .flatten()
            .filter_map(|query| {
                let none = IIterable::<HSTRING>::from(Vec::new());
                let w = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(&query, &none, DeviceInformationKind::AssociationEndpoint).ok()?;
                let (list, app) = (found.clone(), app.clone());
                w.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(move |_, info| {
                    let Some(info) = info.as_ref() else { return Ok(()) };
                    let (id, name) = (info.Id()?.to_string(), info.Name()?.to_string());
                    let mut list = list.lock().unwrap();
                    // 이름을 알리지 않는 기기는 무엇인지 알 수 없어 뺀다.
                    if SCAN.load(SeqCst) == mine && !name.is_empty() && !list.iter().any(|d| d.name == name) {
                        list.push(Device { id, name, kind: "other", connected: false });
                        let _ = app.emit("bt-found", json!({ "devices": *list, "done": false }));
                    }
                    Ok(())
                }))
                .ok()?;
                w.Start().ok()?;
                Some(w)
            })
            .collect();
        let end = Instant::now() + Duration::from_secs(30);
        while Instant::now() < end && SCAN.load(SeqCst) == mine {
            std::thread::sleep(Duration::from_millis(100));
        }
        for w in watchers {
            let _ = w.Stop();
        }
        if SCAN.load(SeqCst) == mine {
            let _ = app.emit("bt-found", json!({ "devices": *found.lock().unwrap(), "done": true }));
        }
    });
}

static REPLY: Mutex<Option<mpsc::Sender<bool>>> = Mutex::new(None);

/// 화면에서 번호가 같다고(또는 다르다고) 답했을 때 부른다.
pub fn answer(yes: bool) {
    if let Some(reply) = REPLY.lock().unwrap().take() {
        let _ = reply.send(yes);
    }
}

pub fn pair(app: AppHandle, id: &str) -> Answer<()> {
    stop_scan();
    let run = || -> windows::core::Result<DevicePairingResultStatus> {
        let info = DeviceInformation::CreateFromIdAsync(&HSTRING::from(id))?.get()?;
        let custom = info.Pairing()?.Custom()?;
        let window = app.clone();
        custom.PairingRequested(&TypedEventHandler::<DeviceInformationCustomPairing, DevicePairingRequestedEventArgs>::new(move |_, args| {
            let Some(args) = args.as_ref() else { return Ok(()) };
            let kind = args.PairingKind()?;
            if kind == DevicePairingKinds::ConfirmOnly {
                return args.Accept();
            }
            let pin = args.Pin()?.to_string();
            let confirm = kind == DevicePairingKinds::ConfirmPinMatch;
            let _ = window.emit("bt-pin", json!({ "pin": pin, "confirm": confirm }));
            if !confirm {
                return args.Accept();
            }
            let (send, wait) = mpsc::channel();
            *REPLY.lock().unwrap() = Some(send);
            let hold = args.GetDeferral()?;
            if wait.recv_timeout(Duration::from_secs(40)).unwrap_or(false) {
                args.Accept()?;
            }
            hold.Complete()
        }))?;
        let kinds = DevicePairingKinds::ConfirmOnly | DevicePairingKinds::DisplayPin | DevicePairingKinds::ConfirmPinMatch;
        custom.PairAsync(kinds)?.get()?.Status()
    };
    let status = run().map_err(message);
    let _ = app.emit("bt-pin", serde_json::Value::Null);
    match status? {
        DevicePairingResultStatus::Paired | DevicePairingResultStatus::AlreadyPaired => Ok(()),
        DevicePairingResultStatus::RejectedByHandler | DevicePairingResultStatus::PairingCanceled => Err("페어링을 취소했습니다.".into()),
        DevicePairingResultStatus::ConnectionRejected | DevicePairingResultStatus::NotReadyToPair => {
            Err("기기가 페어링을 받지 않았습니다. 페어링 모드인지 확인해 주세요.".into())
        }
        DevicePairingResultStatus::AuthenticationTimeout => Err("시간이 지나 페어링을 마치지 못했습니다.".into()),
        s => Err(format!("페어링하지 못했습니다. ({})", s.0)),
    }
}

pub fn unpair(id: &str) -> Answer<()> {
    let run = || DeviceInformation::CreateFromIdAsync(&HSTRING::from(id))?.get()?.Pairing()?.UnpairAsync()?.get()?.Status();
    match run().map_err(message)? {
        DeviceUnpairingResultStatus::Unpaired | DeviceUnpairingResultStatus::AlreadyUnpaired => Ok(()),
        s => Err(format!("기기를 제거하지 못했습니다. ({})", s.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 목록만 읽고 연결은 건드리지 않는다.
    #[test]
    #[ignore = "이 컴퓨터의 블루투스 기기를 읽는다"]
    fn real_devices() {
        system::com();
        for d in paired() {
            println!("{d:?} 소리 창구 {:?}", audio_controls(&d.id).map(|c| c.len()));
            // 이미 끊긴 기기에만 보내, 명령이 어댑터까지 가는지 본다.
            if !d.connected {
                println!("  끊긴 기기에 끊기 요청: {:?}", drop_link(state(&d.id).unwrap().0));
            }
        }
    }
}
