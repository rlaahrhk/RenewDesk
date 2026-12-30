//! 모니터마다 하나씩 두는 바 창의 위치, 클릭 통과, 전체 화면 감지, 작업 표시줄 감시.
use crate::{apps, glass, image, preview, settings, switcher, system, taskbar, timer, tray};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WebviewWindowBuilder};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::core::BOOL;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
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

/// 바 창 → 마우스를 받을 영역
static HITS: Mutex<Option<HashMap<isize, Vec<Rect>>>> = Mutex::new(None);
/// 지금 있는 바 창. 첫 번째가 주 모니터의 바다.
static BARS: Mutex<Vec<isize>> = Mutex::new(Vec::new());
static RELAYOUT: AtomicBool = AtomicBool::new(true);
static STOP: AtomicBool = AtomicBool::new(false);
static PEEK: Mutex<Option<Instant>> = Mutex::new(None);
/// 검색 중이거나 시작 화면이 열려 있어 키보드 입력을 받는 바 창. 전체 화면 위에도 보인다. 없으면 0.
static TYPING: AtomicIsize = AtomicIsize::new(0);
static BEFORE: AtomicIsize = AtomicIsize::new(0);

fn handle(window: &WebviewWindow) -> Option<HWND> {
    window.hwnd().ok().map(|h| HWND(h.0))
}
/// 주 모니터의 바 창
pub fn main_bar(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("bar")
}
fn ours(hwnd: HWND) -> bool {
    BARS.lock().unwrap().contains(&(hwnd.0 as isize))
}

pub fn set_hits(window: &WebviewWindow, rects: Vec<Rect>) {
    if let Some(me) = handle(window) {
        HITS.lock().unwrap().get_or_insert_default().insert(me.0 as isize, rects);
    }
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
pub fn stopped() -> bool {
    STOP.load(SeqCst)
}

/// 바들이 확보한 화면 가장자리를 모두 돌려준다.
pub fn release() {
    for bar in BARS.lock().unwrap().iter() {
        taskbar::release(HWND(*bar as *mut _));
    }
}

pub fn start_typing(window: &WebviewWindow) {
    let Some(me) = handle(window) else { return };
    let before = TYPING.swap(me.0 as isize, SeqCst);
    if before == 0 {
        // 검색과 시작 화면을 바로 오갈 때는 이 창이 앞에 있으므로 처음에 쓰던 창을 그대로 기억한다.
        let now = unsafe { GetForegroundWindow() };
        if !ours(now) {
            BEFORE.store(now.0 as isize, SeqCst);
        }
    } else if before != me.0 as isize {
        set_style(HWND(before as *mut _), WS_EX_NOACTIVATE, true);
    }
    set_style(me, WS_EX_NOACTIVATE, false);
    unsafe {
        let _ = ShowWindow(me, SW_SHOWNOACTIVATE);
        // 게임도 항상 위 창일 수 있으므로 그중에서도 맨 앞으로 올린다.
        let _ = SetWindowPos(me, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    apps::switch_to(me.0 as isize);
    // 창 다음에 웹 화면까지 옮겨야 글자를 받는다. 창 라이브러리의 set_focus는 직접 띄운 창을 무시한다.
    let webview: &tauri::Webview = window.as_ref();
    let _ = webview.set_focus();
}

/// 전체 화면을 쓰는 중이면 바 창을 그 앞으로 가져온다. 화면을 독차지하는 게임은 앞자리를 내줘야만 다른 창이 보인다.
/// 가져왔으면 true이고, 끝날 때 `stop_typing`으로 돌려놓아야 한다.
pub fn over_fullscreen(app: &AppHandle) -> bool {
    let Some(window) = main_bar(app) else { return false };
    let alone = unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN);
    if TYPING.load(SeqCst) != 0 || !(alone || screens().first().is_some_and(|s| fullscreen(s.area).is_some())) {
        return false;
    }
    start_typing(&window);
    true
}

/// `restore`면 검색 전에 쓰던 창으로 돌아간다. 그사이 다른 모니터의 바가 입력을 받고 있으면 그대로 둔다.
pub fn stop_typing(window: &WebviewWindow, restore: bool) {
    let Some(me) = handle(window) else { return };
    if TYPING.compare_exchange(me.0 as isize, 0, SeqCst, SeqCst).is_err() {
        return;
    }
    set_style(me, WS_EX_NOACTIVATE, true);
    if restore {
        apps::switch_to(BEFORE.load(SeqCst));
    }
}

fn inside(rects: &[Rect], x: i32, y: i32) -> bool {
    rects.iter().any(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h)
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Screen {
    area: RECT,
    dpi: i32,
}

/// 연결된 모니터. 주 모니터가 맨 앞이다.
fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(m: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        let list = &mut *(list.0 as *mut Vec<(bool, Screen)>);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(m, &mut info).as_bool() {
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            // 1 = MONITORINFOF_PRIMARY
            list.push((info.dwFlags & 1 != 0, Screen { area: info.rcMonitor, dpi: x.max(96) as i32 }));
        }
        true.into()
    }
    let mut found: Vec<(bool, Screen)> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut found as *mut _ as isize));
    }
    found.sort_by_key(|(main, s)| (!main, s.area.left, s.area.top));
    let mut list: Vec<Screen> = found.into_iter().map(|(_, s)| s).collect();
    list.extend(fake_screen());
    list
}
/// 모니터가 한 대뿐인 컴퓨터에서 시험할 때 쓰는 가상 화면: RENEWDESK_FAKE_SCREEN=왼쪽,위,오른쪽,아래
fn fake_screen() -> Option<Screen> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let v: Vec<i32> = std::env::var("RENEWDESK_FAKE_SCREEN").ok()?.split(',').filter_map(|n| n.trim().parse().ok()).collect();
    let [left, top, right, bottom] = v[..] else { return None };
    Some(Screen { area: RECT { left, top, right, bottom }, dpi: 96 })
}

