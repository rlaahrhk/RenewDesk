//! Windows 작업 표시줄 숨김·복구와 화면 가장자리 자리 확보(AppBar).
use crate::settings;
use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};
use std::time::{Duration, Instant};
use std::{fs, path::PathBuf};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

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

/// 숨긴 적이 있을 때만 원래 상태로 되돌린다.
pub fn restore() {
    let Ok(saved) = fs::read_to_string(state_file()) else { return };
    show(true);
    set_state(saved.trim().parse().unwrap_or(0));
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
