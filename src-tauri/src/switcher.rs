//! Alt+Tab·Alt+Space·Windows 키 후크, 창 목록, 미리보기.
use crate::{apps, image, overlay, system};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// 아무 앱도 쓰지 않는 키. Alt만 눌렀다 뗀 것으로 보여 메뉴가 열리는 일을 막는다.
const DUMMY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

static ENABLED: AtomicBool = AtomicBool::new(false);
static SEARCH: AtomicBool = AtomicBool::new(false);
/// Windows 키로 자체 시작 화면을 연다.
static WIN_KEY: AtomicBool = AtomicBool::new(false);
/// Windows 키를 누른 뒤 다른 키를 아직 누르지 않았다.
static TAP: AtomicBool = AtomicBool::new(false);
/// 열려 있는 전환의 번호. 닫혀 있으면 0. 앞번 전환의 늦은 신호가 다음 전환을 닫지 않게 번호로 가린다.
static OPEN: AtomicUsize = AtomicUsize::new(0);
static ROUND: AtomicUsize = AtomicUsize::new(0);
/// Alt를 놓았고, 고른 창으로 아직 옮겨 가는 중이다.
static SWITCHING: AtomicBool = AtomicBool::new(false);
/// 전체 화면 위에 보이려고 바 창이 앞에 나와 있다.
static FRONT: AtomicBool = AtomicBool::new(false);
static KEYS: OnceLock<Sender<Input>> = OnceLock::new();

#[derive(Debug, PartialEq)]
enum Input {
    Search,
    /// Windows 키를 눌렀다. 빈 키를 보태 Windows 시작 메뉴가 열리지 않게 한다.
    Mask,
    Start,
    Open { reverse: bool, round: usize },
    Key { key: String, shift: bool },
    Release,
    Cancel,
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Event {
    Open { windows: Vec<apps::OpenWindow>, reverse: bool, round: usize },
    Key { key: String, shift: bool },
    Release,
    Cancel,
    Thumb { hwnd: isize, image: Option<String> },
}

pub fn set_enabled(alt_tab: bool, alt_space: bool, win_key: bool) {
    ENABLED.store(alt_tab, SeqCst);
    SEARCH.store(alt_space, SeqCst);
    WIN_KEY.store(win_key, SeqCst);
}
pub fn is_open() -> bool {
    OPEN.load(SeqCst) != 0
}
/// `round`번 전환을 끝내고, 고른 창이 있으면 그 창으로 간다.
pub fn finish(app: &AppHandle, round: usize, chosen: Option<isize>) {
    let _ = OPEN.compare_exchange(round, 0, SeqCst, SeqCst);
    if FRONT.swap(false, SeqCst) {
        if let Some(bar) = overlay::main_bar(app) {
            overlay::stop_typing(&bar, chosen.is_none());
        }
    }
    if let Some(hwnd) = chosen {
        apps::switch_to(hwnd);
    }
    SWITCHING.store(false, SeqCst);
}

/// 키 놓침을 놓친 경우(잠금 화면 등)에 전환기가 남지 않게 한다.
pub fn close_if_alt_released() {
    if is_open() && unsafe { GetAsyncKeyState(VK_MENU.0 as i32) } >= 0 && OPEN.swap(0, SeqCst) != 0 {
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
            let round = ROUND.fetch_add(1, SeqCst) + 1;
            OPEN.store(round, SeqCst);
            send(Input::Open { reverse: shift, round });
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
                OPEN.store(0, SeqCst);
                SWITCHING.store(true, SeqCst);
                send(Input::Release);
            }
            false
        }
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_LWIN | VK_RWIN => false,
        _ => {
            if down {
                if vk == VK_ESCAPE {
                    OPEN.store(0, SeqCst);
                    send(Input::Cancel);
                } else if let Some(key) = key_name(vk) {
                    send(Input::Key { key, shift });
                }
            }
            true
        }
    }
}

/// Windows 키만 눌렀다 떼면 시작 화면을 연다. 키는 가로채지 않으므로 Win+E 같은 단축키는 그대로 동작한다.
/// `alone`은 다른 보조 키가 눌리지 않았고 누르고 있어 되풀이된 입력도 아닐 때 true.
/// Windows 시작 메뉴가 이미 열려 있으면 false로 받아 Windows가 그 메뉴를 닫게 둔다. 열린 동안에는 포커스를 넘겨받지 못한다.
fn watch_win(vk: VIRTUAL_KEY, down: bool, alone: bool) {
    match (vk, down) {
        (DUMMY, _) => {}
        (VK_LWIN | VK_RWIN, true) => {
            if alone && WIN_KEY.load(SeqCst) && !is_open() {
                TAP.store(true, SeqCst);
                send(Input::Mask);
            }
        }
        (VK_LWIN | VK_RWIN, false) => {
            if TAP.swap(false, SeqCst) {
                send(Input::Start);
            }
        }
        (_, true) => TAP.store(false, SeqCst),
        _ => {}
    }
}

