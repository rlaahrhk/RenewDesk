//! 이어버드 연결 감지와 갤럭시 버즈 잔량 읽기. 버즈에는 아무것도 보내지 않고 듣기만 한다.
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use windows::core::{Interface, GUID, HSTRING};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothMajorClass};
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationKind};
use windows_collections::IIterable;
use windows::Foundation::IReference;
use windows::Win32::Devices::Bluetooth::{AF_BTH, BTHPROTO_RFCOMM, SOCKADDR_BTH};
use windows::Win32::Networking::WinSock::*;

const MANAGER: GUID = GUID::from_u128(0x2e73a4ad_332d_41fc_90e2_16bef06523f2);
const REFRESH: Duration = Duration::from_secs(300);

#[derive(Debug, PartialEq, Clone)]
struct Frame {
    id: u8,
    payload: Vec<u8>,
}

/// CRC-16/XMODEM
fn crc(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |crc, b| {
        (0..8).fold(crc ^ ((*b as u16) << 8), |c, _| if c & 0x8000 != 0 { (c << 1) ^ 0x1021 } else { c << 1 })
    })
}

/// 버퍼 앞에서부터 온전한 메시지를 꺼낸다. 덜 온 부분은 남겨 두고, 검사합이 틀리면 한 바이트씩 건너뛴다.
fn take_frames(buf: &mut Vec<u8>) -> Vec<Frame> {
    let mut frames = Vec::new();
    loop {
        let Some(start) = buf.iter().position(|b| *b == 0xFD) else {
            buf.clear();
            return frames;
        };
        buf.drain(..start);
        if buf.len() < 3 {
            return frames;
        }
        // 길이는 번호(1) + 내용 + 검사합(2)
        let len = (u16::from_le_bytes([buf[1], buf[2]]) & 0x3FF) as usize;
        if len >= 3 && buf.len() < len + 4 {
            return frames;
        }
        let ok = len >= 3
            && buf[len + 3] == 0xDD
            && crc(&buf[3..len + 1]) == u16::from_le_bytes([buf[len + 1], buf[len + 2]]);
        if ok {
            frames.push(Frame { id: buf[3], payload: buf[4..len + 1].to_vec() });
            buf.drain(..len + 4);
        } else {
            buf.drain(..1);
        }
    }
}

/// `address`의 관리 채널에 붙어 `until`이 참을 줄 때까지 메시지를 듣는다.
fn listen(address: u64, limit: Duration, mut until: impl FnMut(&Frame) -> bool) -> Result<(), i32> {
    unsafe {
        let mut wsa = WSADATA::default();
        WSAStartup(0x0202, &mut wsa);
        let s = socket(AF_BTH as i32, SOCK_STREAM, BTHPROTO_RFCOMM as i32).map_err(|e| e.code().0)?;
        let to = SOCKADDR_BTH { addressFamily: AF_BTH, btAddr: address, serviceClassId: MANAGER, port: 0 };
        let wait = 1000u32.to_le_bytes();
        setsockopt(s, SOL_SOCKET, SO_RCVTIMEO, Some(&wait));
        let mut result = Ok(());
        if connect(s, &to as *const _ as *const SOCKADDR, size_of::<SOCKADDR_BTH>() as i32) != 0 {
            result = Err(WSAGetLastError().0);
        } else {
            let (mut buf, mut chunk, end) = (Vec::new(), [0u8; 1024], Instant::now() + limit);
            'read: while Instant::now() < end {
                let n = recv(s, &mut chunk, SEND_RECV_FLAGS(0));
                if n == 0 || (n < 0 && WSAGetLastError() != WSAETIMEDOUT) {
                    break;
                }
                buf.extend_from_slice(&chunk[..n.max(0) as usize]);
                for f in take_frames(&mut buf) {
                    if until(&f) {
                        break 'read;
                    }
                }
            }
        }
        closesocket(s);
        WSACleanup();
        result
    }
}

#[derive(Clone, Serialize, PartialEq, Debug, Default)]
pub struct Buds {
    name: String,
    left: Option<u8>,
    right: Option<u8>,
    case: Option<u8>,
    /// 좌우를 구분해 주지 않는 기기의 잔량(Windows가 알려주는 값)
    single: Option<u8>,
}

static CURRENT: Mutex<Option<Buds>> = Mutex::new(None);

pub fn current() -> Option<Buds> {
    CURRENT.lock().unwrap().clone()
}

/// 상태 메시지(0x61): [2] 왼쪽, [3] 오른쪽, [7] 케이스. 0과 100 초과는 알 수 없음으로 본다.
fn levels(f: &Frame) -> Option<[Option<u8>; 3]> {
    let at = |i: usize| f.payload.get(i).copied().filter(|v| (1..=100).contains(v));
    (f.id == 0x61 && f.payload.len() > 7).then(|| [at(2), at(3), at(7)])
}

/// 연결 직후에는 채널이 아직 안 열렸을 수 있어 몇 번 다시 시도한다.
fn read_levels(address: u64) -> Option<[Option<u8>; 3]> {
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(1200));
        }
        let mut found = None;
        let result = listen(address, Duration::from_secs(4), |f| {
            found = levels(f);
            found.is_some()
        });
        if found.is_some() {
            return found;
        }
        // 이 채널이 없는 다른 회사 기기는 다시 시도하지 않는다.
        if result == Err(WSASERVICE_NOT_FOUND.0) {
            break;
        }
    }
    None
}