fn covers(h: HWND, screen: RECT) -> bool {
    let mut r = RECT::default();
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    r.left <= screen.left && r.top <= screen.top && r.right >= screen.right && r.bottom >= screen.bottom
}

/// 이 화면을 가득 채운 앞 창
fn fullscreen(screen: RECT) -> Option<HWND> {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() || ours(h) {
            return None;
        }
        let mut name = [0u16; 128];
        let n = GetClassNameW(h, &mut name) as usize;
        let class = String::from_utf16_lossy(&name[..n]);
        // 바탕화면, 시작 메뉴, 작업 보기 등 셸 창은 화면을 덮어도 전체 화면이 아니다.
        const SHELL: [&str; 6] = [
            "Progman", "WorkerW", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow",
            "ForegroundStaging", "MultitaskingViewFrame",
        ];
        // 자리를 확보하기 전에는 최대화한 창도 화면을 다 덮는다. 제목 표시줄이 있으면 전체 화면이 아니다.
        let maximized = IsZoomed(h).as_bool() && GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        (!SHELL.contains(&class.as_str()) && !maximized && covers(h, screen)).then_some(h)
    }
}

/// 다른 모니터의 창을 쓰는 동안에도, 이 화면을 채우고 있던 창이 그대로 있으면 계속 전체 화면으로 본다.
fn still_covered(screen: RECT, before: Option<isize>) -> Option<isize> {
    if let Some(h) = fullscreen(screen) {
        return Some(h.0 as isize);
    }
    let old = HWND(before? as *mut _);
    unsafe {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY), &mut info);
        (info.rcMonitor != screen && IsWindowVisible(old).as_bool() && !IsIconic(old).as_bool() && covers(old, screen)).then_some(old.0 as isize)
    }
}