/// 시작 화면을 열려고 누르고 있는 Windows 키의 되풀이된 입력인지
fn repeated_win(vk: VIRTUAL_KEY, down: bool, alone: bool) -> bool {
    matches!(vk, VK_LWIN | VK_RWIN) && down && !alone && TAP.load(SeqCst)
}

unsafe extern "system" fn hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        let held = |vk: VIRTUAL_KEY| GetAsyncKeyState(vk.0 as i32) < 0;
        let alt = k.flags.0 & LLKHF_ALTDOWN.0 != 0;
        let vk = VIRTUAL_KEY(k.vkCode as u16);
        // 후크 안에서는 지금 누른 키가 아직 상태에 반영되지 않아, 이미 눌려 있으면 되풀이된 입력이다.
        let win = matches!(vk, VK_LWIN | VK_RWIN);
        let alone = win && down && !alt && ![VK_CONTROL, VK_SHIFT, VK_LWIN, VK_RWIN].into_iter().any(held) && !apps::windows_start_open();
        // 누르고 있으면 되풀이되는 입력이 앞서 보낸 빈 키를 덮어, 뗄 때 Windows 시작 메뉴까지 열린다.
        if repeated_win(vk, down, alone) {
            return LRESULT(1);
        }
        watch_win(vk, down, alone);
        if handle(vk, down, alt, held(VK_CONTROL), held(VK_SHIFT)) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

/// 보이는 창부터 네 개씩 미리보기를 만든다. 그 사이 전환기가 닫히면 멈춘다.
fn capture(app: AppHandle, windows: Vec<apps::OpenWindow>, round: usize) {
    // 고른 크기(ui/switcher.js)에 맞춰 흐리지 않을 만큼만 크게 담는다.
    let size = crate::settings::get().ui.get("switch_size").and_then(|v| v.as_f64()).unwrap_or(1.35);
    let (w_max, h_max) = if size > 1.5 { (620, 366) } else { (480, 284) };
    std::thread::spawn(move || {
        // 짧게 눌러 바로 바꾸는 경우에는 캡처하지 않는다.
        std::thread::sleep(Duration::from_millis(60));
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    system::com();
                    while OPEN.load(SeqCst) == round {
                        let Some(w) = windows.get(next.fetch_add(1, SeqCst)) else { break };
                        if !w.minimized {
                            let image = image::window(HWND(w.hwnd as *mut _), w_max, h_max);
                            let _ = app.emit("switcher", Event::Thumb { hwnd: w.hwnd, image });
                        }
                    }
                });
            }
        });
    });
}

/// 저수준 후크는 설치한 스레드가 메시지를 계속 처리해야 동작한다. 제때 답하지 못하면 Windows가 키를 그냥 흘려보내
/// 기본 Alt+Tab이 뜨므로, 게임이나 미리보기 캡처로 바쁠 때도 밀리지 않게 가장 먼저 실행한다.
fn listen() {
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let install = || SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), None, 0);
        let mut installed = match install() {
            Ok(h) => h,
            Err(e) => return eprintln!("Alt+Tab을 가로채지 못했습니다: {}", e.message()),
        };
        // 몇 번 늦으면 Windows가 알리지 않고 후크를 떼어 버리므로 10초마다 다시 건다.
        SetTimer(None, 0, 10_000, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_TIMER && !is_open() {
                if let Ok(new) = install() {
                    let _ = UnhookWindowsHookEx(installed);
                    installed = new;
                }
            }
        }
    }
}