fn windows_battery(address: u64) -> Option<u8> {
    let key = HSTRING::from("{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2");
    let props = IIterable::<HSTRING>::from(vec![key.clone()]);
    let aqs = HSTRING::from(r#"System.Devices.DeviceInstanceId:~<"BTHENUM\""#);
    let nodes = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &aqs,
        &props,
        DeviceInformationKind::Device,
    )
    .ok()?
    .get()
    .ok()?;
    let mac = format!("{address:012X}");
    nodes
        .into_iter()
        .filter(|n| n.Id().is_ok_and(|id| id.to_string().to_uppercase().contains(&mac)))
        .find_map(|n| n.Properties().ok()?.Lookup(&key).ok()?.cast::<IReference<u8>>().ok()?.Value().ok())
}

/// 연결된 블루투스 소리 기기의 (이름, 주소)
fn connected_audio() -> Option<(String, u64)> {
    let query = BluetoothDevice::GetDeviceSelectorFromConnectionStatus(BluetoothConnectionStatus::Connected).ok()?;
    let found = DeviceInformation::FindAllAsyncAqsFilter(&query).ok()?.get().ok()?;
    found.into_iter().find_map(|info| {
        let device = BluetoothDevice::FromIdAsync(&info.Id().ok()?).ok()?.get().ok()?;
        let audio = device.ClassOfDevice().ok()?.MajorClass().ok()? == BluetoothMajorClass::AudioVideo;
        audio.then_some((device.Name().ok()?.to_string(), device.BluetoothAddress().ok()?))
    })
}

fn read(name: &str, address: u64) -> Buds {
    let [left, right, case] = read_levels(address).unwrap_or_default();
    let single = if left.is_none() && right.is_none() { windows_battery(address) } else { None };
    Buds { name: name.into(), left, right, case, single }
}

/// `fresh`면 화면이 연결 카드를 펼친다.
fn publish(app: &AppHandle, buds: Option<Buds>, fresh: bool) {
    let _ = app.emit("buds", serde_json::json!({ "device": buds, "fresh": fresh }));
    *CURRENT.lock().unwrap() = buds;
}

pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        crate::system::com();
        let mut known: Option<u64> = None;
        let mut last_read = Instant::now();
        // 앱을 켤 때 이미 연결돼 있던 기기는 카드 없이 잔량만 읽는다.
        let mut starting = true;
        loop {
            match connected_audio() {
                Some((name, address)) if known != Some(address) => {
                    known = Some(address);
                    if !starting {
                        publish(&app, Some(Buds { name: name.clone(), ..Default::default() }), true);
                    }
                    publish(&app, Some(read(&name, address)), !starting);
                    last_read = Instant::now();
                }
                Some((name, address)) if last_read.elapsed() > REFRESH => {
                    let next = read(&name, address);
                    // 다른 앱이 채널을 쓰는 중이면 마지막 값을 유지한다.
                    if next.left.is_some() || next.right.is_some() || next.single.is_some() {
                        publish(&app, Some(next), false);
                    }
                    last_read = Instant::now();
                }
                None if known.take().is_some() => publish(&app, None, false),
                _ => {}
            }
            starting = false;
            std::thread::sleep(Duration::from_millis(1500));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 실제 버즈가 연결돼 있어야 한다: cargo test probe -- --ignored --nocapture
    #[test]
    #[ignore]
    fn probe() {
        crate::system::com();
        let (name, address) = connected_audio().expect("연결된 이어버드가 없습니다.");
        let start = Instant::now();
        println!("{:?} {:?}", read(&name, address), start.elapsed());
        println!("windows {:?}", windows_battery(address));
    }

    fn message(id: u8, payload: &[u8]) -> Vec<u8> {
        let body = [&[id], payload].concat();
        let mut m = vec![0xFD];
        m.extend(((body.len() + 2) as u16).to_le_bytes());
        m.extend(&body);
        m.extend(crc(&body).to_le_bytes());
        m.push(0xDD);
        m
    }
    #[test]
    fn frames_survive_split_and_noise() {
        assert_eq!(crc(b"123456789"), 0x31C3);
        let whole = [&[0u8, 9][..], &message(0x61, &[4, 8, 44, 80, 1, 0, 35, 0]), &message(0x8e, &[0])].concat();
        let mut buf = whole[..8].to_vec();
        assert!(take_frames(&mut buf).is_empty());
        buf.extend(&whole[8..]);
        let frames = take_frames(&mut buf);
        assert_eq!(frames.iter().map(|f| f.id).collect::<Vec<_>>(), [0x61, 0x8e]);
        assert_eq!(levels(&frames[0]), Some([Some(44), Some(80), None]), "케이스 0은 알 수 없음");
        assert_eq!(levels(&frames[1]), None);
        assert!(buf.is_empty());
    }
    #[test]
    fn broken_checksum_is_skipped() {
        let mut bad = message(0x61, &[0; 8]);
        let n = bad.len();
        bad[n - 2] ^= 1;
        bad.extend(message(0x8e, &[1]));
        assert_eq!(take_frames(&mut bad), [Frame { id: 0x8e, payload: vec![1] }]);
    }
}
