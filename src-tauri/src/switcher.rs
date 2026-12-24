//! Alt+Tab·Alt+Space 키보드 후크, 창 목록, 미리보기.
use crate::{apps, image, system};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// 아무 앱도 쓰지 않는 키. Alt만 눌렀다 뗀 것으로 보여 메뉴가 열리는 일을 막는다.
const DUMMY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

static ENABLED: AtomicBool = AtomicBool::new(false);
static SEARCH: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicBool = AtomicBool::new(false);
static ROUND: AtomicUsize = AtomicUsize::new(0);
static KEYS: OnceLock<Sender<Input>> = OnceLock::new();

#[derive(Debug, PartialEq)]
enum Input {
    Search,
    Open { reverse: bool },
    Key { key: String, shift: bool },
    Release,
    Cancel,
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Event {
    Open { windows: Vec<apps::OpenWindow>, reverse: bool },
    Key { key: String, shift: bool },
    Release,
    Cancel,
    Thumb { hwnd: isize, image: Option<String> },
}

pub fn set_enabled(alt_tab: bool, alt_space: bool) {
    ENABLED.store(alt_tab, SeqCst);
    SEARCH.store(alt_space, SeqCst);
}
pub fn is_open() -> bool {
    OPEN.load(SeqCst)
}
/// 마우스로 고르거나 바깥을 눌러 끝낸 경우.
pub fn end() {
    OPEN.store(false, SeqCst);
}

/// 키 놓침을 놓친 경우(잠금 화면 등)에 전환기가 남지 않게 한다.
pub fn close_if_alt_released() {
    if is_open() && unsafe { GetAsyncKeyState(VK_MENU.0 as i32) } >= 0 && OPEN.swap(false, SeqCst) {
        send(Input::Cancel);
    }
}

fn send(input: Input) {
    if let Some(tx) = KEYS.get() {
        let _ = tx.send(input);
    }
}

fn key_name(vk: VIRTUAL_KEY) -> Option<String> {
    Some(match vk {
        VK_TAB => "Tab".into(),
        VK_ESCAPE => "Escape".into(),
        VK_DELETE => "Delete".into(),
        VK_BACK => "Backspace".into(),
        VK_RETURN => "Enter".into(),
        VK_SPACE => " ".into(),
        VK_LEFT => "ArrowLeft".into(),
        VK_RIGHT => "ArrowRight".into(),
        VK_UP => "ArrowUp".into(),
        VK_DOWN => "ArrowDown".into(),
        VIRTUAL_KEY(c @ (0x30..=0x39 | 0x41..=0x5A)) => (c as u8 as char).to_string(),
        VIRTUAL_KEY(c @ 0x60..=0x69) => (c - 0x60).to_string(),
        _ => return None,
    })
}

/// 키를 가로챘으면 true. 후크 안에서 불리므로 보내기만 하고 바로 돌아가야 한다.
fn handle(vk: VIRTUAL_KEY, down: bool, alt: bool, ctrl: bool, shift: bool) -> bool {
    if vk == DUMMY {
        return false;
    }
    if !is_open() {
        if down && vk == VK_TAB && alt && !ctrl && ENABLED.load(SeqCst) {
            OPEN.store(true, SeqCst);
            send(Input::Open { reverse: shift });
            return true;
        }
        if down && vk == VK_SPACE && alt && !ctrl && !shift && SEARCH.load(SeqCst) {
            send(Input::Search);
            return true;
        }
        return false;
    }
    match vk {
        VK_MENU | VK_LMENU | VK_RMENU => {
            if !down {
                OPEN.store(false, SeqCst);
                send(Input::Release);
            }
            false
        }
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_LWIN | VK_RWIN => false,
        _ => {
            if down {
                if vk == VK_ESCAPE {
                    OPEN.store(false, SeqCst);
                    send(Input::Cancel);
                } else if let Some(key) = key_name(vk) {
                    send(Input::Key { key, shift });
                }
            }
            true
        }
    }
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let held = |vk: VIRTUAL_KEY| GetAsyncKeyState(vk.0 as i32) < 0;
        let alt = k.flags.0 & LLKHF_ALTDOWN.0 != 0;
        if handle(VIRTUAL_KEY(k.vkCode as u16), down, alt, held(VK_CONTROL), held(VK_SHIFT)) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// 보이는 창부터 네 개씩 미리보기를 만든다. 그 사이 전환기가 닫히면 멈춘다.
fn capture(app: AppHandle, windows: Vec<apps::OpenWindow>, round: usize) {
    std::thread::spawn(move || {
        // 짧게 눌러 바로 바꾸는 경우에는 캡처하지 않는다.
        std::thread::sleep(Duration::from_millis(60));
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    system::com();
                    while is_open() && ROUND.load(SeqCst) == round {
                        let Some(w) = windows.get(next.fetch_add(1, SeqCst)) else { break };
                        if !w.minimized {
                            let image = image::window(HWND(w.hwnd as *mut _), 440, 260);
                            let _ = app.emit("switcher", Event::Thumb { hwnd: w.hwnd, image });
                        }
                    }
                });
            }
        });
    });
}

