//! 타이머 하나. 화면이 숨겨져 있어도 제때 울리도록 여기서 시간을 잰다.
use crate::settings;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_LOOP, SND_NODEFAULT};

const RING_MS: u64 = 60_000;
/// 꺼져 있던 동안 이보다 오래 지난 타이머는 울리지 않고 버린다.
const STALE_MS: u64 = 600_000;

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Timer {
    total: u64,
    end: u64,
    /// 일시정지했을 때 남은 시간
    paused: Option<u64>,
    ringing: bool,
}

static TIMER: Mutex<Option<Timer>> = Mutex::new(None);

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

fn change(timer: &Option<Timer>, action: &str, ms: u64, now: u64) -> Option<Timer> {
    if action == "start" {
        return (ms > 0).then_some(Timer { total: ms, end: now + ms, paused: None, ringing: false });
    }
    let mut t = timer.clone()?;
    match action {
        "pause" if t.paused.is_none() && !t.ringing => t.paused = Some(t.end.saturating_sub(now)),
        "resume" => {
            if let Some(left) = t.paused.take() {
                t.end = now + left;
            }
        }
        "add" => {
            if t.ringing {
                return change(timer, "start", ms, now);
            }
            t.total += ms;
            t.end += ms;
            t.paused = t.paused.map(|left| left + ms);
        }
        "cancel" => return None,
        _ => {}
    }
    Some(t)
}

fn sound(on: bool) {
    let path = format!(r"{}\Media\Alarm01.wav", std::env::var("WINDIR").unwrap_or(r"C:\Windows".into()));
    let path = windows::core::HSTRING::from(path);
    unsafe {
        let _ = if on {
            PlaySoundW(&path, None, SND_FILENAME | SND_ASYNC | SND_LOOP | SND_NODEFAULT)
        } else {
            PlaySoundW(PCWSTR::null(), None, SND_ASYNC)
        };
    }
}

fn store(app: &AppHandle, slot: &mut Option<Timer>, next: Option<Timer>) {
    let ringing = |t: &Option<Timer>| t.as_ref().is_some_and(|t| t.ringing);
    if ringing(slot) != ringing(&next) {
        sound(ringing(&next));
    }
    let file = settings::dir().join("timer.json");
    let _ = match next.as_ref().filter(|t| !t.ringing).and_then(|t| serde_json::to_string(t).ok()) {
        Some(json) => std::fs::write(file, json),
        None => std::fs::remove_file(file),
    };
    let _ = app.emit("timer", &next);
    *slot = next;
}

pub fn load() {
    let saved = std::fs::read_to_string(settings::dir().join("timer.json")).ok();
    let timer: Option<Timer> = saved.and_then(|s| serde_json::from_str(&s).ok());
    *TIMER.lock().unwrap() = timer.filter(|t| t.paused.is_some() || t.end + STALE_MS > now());
}

pub fn get() -> Option<Timer> {
    TIMER.lock().unwrap().clone()
}

pub fn act(app: &AppHandle, action: &str, ms: u64) {
    let mut slot = TIMER.lock().unwrap();
    let next = change(&slot, action, ms, now());
    store(app, &mut slot, next);
}

fn due(t: &Timer, now: u64) -> Option<Option<Timer>> {
    if t.paused.is_some() || now < t.end {
        None
    } else if !t.ringing {
        Some(Some(Timer { ringing: true, end: now, ..t.clone() }))
    } else {
        (now >= t.end + RING_MS).then_some(None)
    }
}

/// 자주 불러도 되며, 끝난 순간 울리고 1분 뒤 스스로 멈춘다.
pub fn tick(app: &AppHandle) {
    let mut slot = TIMER.lock().unwrap();
    if let Some(next) = slot.as_ref().and_then(|t| due(t, now())) {
        store(app, &mut slot, next);
    }
}

pub fn is_ringing() -> bool {
    TIMER.lock().unwrap().as_ref().is_some_and(|t| t.ringing)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pause_keeps_remaining_time() {
        let t = change(&None, "start", 10_000, 1_000);
        let paused = change(&t, "pause", 0, 4_000);
        assert_eq!(paused.as_ref().unwrap().paused, Some(7_000));
        assert_eq!(due(paused.as_ref().unwrap(), 99_000), None);
        assert_eq!(change(&paused, "resume", 0, 50_000).unwrap().end, 57_000);
    }
    #[test]
    fn rings_then_stops_by_itself() {
        let t = change(&None, "start", 10_000, 0).unwrap();
        assert_eq!(due(&t, 9_999), None);
        let ringing = due(&t, 10_000).unwrap().unwrap();
        assert!(ringing.ringing);
        assert_eq!(due(&ringing, 10_000 + RING_MS), Some(None));
        assert!(!change(&Some(ringing), "add", 60_000, 20_000).unwrap().ringing);
    }
    #[test]
    fn nothing_to_change_without_timer() {
        assert_eq!(change(&None, "add", 60_000, 0), None);
        assert_eq!(change(&None, "start", 0, 0), None);
    }
}
