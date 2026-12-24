//! 바 창의 위치, 클릭 통과, 전체 화면 감지, 작업 표시줄 감시.
use crate::{apps, image, settings, switcher, system, taskbar};
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// 화면 가장자리에 확보하는 높이와 패널까지 담는 창 높이(논리 픽셀). ui/style.css와 맞춘다.
const BAR_HEIGHT: i32 = 48;
const WINDOW_HEIGHT: i32 = 640;

/// 마우스를 받을 영역. 바 창 기준 실제 픽셀.
#[derive(Deserialize, Clone, Copy)]
pub struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

static HITS: Mutex<Vec<Rect>> = Mutex::new(Vec::new());
static RELAYOUT: AtomicBool = AtomicBool::new(true);
static STOP: AtomicBool = AtomicBool::new(false);
static PEEK: Mutex<Option<Instant>> = Mutex::new(None);

pub fn set_hits(rects: Vec<Rect>) {
    *HITS.lock().unwrap() = rects;
}
pub fn relayout() {
    RELAYOUT.store(true, SeqCst);
}
pub fn peek() {
    *PEEK.lock().unwrap() = Some(Instant::now() + Duration::from_secs(10));
}
pub fn stop() {
    STOP.store(true, SeqCst);
}

fn inside(rects: &[Rect], x: i32, y: i32) -> bool {
    rects.iter().any(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
}

fn monitor() -> RECT {
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut info);
        info.rcMonitor
    }
}

fn fullscreen(me: HWND, screen: RECT) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() || h == me {
            return false;
        }
        let mut name = [0u16; 128];
        let n = GetClassNameW(h, &mut name) as usize;
        let class = String::from_utf16_lossy(&name[..n]);
        // 바탕화면, 시작 메뉴, 작업 보기 등 셸 창은 화면을 덮어도 전체 화면이 아니다.
        const SHELL: [&str; 6] = [
            "Progman", "WorkerW", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow",
            "ForegroundStaging", "MultitaskingViewFrame",
        ];
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        !SHELL.contains(&class.as_str())
            && r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom
    }
}

fn place(me: HWND, screen: RECT) {
    let s = settings::get();
    let top = s.position == "top";
    unsafe {
        let scale = GetDpiForWindow(me).max(96) as i32;
        let rc = taskbar::reserve(me, screen, BAR_HEIGHT * scale / 96, top);
        let h = WINDOW_HEIGHT * scale / 96;
        let y = if top { rc.top } else { rc.bottom - h };
        let _ = SetWindowPos(me, Some(HWND_TOPMOST), screen.left, y, screen.right - screen.left, h, SWP_NOACTIVATE);
    }
}

fn set_click_through(me: HWND, on: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(me, GWL_EXSTYLE);
        let bit = WS_EX_TRANSPARENT.0 as isize;
        SetWindowLongPtrW(me, GWL_EXSTYLE, if on { ex | bit } else { ex & !bit });
    }
}

pub fn send_tint(app: &AppHandle) {
    let top = settings::get().position == "top";
    if let Ok(p) = image::load(&image::wallpaper_path(), 256, windows::Win32::UI::Shell::SIIGBF_BIGGERSIZEOK) {
        let _ = app.emit("tint", image::edge_colors(&p, 16, top));
    }
}

/// 바 창을 준비하고 감시 스레드를 시작한다.
pub fn start(app: AppHandle, hwnd: isize) {
    std::thread::spawn(move || {
        let me = HWND(hwnd as *mut _);
        unsafe {
            let ex = GetWindowLongPtrW(me, GWL_EXSTYLE) as u32;
            let ex = (ex | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_LAYERED.0) & !WS_EX_APPWINDOW.0;
            SetWindowLongPtrW(me, GWL_EXSTYLE, ex as isize);
            let _ = SetLayeredWindowAttributes(me, COLORREF(0), 255, LWA_ALPHA);
        }
        let (mut through, mut was_down, mut shown) = (None, false, false);
        let mut screen = RECT::default();
        let mut tray = None;
        let mut slow = Instant::now() - Duration::from_secs(1);
        while !STOP.load(SeqCst) {
            switcher::close_if_alt_released();
            if slow.elapsed() >= Duration::from_millis(300) || (switcher::is_open() && !shown) {
                slow = Instant::now();
                let peeking = PEEK.lock().unwrap().is_some_and(|t| Instant::now() < t);
                let replace = settings::get().replace_taskbar && !peeking;
                let (now_screen, now_tray) = (monitor(), taskbar::main_taskbar());
                if replace {
                    taskbar::hide();
                } else {
                    taskbar::restore();
                }
                if now_tray != tray {
                    // 탐색기가 다시 시작되면 숨김 상태와 자리 확보가 모두 사라진다.
                    if tray.is_some() && replace && now_tray.is_some() {
                        taskbar::rehide();
                    }
                    tray = now_tray;
                    relayout();
                }
                if now_screen != screen {
                    screen = now_screen;
                    relayout();
                }
                if RELAYOUT.swap(false, SeqCst) {
                    taskbar::release(me);
                    place(me, screen);
                }
                let show = switcher::is_open() || (!peeking && !fullscreen(me, screen));
                if show != shown {
                    shown = show;
                    unsafe {
                        let _ = ShowWindow(me, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
                    }
                }
            }
            unsafe {
                let (mut p, mut r) = (POINT::default(), RECT::default());
                let _ = GetCursorPos(&mut p);
                let _ = GetWindowRect(me, &mut r);
                let over = shown && inside(&HITS.lock().unwrap(), p.x - r.left, p.y - r.top);
                if through != Some(!over) {
                    through = Some(!over);
                    set_click_through(me, !over);
                }
                let down = [VK_LBUTTON, VK_RBUTTON, VK_ESCAPE].iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0);
                let escape = GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0;
                if down && !was_down && (!over || escape) {
                    let _ = app.emit("dismiss", ());
                }
                was_down = down;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    });
}

/// 앱 목록, 강조색, 배경 변경을 지켜보다가 바뀔 때만 화면에 알린다.
pub fn watch_apps(app: AppHandle) {
    std::thread::spawn(move || {
        system::com();
        let mut last = Vec::new();
        let mut wallpaper = (String::new(), None);
        let mut accent = None;
        while !STOP.load(SeqCst) {
            let now = apps::refresh();
            if now != last {
                let _ = app.emit("apps", &now);
                last = now;
            }
            let color = system::accent();
            if color != accent {
                let _ = app.emit("accent", &color);
                accent = color;
            }
            let path = image::wallpaper_path();
            let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            if (&path, modified) != (&wallpaper.0, wallpaper.1) {
                wallpaper = (path, modified);
                send_tint(&app);
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_test_excludes_far_edges() {
        let r = [Rect { x: 10, y: 10, w: 5, h: 5 }];
        assert!(inside(&r, 10, 14));
        assert!(!inside(&r, 15, 10));
        assert!(!inside(&[], 0, 0));
    }
}
