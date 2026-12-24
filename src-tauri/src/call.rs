//! 통화 감지: Discord 통화방에 들어가 있는 동안을 알아내고, 내 소리와 상대 소리의 크기를 잰다. 소리 내용은 읽지 않는다.
use crate::{apps, sound, system};
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use windows::core::{Interface, Result, HSTRING};
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::CLSCTX_ALL;

/// Discord는 통화방에 들어가 있는 동안 마이크를 열어 둔다. 녹화 앱처럼 마이크를 쓰는 다른 앱은 세지 않는다.
const CALL_APPS: [&str; 3] = ["discord.exe", "discordptb.exe", "discordcanary.exe"];
/// 잠깐 열렸다 닫히는 경우는 통화로 보지 않는다.
const SETTLE: Duration = Duration::from_secs(2);

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Call {
    app: String,
    icon: Option<String>,
    /// 시작한 때(유닉스 밀리초). RenewDesk보다 먼저 시작한 통화는 알 수 없어 None.
    since: Option<u64>,
    muted: bool,
    #[serde(skip)]
    exe: String,
    /// 통화에 쓰는 마이크
    #[serde(skip)]
    device: String,
}

struct Live {
    exe: String,
    device: String,
    mic: IAudioEndpointVolume,
    mine: Vec<IAudioMeterInformation>,
    theirs: Vec<IAudioMeterInformation>,
}

static CURRENT: Mutex<Option<Call>> = Mutex::new(None);

pub fn current() -> Option<Call> {
    CURRENT.lock().unwrap().clone()
}

fn is_call_app(exe: &str) -> bool {
    let name = exe.rsplit('\\').next().unwrap_or_default().to_lowercase();
    CALL_APPS.contains(&name.as_str())
}

/// 소리가 흐르고 있는 세션: 장치, 실행 파일, 크기 재는 도구.
fn active(flow: EDataFlow) -> Result<Vec<(IMMDevice, String, IAudioMeterInformation)>> {
    let mut found = Vec::new();
    unsafe {
        let devices = sound::enumerator()?.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        for d in 0..devices.GetCount()? {
            let device = devices.Item(d)?;
            // 장치 하나가 막 빠졌더라도 나머지는 계속 본다.
            let Ok(list) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|m| m.GetSessionEnumerator()) else { continue };
            for i in 0..list.GetCount()? {
                let Ok(s) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                if s.GetState() != Ok(AudioSessionStateActive) {
                    continue;
                }
                if let (Some(exe), Ok(meter)) = (s.GetProcessId().ok().and_then(sound::exe_of), s.cast()) {
                    found.push((device.clone(), exe, meter));
                }
            }
        }
    }
    Ok(found)
}

/// 통화가 여럿이면 보여 주던 앱을 계속 보여 준다.
fn scan(before: Option<&str>) -> Result<Option<Live>> {
    let calls: Vec<_> = active(eCapture)?.into_iter().filter(|(_, exe, _)| is_call_app(exe)).collect();
    let Some((device, exe, _)) = calls.iter().find(|(_, exe, _)| Some(exe.as_str()) == before).or(calls.first()) else { return Ok(None) };
    let (exe, mic) = (exe.clone(), unsafe { device.Activate(CLSCTX_ALL, None)? });
    let device = sound::take(unsafe { device.GetId()? });
    let same = |list: Vec<(IMMDevice, String, IAudioMeterInformation)>| list.into_iter().filter(|(_, e, _)| *e == exe).map(|(_, _, m)| m).collect();
    let (mine, theirs) = (same(calls), same(active(eRender)?));
    Ok(Some(Live { exe, device, mic, mine, theirs }))
}

fn peak(meters: &[IAudioMeterInformation]) -> f32 {
    let top = meters.iter().filter_map(|m| unsafe { m.GetPeakValue() }.ok()).fold(0.0, f32::max);
    (top * 100.0).round() / 100.0
}

fn publish(app: &AppHandle, next: Option<Call>) {
    let mut slot = CURRENT.lock().unwrap();
    if *slot != next {
        let _ = app.emit("call", &next);
        *slot = next;
    }
}

pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        system::com();
        let (mut live, mut missed, mut first): (Option<Live>, u32, bool) = (None, 0, true);
        // 처음 본 때와 화면에 적을 시작 시각
        let mut seen: Option<(Instant, Option<u64>)> = None;
        let mut checked = Instant::now() - Duration::from_secs(60);
        let mut last = [0.0f32; 2];
        loop {
            if checked.elapsed() >= Duration::from_millis(1000) {
                checked = Instant::now();
                match scan(live.as_ref().map(|l| l.exe.as_str())) {
                    Ok(Some(next)) => {
                        if live.as_ref().is_none_or(|l| l.exe != next.exe) {
                            let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
                            seen = Some(if first { (Instant::now() - SETTLE, None) } else { (Instant::now(), Some(now)) });
                        }
                        (live, missed) = (Some(next), 0);
                    }
                    // 장치를 바꾸는 동안 잠깐 끊기는 것은 통화가 끝난 것으로 보지 않는다.
                    _ => {
                        missed += 1;
                        if missed >= 3 {
                            (live, seen) = (None, None);
                        }
                    }
                }
                first = false;
            }
            let shown = live.as_ref().zip(seen).filter(|(_, (at, _))| at.elapsed() >= SETTLE);
            if let Some((l, (_, since))) = shown {
                let (name, icon) = apps::describe_exe(&l.exe);
                let muted = unsafe { l.mic.GetMute() }.is_ok_and(|m| m.as_bool());
                publish(&app, Some(Call { app: name, icon, since, muted, exe: l.exe.clone(), device: l.device.clone() }));
                let level = [peak(&l.theirs), if muted { 0.0 } else { peak(&l.mine) }];
                if level != last || level != [0.0; 2] {
                    let _ = app.emit("call-level", level);
                    last = level;
                }
            } else {
                publish(&app, None);
            }
            std::thread::sleep(Duration::from_millis(if live.is_some() { 100 } else { 2000 }));
        }
    });
}

/// 통화에 쓰는 마이크를 끄거나 켠다. 같은 마이크를 쓰는 다른 앱에도 적용된다.
pub fn toggle_mic() -> std::result::Result<(), String> {
    let Some(call) = current() else { return Ok(()) };
    let run = || unsafe {
        let v: IAudioEndpointVolume = sound::enumerator()?.GetDevice(&HSTRING::from(&call.device))?.Activate(CLSCTX_ALL, None)?;
        v.SetMute(!v.GetMute()?.as_bool(), std::ptr::null())
    };
    run().map_err(|e: windows::core::Error| e.message())
}

pub fn show() {
    if let Some(call) = current() {
        apps::show_exe(&call.exe);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_call_apps_count() {
        assert!(is_call_app(r"C:\a\app-1.0\Discord.exe"));
        assert!(!is_call_app(r"C:\obs\obs64.exe"));
        assert!(!is_call_app(""));
    }
    #[test]
    #[ignore = "지금 진행 중인 통화를 본다"]
    fn real_call() {
        system::com();
        let started = Instant::now();
        let live = scan(None).unwrap();
        println!("찾는 데 {:?}", started.elapsed());
        let Some(l) = live else { return println!("통화 없음") };
        println!("{} 입력 {} 출력 {}", l.exe.rsplit('\\').next().unwrap(), l.mine.len(), l.theirs.len());
        for _ in 0..30 {
            print!("{:.2}/{:.2} ", peak(&l.theirs), peak(&l.mine));
            std::thread::sleep(Duration::from_millis(100));
        }
        println!();
    }
}
