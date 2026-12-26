//! Windows 작업 표시줄 숨김·복구와 화면 가장자리 자리 확보(AppBar).
use crate::{logon, settings};
use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};
use std::time::{Duration, Instant};
use std::{fs, path::PathBuf};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_registry::{Type, CURRENT_USER};

const STUCK_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3";

fn state_file() -> PathBuf {
    settings::dir().join("taskbar.state")
}

/// 트레이를 받는 이 앱의 창(tray.rs).
pub static TRAY_HOST: AtomicIsize = AtomicIsize::new(0);

/// 셸은 처음 찾은 Shell_TrayWnd에 요청을 보내므로, 그 순간만 트레이 창을 맨 뒤로 비킨다.
fn request(message: u32, d: &mut APPBARDATA) -> usize {
    let host = TRAY_HOST.load(SeqCst);
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    let move_host = |after| unsafe {
        if host != 0 {
            let _ = SetWindowPos(HWND(host as *mut _), Some(after), 0, 0, 0, 0, flags);
        }
    };
    move_host(HWND_BOTTOM);
    let result = unsafe { SHAppBarMessage(message, d) };
    move_host(HWND_TOPMOST);
    result
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() }
}

/// 트레이를 받으려고 만든 이 앱의 같은 이름 창(tray.rs)은 건너뛴다.
pub fn main_taskbar() -> Option<HWND> {
    let mut prev = None;
    while let Ok(h) = unsafe { FindWindowExW(None, prev, w!("Shell_TrayWnd"), None) } {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        if pid != std::process::id() {
            return Some(h);
        }
        prev = Some(h);
    }
    None
}