/// 앞번에 고른 창으로 다 옮겨 간 뒤에 목록을 만들어야, 빠르게 연타해도 순서가 맞는다.
fn wait_for_switch() {
    let start = Instant::now();
    while SWITCHING.load(SeqCst) && start.elapsed() < Duration::from_millis(200) {
        std::thread::sleep(Duration::from_millis(2));
    }
    SWITCHING.store(false, SeqCst);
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
                Input::Mask => {
                    apps::press(&[DUMMY]);
                    continue;
                }
                Input::Start => {
                    let _ = app.emit("start", ());
                    continue;
                }
                Input::Open { reverse, round } => {
                    apps::press(&[DUMMY]);
                    wait_for_switch();
                    let windows = apps::open_windows();
                    capture(app.clone(), windows.clone(), round);
                    if overlay::over_fullscreen(&app) {
                        FRONT.store(true, SeqCst);
                    }
                    Event::Open { windows, reverse, round }
                }
                Input::Key { key, shift } => Event::Key { key, shift },
                Input::Release => Event::Release,
                Input::Cancel => Event::Cancel,
            };
            let _ = app.emit("switcher", event);
        }
    });
    std::thread::spawn(listen);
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
        set_enabled(true, true, true);
        assert!(!down(VK_SPACE, false, false, false), "Alt 없는 스페이스는 그대로 둔다");
        assert!(down(VK_SPACE, true, false, false));
        assert_eq!(rx.try_recv().unwrap(), Input::Search);
        assert!(!down(VK_TAB, false, false, false));
        assert!(!down(VK_TAB, true, true, false), "Ctrl+Alt+Tab은 건드리지 않는다");
        assert!(down(VK_TAB, true, false, true));
        assert_eq!(rx.try_recv().unwrap(), Input::Open { reverse: true, round: OPEN.load(SeqCst) });
        assert!(down(VK_S, true, false, false));
        assert_eq!(rx.try_recv().unwrap(), Input::Key { key: "S".into(), shift: false });
        assert!(!handle(VK_LMENU, false, false, false, false), "Alt 놓음은 앱에도 전달한다");
        assert_eq!(rx.try_recv().unwrap(), Input::Release);
        assert!(!down(VK_S, false, false, false), "닫힌 뒤에는 글자를 가로채지 않는다");
        assert!(down(VK_TAB, true, false, false) && down(VK_ESCAPE, true, false, false));
        assert!(!is_open());
        // 연타: 첫 전환이 끝났다는 신호가 두 번째 전환이 열린 뒤에 와도 두 번째는 열려 있어야 한다.
        assert!(down(VK_TAB, true, false, false));
        let first = OPEN.load(SeqCst);
        handle(VK_LMENU, false, false, false, false);
        assert!(SWITCHING.load(SeqCst));
        assert!(down(VK_TAB, true, false, false));
        assert!(OPEN.compare_exchange(first, 0, SeqCst, SeqCst).is_err() && is_open());
        handle(VK_LMENU, false, false, false, false);
        wait_for_switch();
        assert!(!is_open() && !SWITCHING.load(SeqCst), "답이 없어도 기다림은 끝난다");
        while rx.try_recv().is_ok() {}
        watch_win(VK_LWIN, true, true);
        watch_win(DUMMY, true, false);
        assert!(repeated_win(VK_LWIN, true, false) && !repeated_win(VK_LWIN, false, false) && !repeated_win(VK_E, true, false));
        watch_win(VK_LWIN, false, false);
        assert!(!repeated_win(VK_LWIN, true, false), "누른 것을 보지 못한 입력은 막지 않는다");
        assert_eq!((rx.try_recv().unwrap(), rx.try_recv().unwrap()), (Input::Mask, Input::Start));
        watch_win(VK_LWIN, true, true);
        watch_win(VK_E, true, false);
        watch_win(VK_LWIN, false, false);
        assert_eq!(rx.try_recv().unwrap(), Input::Mask);
        assert!(rx.try_recv().is_err(), "Win+E는 시작 화면을 열지 않는다");
        set_enabled(true, true, false);
        watch_win(VK_LWIN, true, true);
        watch_win(VK_LWIN, false, false);
        assert!(rx.try_recv().is_err(), "꺼 두면 Windows에 맡긴다");
    }
    #[test]
    fn keypad_digits_and_unknown_keys() {
        assert_eq!(key_name(VK_NUMPAD3).as_deref(), Some("3"));
        assert_eq!(key_name(VK_F5), None);
    }
    #[test]
    #[ignore = "아무 앱도 쓰지 않는 키를 보내 후크가 답하는 시간을 잰다"]
    fn real_hook_latency() {
        std::thread::spawn(listen);
        std::thread::sleep(Duration::from_millis(300));
        let measure = |name: &str| {
            let (mut took, start) = (Vec::new(), Instant::now());
            while start.elapsed() < Duration::from_secs(6) {
                let t = Instant::now();
                apps::press(&[DUMMY]);
                took.push(t.elapsed().as_micros());
                std::thread::sleep(Duration::from_millis(5));
            }
            took.sort();
            println!("{name}: {}번, 중간 {}us, 99% {}us, 최대 {}us", took.len(), took[took.len() / 2], took[took.len() * 99 / 100], took[took.len() - 1]);
        };
        measure("쉬는 중");
        let busy = AtomicBool::new(true);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    system::com();
                    while busy.load(SeqCst) {
                        for w in apps::open_windows().iter().filter(|w| !w.minimized) {
                            let _ = image::window(HWND(w.hwnd as *mut _), 440, 260);
                        }
                    }
                });
            }
            measure("미리보기 캡처 중");
            busy.store(false, SeqCst);
        });
    }
}
