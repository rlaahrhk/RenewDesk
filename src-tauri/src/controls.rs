//! 통화 앱 창에 있는 단추(마이크·헤드셋·나가기)를 Windows 접근성 기능으로 읽고 대신 누른다. Windows 마이크 설정은 건드리지 않는다.
use crate::{call, sound, system};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{Result, BOOL, BSTR};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Button {
    Mic,
    Deaf,
    Leave,
}

/// 단추를 찾지 못했으면 None 또는 false.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct State {
    /// 마이크가 꺼져 있는지
    pub mic: Option<bool>,
    /// 헤드셋이 꺼져 있는지
    pub deaf: Option<bool>,
    pub leave: bool,
}

type Reply = std::result::Result<(), String>;
static STATE: Mutex<State> = Mutex::new(State { mic: None, deaf: None, leave: false });
static REQUESTS: OnceLock<Sender<(Button, Sender<Reply>)>> = OnceLock::new();

pub fn state() -> State {
    *STATE.lock().unwrap()
}

/// "Mute, currently unmuted, Alt+A"나 "음소거(Ctrl+Shift+M)"에서 앞부분만 본다.
fn head(name: &str) -> String {
    name.split([',', '(']).next().unwrap_or_default().trim().to_lowercase()
}

fn kind(name: &str, id: &str) -> Option<Button> {
    const MIC: [&str; 18] = [
        "음소거", "음소거 해제", "내 오디오 음소거", "내 오디오 음소거 해제", "오디오 음소거", "오디오 음소거 해제", "마이크 음소거", "마이크 음소거 해제", "마이크 끄기", "마이크 켜기",
        "mute", "unmute", "mute my audio", "unmute my audio", "mute mic", "unmute mic", "mute microphone", "unmute microphone",
    ];
    match head(name).as_str() {
        _ if id == "microphone-button" => Some(Button::Mic),
        "헤드셋 음소거" | "헤드셋 음소거 해제" | "deafen" | "undeafen" => Some(Button::Deaf),
        "연결 끊기" | "disconnect" => Some(Button::Leave),
        h if MIC.contains(&h) => Some(Button::Mic),
        _ => None,
    }
}

/// 누르면 켜진다고 적힌 단추는 지금 꺼져 있다는 뜻이다.
fn name_says_off(name: &str) -> bool {
    let name = head(name);
    ["해제", "켜기", "unmute"].iter().any(|w| name.contains(w))
}

/// 화면 순서대로 늘어놓은 단추에서 [마이크, 헤드셋, 나가기]를 고른다.
/// Discord 대화에 있는 동영상에도 "음소거"가 있어, 내 정보 칸의 헤드셋 단추 바로 앞에 있는 것을 쓴다.
fn pick(kinds: &[Option<Button>], discord: bool) -> [Option<usize>; 3] {
    if !discord {
        return [kinds.iter().position(|k| *k == Some(Button::Mic)), None, None];
    }
    let Some(deaf) = kinds.iter().rposition(|k| *k == Some(Button::Deaf)) else { return [None; 3] };
    let before = |b| kinds[..deaf].iter().rposition(|k| *k == Some(b));
    [before(Button::Mic), Some(deaf), before(Button::Leave)]
}

/// 트레이로 내려가 보이지 않는 창도 함께 찾는다.
fn windows_of(exe: &str) -> Vec<HWND> {
    unsafe extern "system" fn collect(h: HWND, out: LPARAM) -> BOOL {
        if GetWindowTextLengthW(h) > 0 {
            (*(out.0 as *mut Vec<HWND>)).push(h);
        }
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize)) };
    let mut names = std::collections::HashMap::new();
    all.retain(|h| {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(*h, Some(&mut pid)) };
        *names.entry(pid).or_insert_with(|| sound::exe_of(pid).is_some_and(|e| e.eq_ignore_ascii_case(exe)))
    });
    all
}

type Found = [Option<IUIAutomationElement>; 3];

fn find(ui: &IUIAutomation, exe: &str) -> Result<Found> {
    let discord = call::is_discord(exe);
    unsafe {
        let buttons = ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ButtonControlTypeId.0))?;
        let cache = ui.CreateCacheRequest()?;
        cache.AddProperty(UIA_NamePropertyId)?;
        cache.AddProperty(UIA_AutomationIdPropertyId)?;
        for window in windows_of(exe) {
            let Ok(list) = ui.ElementFromHandle(window).and_then(|w| w.FindAllBuildCache(TreeScope_Descendants, &buttons, &cache)) else { continue };
            let all: Vec<IUIAutomationElement> = (0..list.Length()?).filter_map(|i| list.GetElement(i).ok()).collect();
            let text = |s: Result<BSTR>| s.map(|s| s.to_string()).unwrap_or_default();
            let kinds: Vec<_> = all.iter().map(|e| kind(&text(e.CachedName()), &text(e.CachedAutomationId()))).collect();
            let at = pick(&kinds, discord);
            if at[0].is_some() {
                return Ok(at.map(|i| i.map(|i| all[i].clone())));
            }
        }
    }
    Ok([None, None, None])
}