/// 탐색기가 작업 표시줄을 만들 때까지 기다린다. 탐색기를 쓰지 않는 PC도 있어 `limit`까지만 기다린다.
pub fn wait(limit: Duration) {
    let start = Instant::now();
    while main_taskbar().is_none() && start.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn taskbars() -> Vec<HWND> {
    let mut found: Vec<HWND> = main_taskbar().into_iter().collect();
    let mut prev = None;
    while let Ok(h) = unsafe { FindWindowExW(None, prev, w!("Shell_SecondaryTrayWnd"), None) } {
        found.push(h);
        prev = Some(h);
    }
    found
}

fn show(visible: bool) {
    for h in taskbars() {
        unsafe {
            if IsWindowVisible(h).as_bool() != visible {
                let _ = ShowWindow(h, if visible { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }
}

fn set_state(state: u32) {
    let mut d = data(main_taskbar().unwrap_or_default());
    d.lParam = LPARAM(state as isize);
    request(ABM_SETSTATE, &mut d);
}

/// 원래 상태를 파일에 남긴 뒤 숨긴다. 여러 번 불러도 처음 상태를 덮어쓰지 않는다.
pub fn hide() {
    if !state_file().exists() {
        let state = request(ABM_GETSTATE, &mut data(HWND::default())) as u32;
        // 복구 정보를 남기지 못하면 숨기지 않는다.
        if fs::write(state_file(), state.to_string()).is_err() {
            return;
        }
        set_state(ABS_AUTOHIDE);
    }
    show(false);
}

/// 탐색기가 다시 시작된 경우처럼 자동 숨김부터 다시 걸어야 할 때 쓴다.
pub fn rehide() {
    set_state(ABS_AUTOHIDE);
    show(false);
}

/// 탐색기가 저장해 두고 로그인할 때 읽는 값에서 자동 숨김만 바꾼 것. 모르는 형식이면 None.
fn with_autohide(saved: &[u8], on: bool) -> Option<Vec<u8>> {
    let mut bytes = saved.to_vec();
    if bytes.len() < 12 || bytes[..4] != (saved.len() as u32).to_le_bytes() {
        return None;
    }
    bytes[8] = bytes[8] & !(ABS_AUTOHIDE as u8) | on as u8;
    Some(bytes)
}

/// `ABM_SETSTATE`로 바꾼 상태는 탐색기가 바로 저장하지 않으므로 다음 로그인 때 쓸 값을 직접 맞춘다.
fn save_autohide(on: bool) {
    let Ok(key) = CURRENT_USER.open(STUCK_KEY).and_then(|_| CURRENT_USER.create(STUCK_KEY)) else { return };
    let Ok(saved) = key.get_value("Settings") else { return };
    if let Some(bytes) = with_autohide(&saved, on).filter(|b| b[..] != saved[..]) {
        let _ = key.set_bytes("Settings", Type::Bytes, &bytes);
    }
}

/// 앱이 끝날 때 부른다. 컴퓨터를 끄는 중이고 다음 로그인 때 다시 켜질 거라면 자동 숨김과 상태 파일을 남긴다.
/// 그래야 부팅한 뒤 이 앱이 켜지기 전까지 Windows 작업 표시줄이 보이지 않는다. 앱이 켜지지 못해도 화면 끝에
/// 커서를 대면 나오므로 쓸 수 있다.
pub fn leave() {
    let ending = unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0;
    if ending && state_file().exists() && logon::enabled() {
        save_autohide(true);
        return show(true);
    }
    restore();
}

/// 숨긴 적이 있을 때만 원래 상태로 되돌린다.
pub fn restore() {
    let Ok(saved) = fs::read_to_string(state_file()) else { return };
    show(true);
    let state = saved.trim().parse().unwrap_or(0);
    set_state(state);
    save_autohide(state & ABS_AUTOHIDE != 0);
    let _ = fs::remove_file(state_file());
}

/// 다른 막대를 피해 화면 가장자리에서 `height`만큼 쓸 수 있는 자리
fn slot(hwnd: HWND, monitor: RECT, height: i32, top: bool) -> APPBARDATA {
    let mut d = data(hwnd);
    d.uEdge = if top { ABE_TOP } else { ABE_BOTTOM };
    d.rc = monitor;
    if top {
        d.rc.bottom = d.rc.top + height;
    } else {
        d.rc.top = d.rc.bottom - height;
    }
    request(ABM_QUERYPOS, &mut d);
    if top {
        d.rc.bottom = d.rc.top + height;
    } else {
        d.rc.top = d.rc.bottom - height;
    }
    d
}

/// 화면 가장자리를 `height`만큼 확보하고 실제로 배정된 영역을 돌려준다.
pub fn reserve(hwnd: HWND, monitor: RECT, height: i32, top: bool) -> RECT {
    request(ABM_NEW, &mut data(hwnd));
    let mut d = slot(hwnd, monitor, height, top);
    request(ABM_SETPOS, &mut d);
    d.rc
}

/// 확보한 뒤에 다른 막대가 사라지거나 생겨 자리가 달라졌는지
pub fn shifted(hwnd: HWND, monitor: RECT, height: i32, top: bool, now: RECT) -> bool {
    slot(hwnd, monitor, height, top).rc != now
}

pub fn release(hwnd: HWND) {
    request(ABM_REMOVE, &mut data(hwnd));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_autohide_changes_in_the_saved_value() {
        let mut saved = vec![7u8; 48];
        saved[..12].copy_from_slice(&[48, 0, 0, 0, 0xfe, 0xff, 0xff, 0xff, 2, 0, 0, 0]);
        let on = with_autohide(&saved, true).unwrap();
        assert_eq!(on[8], 3);
        assert_eq!(with_autohide(&on, false).unwrap(), saved);
        assert!(with_autohide(&saved[..40], true).is_none() && with_autohide(&[], true).is_none());
    }
    /// 이 PC의 탐색기 저장값을 바꿨다가 그대로 되돌린다.
    #[test]
    #[ignore]
    fn real_saved_value_round_trips() {
        let read = || CURRENT_USER.open(STUCK_KEY).unwrap().get_value("Settings").unwrap().to_vec();
        let before = read();
        save_autohide(true);
        let on = read();
        save_autohide(before[8] & 1 == 1);
        assert_eq!((on[8] & 1, read()), (1, before));
    }
}
