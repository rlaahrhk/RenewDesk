//! 통화 감지: 통화 앱이 마이크를 열어 둔 동안을 통화로 보고, 내 소리와 상대 소리의 크기를 잰다. 소리 내용은 읽지 않는다.
use crate::{apps, controls, sound, system};
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use windows::core::{Interface, Result};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::CLSCTX_ALL;

/// 녹화 앱도 마이크를 열어 두므로 통화에 쓰는 앱만 센다. Discord는 통화방에 들어가 있는 동안에만 연다.
const CALL_APPS: [&str; 17] = [
    "discord.exe", "discordptb.exe", "discordcanary.exe", "zoom.exe", "aomhost64.exe", "ms-teams.exe", "ms-teams_modulehost.exe", "teams.exe", "slack.exe", "ciscocollabhost.exe",
    "kakaotalk.exe", "skype.exe", "line.exe", "telegram.exe", "whatsapp.root.exe", "signal.exe", "phoneexperiencehost.exe",
];
/// 소리만 맡는 보조 프로그램과 창이 있는 본체. 같은 폴더에 있다.
const HELPERS: [(&str, &str); 2] = [("aomhost64.exe", "Zoom.exe"), ("ms-teams_modulehost.exe", "ms-teams.exe")];
/// 잠깐 열렸다 닫히는 경우는 통화로 보지 않는다.
const SETTLE: Duration = Duration::from_secs(2);

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Call {
    app: String,
    icon: Option<String>,
    /// 시작한 때(유닉스 밀리초). RenewDesk보다 먼저 시작한 통화는 알 수 없어 None.
    since: Option<u64>,
    /// 앱에서 마이크를 껐는지. 단추를 찾지 못한 앱은 None.
    muted: Option<bool>,
    /// 앱에서 헤드셋을 껐는지. Discord만 있다.
    deaf: Option<bool>,
    leave: bool,
    #[serde(skip)]
    exe: String,
    /// 소리를 맡은 프로그램. 본체와 다를 수 있다.
    #[serde(skip)]
    voice: String,
}

/// 통화 카드를 열었을 때만 읽는 자세한 정보
#[derive(Serialize)]
pub struct Details {
    #[serde(flatten)]
    room: controls::Room,
    /// 통화 앱이 쓰고 있는 장치 이름
    inputs: Vec<String>,
    outputs: Vec<String>,
    /// 통화 앱의 음량과, 음량을 바꿀 때 쓰는 이름
    volume: Option<u32>,
    voice: String,
}

struct Live {
    exe: String,
    mine: Vec<IAudioMeterInformation>,
    theirs: Vec<IAudioMeterInformation>,
}

/// 나가기를 누른 뒤에는 끝났는지 더 자주 본다.
static LEFT: AtomicBool = AtomicBool::new(false);
static CURRENT: Mutex<Option<Call>> = Mutex::new(None);

pub fn current() -> Option<Call> {
    CURRENT.lock().unwrap().clone()
}
/// 통화 중인 앱의 본체 실행 파일
pub fn current_exe() -> Option<String> {
    CURRENT.lock().unwrap().as_ref().map(|c| c.exe.clone())
}

fn file_name(exe: &str) -> String {
    exe.rsplit('\\').next().unwrap_or_default().to_lowercase()
}
pub fn is_call_app(exe: &str) -> bool {
    CALL_APPS.contains(&file_name(exe).as_str())
}
pub fn is_discord(exe: &str) -> bool {
    file_name(exe).starts_with("discord")
}
fn main_exe(exe: &str) -> String {
    let main = HELPERS.iter().find(|(helper, _)| file_name(exe) == *helper).map(|(_, main)| Path::new(exe).with_file_name(main));
    main.filter(|p| p.exists()).map_or_else(|| exe.to_owned(), |p| p.to_string_lossy().into_owned())
}

/// 장치에서 소리가 흐르고 있는 세션: 실행 파일, 크기 재는 도구
fn flowing(device: &IMMDevice) -> Result<Vec<(String, IAudioMeterInformation)>> {
    let mut found = Vec::new();
    unsafe {
        let list = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
        for i in 0..list.GetCount()? {
            let Ok(s) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if s.GetState() != Ok(AudioSessionStateActive) {
                continue;
            }
            if let (Some(exe), Ok(meter)) = (s.GetProcessId().ok().and_then(sound::exe_of), s.cast()) {
                found.push((exe, meter));
            }
        }
    }
    Ok(found)
}
fn plugged(flow: EDataFlow) -> Result<Vec<IMMDevice>> {
    unsafe {
        let list = sound::enumerator()?.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE)?;
        (0..list.GetCount()?).map(|i| list.Item(i)).collect()
    }
}
/// 모든 장치에서 소리가 흐르는 세션. 장치 하나가 막 빠졌더라도 나머지는 계속 본다.
pub fn active(flow: EDataFlow) -> Result<Vec<(String, IAudioMeterInformation)>> {
    Ok(plugged(flow)?.iter().filter_map(|d| flowing(d).ok()).flatten().collect())
}

