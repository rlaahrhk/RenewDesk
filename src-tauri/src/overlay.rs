//! 바 창의 위치, 클릭 통과, 전체 화면 감지, 작업 표시줄 감시.
use crate::{apps, glass, image, settings, switcher, system, taskbar, timer};
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// 화면 가장자리에 확보하는 높이와 패널까지 담는 창 높이(논리 픽셀). ui/style.css와 맞춘다.
const BAR_HEIGHT: i32 = 48;
const WINDOW_HEIGHT: i32 = 720;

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
/// 바가 확보한 자리
static BAR: Mutex<RECT> = Mutex::new(RECT { left: 0, top: 0, right: 0, bottom: 0 });
static PEEK: Mutex<Option<Instant>> = Mutex::new(None);
/// 검색 중에는 키보드 입력을 받고 전체 화면 위에도 보인다.
static TYPING: AtomicBool = AtomicBool::new(false);
/// 위젯을 편집하는 동안에는 창이 화면 전체를 덮는다.
static EDITING: AtomicBool = AtomicBool::new(false);
static BEFORE: AtomicIsize = AtomicIsize::new(0);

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

pub fn start_typing(app: &AppHandle) {
    let Some(window) = app.get_webview_window("bar") else { return };
    let Ok(hwnd) = window.hwnd() else { return };
    let me = HWND(hwnd.0);
    if !TYPING.swap(true, SeqCst) {
        BEFORE.store(unsafe { GetForegroundWindow() }.0 as isize, SeqCst);
    }
    set_style(me, WS_EX_NOACTIVATE, false);
    unsafe {
        let _ = ShowWindow(me, SW_SHOWNOACTIVATE);
    }
    apps::switch_to(hwnd.0 as isize);
    // 창 다음에 웹 화면까지 옮겨야 글자를 받는다. 창 라이브러리의 set_focus는 직접 띄운 창을 무시한다.
    let webview: &tauri::Webview = window.as_ref();
    let _ = webview.set_focus();
}

/// `restore`면 검색 전에 쓰던 창으로 돌아간다.
pub fn stop_typing(app: &AppHandle, restore: bool) {
    if !TYPING.swap(false, SeqCst) {
        return;
    }
    if let Some(hwnd) = app.get_webview_window("bar").and_then(|w| w.hwnd().ok()) {
        set_style(HWND(hwnd.0), WS_EX_NOACTIVATE, true);
    }
    if restore {
        apps::switch_to(BEFORE.load(SeqCst));
    }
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
    let scale = unsafe { GetDpiForWindow(me) }.max(96) as i32;
    let top = settings::get().position == "top";
    let bar = taskbar::reserve(me, screen, BAR_HEIGHT * scale / 96, top);
    *BAR.lock().unwrap() = bar;
    fit(me, screen, bar);
}

/// 바가 놓인 가장자리는 그대로 두고 창 높이만 맞춘다.
fn fit(me: HWND, screen: RECT, bar: RECT) {
    let top = settings::get().position == "top";
    unsafe {
        let full = if top { screen.bottom - bar.top } else { bar.bottom - screen.top };
        let scale = GetDpiForWindow(me).max(96) as i32;
        let h = if EDITING.load(SeqCst) { full } else { WINDOW_HEIGHT * scale / 96 };
        let y = if top { bar.top } else { bar.bottom - h };
        let _ = SetWindowPos(me, Some(HWND_TOPMOST), screen.left, y, screen.right - screen.left, h, SWP_NOACTIVATE);
    }
}

pub fn set_editing(app: &AppHandle, on: bool) {
    EDITING.store(on, SeqCst);
    if let Some(hwnd) = app.get_webview_window("bar").and_then(|w| w.hwnd().ok()) {
        let bar = *BAR.lock().unwrap();
        fit(HWND(hwnd.0), monitor(), bar);
    }
}

fn set_style(me: HWND, style: WINDOW_EX_STYLE, on: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(me, GWL_EXSTYLE);
        let bit = style.0 as isize;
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
            timer::tick(&app);
            if slow.elapsed() >= Duration::from_millis(300) || ((switcher::is_open() || TYPING.load(SeqCst)) && !shown) {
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
                let wanted = switcher::is_open() || TYPING.load(SeqCst) || timer::is_ringing();
                let show = wanted || (!peeking && !(settings::get().hide_on_fullscreen && fullscreen(me, screen)));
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
                    set_style(me, WS_EX_TRANSPARENT, !over);
                }
                let down = [VK_LBUTTON, VK_RBUTTON, VK_ESCAPE].iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0);
                let escape = GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0;
                if down && !was_down && (!over || escape) {
                    let _ = app.emit("dismiss", escape);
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
        let mut clear = glass::enabled();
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
            if glass::enabled() != clear {
                clear = !clear;
                let _ = app.emit("glass", clear);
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