/// 창이 있어야 할 자리. 검색을 팝업으로 띄우면 화면 위쪽까지 닿도록 키운다.
fn frame(screen: Screen, edge: RECT, top: bool, popup: bool) -> RECT {
    let Screen { area, dpi } = screen;
    let mut h = WINDOW_HEIGHT * dpi / 96;
    if popup {
        h = h.max((area.bottom - area.top) * 3 / 4);
    }
    let y = if top { edge.top } else { edge.bottom - h };
    RECT { left: area.left, top: y, right: area.right, bottom: y + h }
}

/// 모니터 하나를 맡은 바 창
struct Bar {
    window: WebviewWindow,
    me: HWND,
    screen: Screen,
    /// 화면 가장자리에 확보한 자리
    edge: RECT,
    through: Option<bool>,
    shown: bool,
    full: Option<isize>,
}

impl Bar {
    fn new(window: WebviewWindow, screen: Screen) -> Option<Self> {
        let me = handle(&window)?;
        unsafe {
            let ex = GetWindowLongPtrW(me, GWL_EXSTYLE) as u32;
            let ex = (ex | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_LAYERED.0) & !WS_EX_APPWINDOW.0;
            SetWindowLongPtrW(me, GWL_EXSTYLE, ex as isize);
            let _ = SetLayeredWindowAttributes(me, COLORREF(0), 255, LWA_ALPHA);
        }
        preview::stay(me);
        BARS.lock().unwrap().push(me.0 as isize);
        Some(Self { window, me, screen, edge: RECT::default(), through: None, shown: false, full: None })
    }

    fn place(&mut self) {
        let top = settings::get().position == "top";
        let Screen { area, dpi } = self.screen;
        // 가상 화면의 자리를 잡으면 진짜 화면의 창들이 밀려난다.
        let rc = if fake_screen() == Some(self.screen) { area } else { taskbar::reserve(self.me, area, BAR_HEIGHT * dpi / 96, top) };
        self.edge = rc;
        self.settle();
    }

    /// 숨기는 중이던 작업 표시줄을 피해 잡은 자리라면, 작업 표시줄이 사라진 뒤 다시 잡아야 한다.
    fn shifted(&self) -> bool {
        let Screen { area, dpi } = self.screen;
        fake_screen() != Some(self.screen) && taskbar::shifted(self.me, area, BAR_HEIGHT * dpi / 96, settings::get().position == "top", self.edge)
    }

    /// 탐색기가 작업 표시줄을 숨기거나 모니터를 다시 정리하면서 확보한 자리를 지웠는지
    fn lost(&self) -> bool {
        let work = unsafe {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromRect(&self.screen.area, MONITOR_DEFAULTTOPRIMARY), &mut info);
            info.rcWork
        };
        let free = if settings::get().position == "top" { work.top >= self.edge.bottom } else { work.bottom <= self.edge.top };
        fake_screen() != Some(self.screen) && !free
    }

    /// 배율이 다른 모니터로 옮기면 창 크기가 저절로 바뀌므로, 어긋나 있으면 다시 맞춘다.
    fn settle(&self) {
        // 아직 자리를 확보하지 않았다.
        if self.edge == RECT::default() {
            return;
        }
        let s = settings::get();
        let popup = s.ui.get("search_style").is_some_and(|v| v == "popup");
        let (mut r, w) = (RECT::default(), frame(self.screen, self.edge, s.position == "top", popup));
        unsafe {
            let _ = GetWindowRect(self.me, &mut r);
            if r != w {
                let _ = SetWindowPos(self.me, Some(HWND_TOPMOST), w.left, w.top, w.right - w.left, w.bottom - w.top, SWP_NOACTIVATE);
            }
        }
    }

    fn close(self, app: &AppHandle) {
        let id = self.me.0 as isize;
        BARS.lock().unwrap().retain(|b| *b != id);
        HITS.lock().unwrap().get_or_insert_default().remove(&id);
        let _ = TYPING.compare_exchange(id, 0, SeqCst, SeqCst);
        taskbar::release(self.me);
        let _ = app.run_on_main_thread(move || {
            glass::stop(id);
            let _ = self.window.destroy();
        });
    }
}