fn is_off(e: &IUIAutomationElement) -> Result<bool> {
    unsafe {
        match e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            Ok(t) => Ok(t.CurrentToggleState()? == ToggleState_On),
            Err(_) => Ok(name_says_off(&e.CurrentName()?.to_string())),
        }
    }
}

fn press(e: &IUIAutomationElement) -> Result<()> {
    unsafe {
        if let Ok(t) = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            return t.Toggle();
        }
        e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?.Invoke()
    }
}

/// 단추가 사라졌으면 오류를 돌려주어 다시 찾게 한다.
fn read(found: &Found) -> Result<State> {
    let [mic, deaf, leave] = found;
    let leave = leave.as_ref().is_some_and(|e| unsafe { e.CurrentIsEnabled() }.is_ok_and(|on| on.as_bool()));
    Ok(State { mic: mic.as_ref().map(is_off).transpose()?, deaf: deaf.as_ref().map(is_off).transpose()?, leave })
}

fn client() -> Result<IUIAutomation> {
    unsafe {
        let ui: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        // 통화 앱이 멈춰 있어도 오래 기다리지 않는다.
        ui.SetConnectionTimeout(1000)?;
        ui.SetTransactionTimeout(2000)?;
        windows::core::Interface::cast(&ui)
    }
}

pub fn watch() {
    let (tx, rx) = channel::<(Button, Sender<Reply>)>();
    let _ = REQUESTS.set(tx);
    std::thread::spawn(move || {
        system::com();
        let Ok(ui) = client() else { return };
        let (mut found, mut owner): (Found, String) = ([None, None, None], String::new());
        let mut looked = Instant::now() - Duration::from_secs(60);
        loop {
            let request = match rx.recv_timeout(Duration::from_millis(400)) {
                Ok(r) => Some(r),
                Err(RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            };
            let exe = call::current_exe().unwrap_or_default();
            if exe != owner {
                (found, owner) = ([None, None, None], exe);
                looked = Instant::now() - Duration::from_secs(60);
            }
            let mut state = read(&found);
            // 나가기 단추는 통화방에 들어온 뒤에 생기므로 없으면 다시 찾아본다.
            let lacking = state.as_ref().map_or(true, |s| s.mic.is_none() || (s.deaf.is_some() && !s.leave));
            if !owner.is_empty() && lacking && (request.is_some() || looked.elapsed() > Duration::from_secs(2)) {
                looked = Instant::now();
                found = find(&ui, &owner).unwrap_or([None, None, None]);
                state = read(&found);
            }
            if let Some((button, reply)) = request {
                let done = found[button as usize].as_ref().map(press);
                let _ = reply.send(match done {
                    Some(Ok(())) => Ok(()),
                    _ => Err("통화 앱 창에서 단추를 찾지 못했습니다. 앱의 설정 창이 열려 있으면 닫고 다시 눌러 주세요.".into()),
                });
                if matches!(done, Some(Ok(()))) {
                    // 앱이 화면을 바꿀 틈을 준 뒤 읽는다.
                    std::thread::sleep(Duration::from_millis(60));
                    state = read(&found);
                }
            }
            *STATE.lock().unwrap() = state.unwrap_or_default();
        }
    });
}

pub fn click(button: Button) -> Reply {
    let (tx, rx) = channel();
    REQUESTS.get().and_then(|r| r.send((button, tx)).ok()).ok_or("통화 단추를 쓸 수 없습니다.")?;
    rx.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| Err("통화 앱이 응답하지 않습니다.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_from_each_app() {
        assert_eq!(kind("음소거", ""), Some(Button::Mic));
        assert_eq!(kind("Unmute, currently muted, Alt+A", ""), Some(Button::Mic));
        assert_eq!(kind("음소거 해제(Ctrl+Shift+M)", "microphone-button"), Some(Button::Mic));
        assert_eq!(kind("헤드셋 음소거", ""), Some(Button::Deaf));
        assert_eq!(kind("연결 끊기", ""), Some(Button::Leave));
        assert_eq!(kind("모두 음소거", ""), None);
        assert!(name_says_off("Unmute, currently muted, Alt+A") && name_says_off("음소거 해제"));
        assert!(!name_says_off("Mute, currently unmuted, Alt+A"));
    }
    #[test]
    fn discord_takes_buttons_next_to_the_headset() {
        let (m, d, l) = (Some(Button::Mic), Some(Button::Deaf), Some(Button::Leave));
        assert_eq!(pick(&[None, l, None, m, d, None, m], true), [Some(3), Some(4), Some(1)]);
        assert_eq!(pick(&[m, l], true), [None; 3]);
        assert_eq!(pick(&[None, m, d, l], false), [Some(1), None, None]);
    }
    /// 읽기만 하고 누르지 않는다.
    #[test]
    #[ignore = "켜져 있는 Discord 창을 읽는다"]
    fn real_buttons() {
        system::com();
        let ui = client().unwrap();
        let exe = std::env::var("CALL_EXE").unwrap();
        for _ in 0..3 {
            let at = Instant::now();
            let found = find(&ui, &exe).unwrap();
            let looked = at.elapsed();
            let at = Instant::now();
            println!("찾기 {looked:?} 상태 {:?} 읽기 {:?}", read(&found), at.elapsed());
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}