pub fn details() -> Option<Details> {
    let Call { exe, voice, .. } = current()?;
    let used = |flow| -> Vec<String> {
        let uses = |d: &IMMDevice| flowing(d).is_ok_and(|l| l.iter().any(|(e, _)| *e == voice));
        plugged(flow).unwrap_or_default().iter().filter(|d| uses(d)).filter_map(|d| sound::name_of(d).ok()).collect()
    };
    let (inputs, outputs, volume) = (used(eCapture), used(eRender), sound::app_level(&voice));
    let room = if is_discord(&exe) { controls::room(&exe).unwrap_or_default() } else { Default::default() };
    Some(Details { room, inputs, outputs, volume, voice })
}

/// 통화가 여럿이면 보여 주던 앱을 계속 보여 준다.
fn scan(before: Option<&str>) -> Result<Option<Live>> {
    let calls: Vec<_> = active(eCapture)?.into_iter().filter(|(exe, _)| is_call_app(exe)).collect();
    let Some((exe, _)) = calls.iter().find(|(exe, _)| Some(exe.as_str()) == before).or(calls.first()) else { return Ok(None) };
    let exe = exe.clone();
    let same = |list: Vec<(String, IAudioMeterInformation)>| list.into_iter().filter(|(e, _)| *e == exe).map(|(_, m)| m).collect();
    let (mine, theirs) = (same(calls), same(active(eRender)?));
    Ok(Some(Live { exe, mine, theirs }))
}

/// 말소리 범위(-38~-6dB)를 0~1로 편다. 방 안의 잔소음은 0이 된다.
fn loudness(peak: f32) -> f32 {
    let level = (20.0 * peak.max(1e-6).log10() + 38.0) / 32.0;
    (level.clamp(0.0, 1.0) * 50.0).round() / 50.0
}
fn level(meters: &[IAudioMeterInformation]) -> f32 {
    loudness(meters.iter().filter_map(|m| unsafe { m.GetPeakValue() }.ok()).fold(0.0, f32::max))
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
        let mut still = 0;
        loop {
            let left = LEFT.load(SeqCst);
            if checked.elapsed() >= Duration::from_millis(if left { 250 } else { 1000 }) {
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
                        if missed >= 3 || left {
                            (live, seen) = (None, None);
                            LEFT.store(false, SeqCst);
                        }
                    }
                }
                first = false;
            }
            let shown = live.as_ref().zip(seen).filter(|(_, (at, _))| at.elapsed() >= SETTLE);
            if let Some((l, (_, since))) = shown {
                let exe = main_exe(&l.exe);
                let ((name, icon), now) = (apps::describe_exe(&exe), controls::state());
                publish(&app, Some(Call { app: name, icon, since, muted: now.mic, deaf: now.deaf, leave: now.leave, exe, voice: l.exe.clone() }));
                // 앱에서 마이크를 꺼도 소리는 앱까지 들어오므로 꺼진 동안에는 움직이지 않게 한다.
                let silent = now.mic == Some(true) || now.deaf == Some(true);
                let levels = [level(&l.theirs), if silent { 0.0 } else { level(&l.mine) }];
                // 조용해진 뒤에도 물결이 가라앉을 만큼은 더 보낸다.
                still = if levels == [0.0; 2] { still + 1 } else { 0 };
                if still <= 6 {
                    let _ = app.emit("call-level", levels);
                }
            } else {
                publish(&app, None);
            }
            std::thread::sleep(Duration::from_millis(if live.is_some() { 33 } else { 2000 }));
        }
    });
}

/// 통화방에서 나간다.
pub fn leave() -> std::result::Result<(), String> {
    controls::click(controls::Button::Leave)?;
    LEFT.store(true, SeqCst);
    Ok(())
}

pub fn show() {
    if let Some(exe) = current_exe() {
        apps::show_exe(&exe);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_call_apps_count() {
        assert!(is_call_app(r"C:\a\app-1.0\Discord.exe") && is_discord(r"C:\a\app-1.0\Discord.exe"));
        assert!(is_call_app(r"C:\Zoom\bin\Zoom.exe") && !is_discord(r"C:\Zoom\bin\Zoom.exe"));
        assert!(!is_call_app(r"C:\obs\obs64.exe"));
        assert!(!is_call_app(""));
    }
    #[test]
    fn only_speech_moves_the_wave() {
        assert_eq!((loudness(0.0), loudness(0.01), loudness(1.0)), (0.0, 0.0, 1.0));
        assert!(loudness(0.1) > 0.4 && loudness(0.3) > loudness(0.1));
    }
    #[test]
    #[ignore = "지금 진행 중인 통화를 본다"]
    fn real_call() {
        system::com();
        let started = Instant::now();
        let live = scan(None).unwrap();
        println!("찾는 데 {:?}", started.elapsed());
        let Some(l) = live else { return println!("통화 없음") };
        println!("{} 입력 {} 출력 {}", file_name(&l.exe), l.mine.len(), l.theirs.len());
        for _ in 0..90 {
            print!("{:.2}/{:.2} ", level(&l.theirs), level(&l.mine));
            std::thread::sleep(Duration::from_millis(33));
        }
        println!();
    }
}