/// 서브모니터의 바. 화면은 같은 것을 쓰고 이름("bar-2" 등)으로 구분한다.
fn open_bar(app: &AppHandle, screen: Screen, number: usize) -> Option<Bar> {
    let mut config = app.config().app.windows.first()?.clone();
    config.label = format!("bar-{number}");
    let window = WebviewWindowBuilder::from_config(app, &config).and_then(|b| b.build()).inspect_err(|e| eprintln!("서브모니터의 바를 만들지 못했습니다: {e}")).ok()?;
    let bar = Bar::new(window, screen)?;
    let id = bar.me.0 as isize;
    let _ = app.run_on_main_thread(move || glass::start(HWND(id as *mut _)));
    Some(bar)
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

/// 바를 지키는 스레드가 죽으면 작업 표시줄이 숨은 채 바만 굳는다. 차라리 끝내서 복구 프로세스가 되돌리게 한다.
struct ExitOnPanic;
impl Drop for ExitOnPanic {
    fn drop(&mut self) {
        if std::thread::panicking() {
            std::process::exit(1);
        }
    }
}

/// 바 창을 준비하고 감시 스레드를 시작한다.
pub fn start(app: AppHandle, window: WebviewWindow) {
    std::thread::spawn(move || {
        let _guard = ExitOnPanic;
        // 로그인할 때 모니터가 꺼져 있거나 아직 잡히지 않았으면 켜질 때까지 기다린다.
        let screen = loop {
            match screens().first() {
                Some(s) => break *s,
                None if STOP.load(SeqCst) => return,
                None => std::thread::sleep(Duration::from_millis(500)),
            }
        };
        let Some(main) = Bar::new(window, screen) else { return };
        let (mut bars, mut number) = (vec![main], 1);
        let mut was_down = false;
        let mut explorer = None;
        // 모니터를 켜고 끌 때는 목록이 잠깐 출렁이므로, 1초 동안 그대로일 때만 바를 만들거나 없앤다.
        let mut seen: (Vec<Screen>, Instant) = (Vec::new(), Instant::now());
        let mut slow = Instant::now() - Duration::from_secs(1);
        let (mut placed, mut checked) = (Instant::now(), Instant::now());
        while !STOP.load(SeqCst) {
            switcher::close_if_alt_released();
            timer::tick(&app);
            let typing = TYPING.load(SeqCst);
            let urgent = |i: usize, b: &Bar| typing == b.me.0 as isize || (i == 0 && switcher::is_open());
            if slow.elapsed() >= Duration::from_millis(300) || bars.iter().enumerate().any(|(i, b)| !b.shown && urgent(i, b)) {
                slow = Instant::now();
                let s = settings::get();
                let peeking = PEEK.lock().unwrap().is_some_and(|t| Instant::now() < t);
                let replace = s.replace_taskbar && !peeking;
                let now_tray = taskbar::main_taskbar();
                if replace {
                    taskbar::hide();
                } else {
                    taskbar::restore();
                }
                if now_tray != explorer {
                    // 탐색기가 다시 시작되면 숨김 상태와 자리 확보가 모두 사라진다. 처음 켤 때도 지난번에
                    // 강제로 끝나 상태 파일만 남았을 수 있으므로 자동 숨김을 다시 건다.
                    if replace && now_tray.is_some() {
                        taskbar::rehide();
                    }
                    // 새 탐색기가 뜰 때 앱들이 다시 등록한 것 중 놓친 것까지 받는다.
                    if now_tray.is_some() {
                        tray::announce();
                    }
                    explorer = now_tray;
                    relayout();
                }
                let mut now = screens();
                if !s.all_monitors {
                    now.truncate(1);
                }
                if now != seen.0 {
                    seen = (now.clone(), Instant::now());
                }
                if !now.is_empty() && now.len() != bars.len() && seen.1.elapsed() >= Duration::from_secs(1) {
                    while bars.len() > now.len() {
                        bars.pop().unwrap().close(&app);
                    }
                    while let Some(screen) = now.get(bars.len()) {
                        number += 1;
                        let Some(bar) = open_bar(&app, *screen, number) else {
                            // 만들지 못하면 1초 뒤에 다시 해 본다.
                            seen.1 = Instant::now();
                            break;
                        };
                        bars.push(bar);
                    }
                    relayout();
                }
                for (bar, screen) in bars.iter_mut().zip(&now) {
                    if bar.screen != *screen {
                        bar.screen = *screen;
                        relayout();
                    }
                }
                // 자리 확보는 앱들이 트레이 아이콘을 다시 등록하는 몇 초를 피한다(tray.rs).
                let quiet = !tray::gathering();
                if quiet && checked.elapsed() >= Duration::from_secs(1) {
                    checked = Instant::now();
                    let settling = placed.elapsed() < Duration::from_secs(10);
                    for bar in bars.iter_mut().filter(|b| b.lost() || (settling && b.shifted())) {
                        taskbar::release(bar.me);
                        bar.place();
                    }
                }
                if quiet && RELAYOUT.swap(false, SeqCst) {
                    release();
                    bars.iter_mut().for_each(Bar::place);
                    (placed, checked) = (Instant::now(), Instant::now());
                }
                for (i, bar) in bars.iter_mut().enumerate() {
                    bar.settle();
                    bar.full = still_covered(bar.screen.area, bar.full);
                    let wanted = urgent(i, bar) || (i == 0 && timer::is_ringing());
                    let show = wanted || (!peeking && !(s.hide_on_fullscreen && bar.full.is_some()));
                    if show != bar.shown {
                        bar.shown = show;
                        unsafe {
                            let _ = ShowWindow(bar.me, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
                        }
                    }
                }
            }
            unsafe {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let down = [VK_LBUTTON, VK_RBUTTON, VK_ESCAPE].iter().any(|k| GetAsyncKeyState(k.0 as i32) < 0);
                let escape = GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0;
                for bar in &mut bars {
                    let mut r = RECT::default();
                    let _ = GetWindowRect(bar.me, &mut r);
                    let over = bar.shown && HITS.lock().unwrap().as_ref().and_then(|h| h.get(&(bar.me.0 as isize))).is_some_and(|h| inside(h, p.x - r.left, p.y - r.top));
                    if bar.through != Some(!over) {
                        bar.through = Some(!over);
                        set_style(bar.me, WS_EX_TRANSPARENT, !over);
                    }
                    if down && !was_down && (!over || escape) {
                        let _ = app.emit_to(bar.window.label(), "dismiss", escape);
                    }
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
            system::keep_night();
            let color = crate::accent::accent();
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
    fn main_screen_comes_first() {
        let s = screens();
        assert!(s.is_empty() || (s[0].area.left, s[0].area.top) == (0, 0));
    }
    #[test]
    fn window_grows_only_for_the_popup_search() {
        let r = |top, bottom| RECT { left: 0, top, right: 1920, bottom };
        let fhd = Screen { area: r(0, 1080), dpi: 96 };
        assert_eq!(frame(fhd, r(1032, 1080), false, false), r(360, 1080));
        assert_eq!(frame(fhd, r(1032, 1080), false, true), r(270, 1080));
        assert_eq!(frame(fhd, r(0, 48), true, true), r(0, 810));
        // 배율이 높으면 원래 높이가 더 크다.
        assert_eq!(frame(Screen { dpi: 144, ..fhd }, r(1008, 1080), false, true), r(0, 1080));
    }
    #[test]
    fn hit_test_excludes_far_edges() {
        let r = [Rect { x: 10, y: 10, w: 5, h: 5 }];
        assert!(inside(&r, 10, 14));
        assert!(!inside(&r, 15, 10));
        assert!(!inside(&[], 0, 0));
    }
}