pub fn start(app: AppHandle) {
    let (tx, rx) = channel();
    let _ = KEYS.set(tx);
    std::thread::spawn(move || {
        system::com();
        for input in rx {
            let event = match input {
                Input::Search => {
                    apps::press(&[DUMMY]);
                    let _ = app.emit("search", ());
                    continue;
                }
                Input::Open { reverse } => {
                    apps::press(&[DUMMY]);
                    let windows = apps::open_windows();
                    capture(app.clone(), windows.clone(), ROUND.fetch_add(1, SeqCst) + 1);
                    Event::Open { windows, reverse }
                }
                Input::Key { key, shift } => Event::Key { key, shift },
                Input::Release => Event::Release,
                Input::Cancel => Event::Cancel,
            };
            let _ = app.emit("switcher", event);
        }
    });
    // 저수준 후크는 설치한 스레드가 메시지를 계속 처리해야 동작한다.
    std::thread::spawn(|| unsafe {
        if let Err(e) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0) {
            eprintln!("Alt+Tab을 가로채지 못했습니다: {}", e.message());
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 전역 상태를 쓰므로 한 테스트에서 순서대로 확인한다.
    #[test]
    fn hook_state_follows_alt_tab() {
        let (tx, rx) = channel();
        KEYS.set(tx).unwrap();
        let down = |vk, alt, ctrl, shift| handle(vk, true, alt, ctrl, shift);
        assert!(!down(VK_TAB, true, false, false), "꺼져 있으면 Windows에 맡긴다");
        set_enabled(true, true);
        assert!(!down(VK_SPACE, false, false, false), "Alt 없는 스페이스는 그대로 둔다");
        assert!(down(VK_SPACE, true, false, false));
        assert_eq!(rx.try_recv().unwrap(), Input::Search);
        assert!(!down(VK_TAB, false, false, false));
        assert!(!down(VK_TAB, true, true, false), "Ctrl+Alt+Tab은 건드리지 않는다");
        assert!(down(VK_TAB, true, false, true));
        assert_eq!(rx.try_recv().unwrap(), Input::Open { reverse: true });
        assert!(down(VK_S, true, false, false));
        assert_eq!(rx.try_recv().unwrap(), Input::Key { key: "S".into(), shift: false });
        assert!(!handle(VK_LMENU, false, false, false, false), "Alt 놓음은 앱에도 전달한다");
        assert_eq!(rx.try_recv().unwrap(), Input::Release);
        assert!(!down(VK_S, false, false, false), "닫힌 뒤에는 글자를 가로채지 않는다");
        assert!(down(VK_TAB, true, false, false) && down(VK_ESCAPE, true, false, false));
        assert!(!is_open());
    }
    #[test]
    fn keypad_digits_and_unknown_keys() {
        assert_eq!(key_name(VK_NUMPAD3).as_deref(), Some("3"));
        assert_eq!(key_name(VK_F5), None);
    }
}
