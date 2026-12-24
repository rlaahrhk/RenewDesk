//! Windows 작업 표시줄 숨김·복구와 화면 가장자리 자리 확보(AppBar).
use crate::settings;
use std::{fs, path::PathBuf};
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn state_file() -> PathBuf {
    settings::dir().join("taskbar.state")
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() }
}

pub fn main_taskbar() -> Option<HWND> {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok() }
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
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut d) };
}

/// 원래 상태를 파일에 남긴 뒤 숨긴다. 여러 번 불러도 처음 상태를 덮어쓰지 않는다.
pub fn hide() {
    if !state_file().exists() {
        let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data(HWND::default())) } as u32;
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

/// 화면 가장자리를 `height`만큼 확보하고 실제로 배정된 영역을 돌려준다.
pub fn reserve(hwnd: HWND, monitor: RECT, height: i32, top: bool) -> RECT {
    let mut d = data(hwnd);
    unsafe {
        SHAppBarMessage(ABM_NEW, &mut d);
        d.uEdge = if top { ABE_TOP } else { ABE_BOTTOM };
        d.rc = monitor;
        if top {
            d.rc.bottom = d.rc.top + height;
        } else {
            d.rc.top = d.rc.bottom - height;
        }
        SHAppBarMessage(ABM_QUERYPOS, &mut d);
        if top {
            d.rc.bottom = d.rc.top + height;
        } else {
            d.rc.top = d.rc.bottom - height;
        }
        SHAppBarMessage(ABM_SETPOS, &mut d);
    }
    d.rc
}

pub fn release(hwnd: HWND) {
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(hwnd)) };
}
