//! 앱 아이콘에 커서를 올리면 뜨는 창 미리보기: 창 그림, 고른 창만 잠깐 비추기.
use crate::image;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use windows::core::{s, w, PCSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_EXCLUDED_FROM_PEEK};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindow};

static PEEKING: AtomicBool = AtomicBool::new(false);

pub fn shot(hwnd: isize) -> Option<String> {
    let hwnd = HWND(hwnd as *mut _);
    if unsafe { IsIconic(hwnd) }.as_bool() {
        return None;
    }
    image::window(hwnd, 400, 236)
}

/// 작업 표시줄이 미리보기에 쓰는 DWM 기능(번호 113). 공개 문서가 없어 없거나 실패하면 비추지 않고 넘어간다.
fn live_preview(on: bool, target: HWND, keep: HWND) -> bool {
    type Activate = unsafe extern "system" fn(i32, HWND, HWND, u32, *const RECT) -> i32;
    const TASKBAR: u32 = 1;
    unsafe {
        let Ok(dwm) = LoadLibraryW(w!("dwmapi.dll")) else { return false };
        // 이름으로 찾은 공개 함수가 있는 정상 dwmapi인지 먼저 본다.
        if GetProcAddress(dwm, s!("DwmFlush")).is_none() {
            return false;
        }
        let Some(found) = GetProcAddress(dwm, PCSTR(113 as *const u8)) else { return false };
        let activate: Activate = std::mem::transmute(found);
        activate(on as i32, target, keep, TASKBAR, std::ptr::null()) >= 0
    }
}

/// 다른 창을 비추는 동안에도 이 창은 투명해지지 않게 한다.
pub fn stay(bar: HWND) {
    let on = 1i32;
    if let Err(e) = unsafe { DwmSetWindowAttribute(bar, DWMWA_EXCLUDED_FROM_PEEK, &on as *const i32 as _, 4) } {
        eprintln!("바를 비추기에서 빼지 못했습니다: {}", e.message());
    }
}

/// 고른 창만 보이고 나머지는 투명해진다. `bar`는 그 위에 그대로 남긴다.
pub fn peek(hwnd: isize, bar: HWND) {
    let target = HWND(hwnd as *mut _);
    if hwnd == 0 || !unsafe { IsWindow(Some(target)) }.as_bool() {
        return end();
    }
    if live_preview(true, target, bar) {
        PEEKING.store(true, SeqCst);
    }
}

pub fn end() {
    if PEEKING.swap(false, SeqCst) {
        live_preview(false, HWND::default(), HWND::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    /// 지금 쓰는 창을 1초 동안 비춘다.
    #[test]
    #[ignore]
    fn real_peek() {
        let front = unsafe { GetForegroundWindow() };
        assert!(live_preview(true, front, HWND::default()));
        std::thread::sleep(std::time::Duration::from_secs(1));
        assert!(live_preview(false, HWND::default(), HWND::default()));
    }

    /// 바처럼 항상 위에 있는 빨간 창이 비추는 동안에도 화면에 남는지 색으로 본다.
    #[test]
    #[ignore]
    fn real_bar_stays_while_peeking() {
        unsafe {
            let front = GetForegroundWindow();
            let style = WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            let bar = CreateWindowExW(style, w!("Static"), None, WS_POPUP | WS_VISIBLE, 300, 300, 200, 60, None, None, None, None).unwrap();
            let settle = |ms: u64| {
                let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
                let mut msg = MSG::default();
                while std::time::Instant::now() < until {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            };
            let red = || {
                let screen = GetDC(None);
                let color = GetPixel(screen, 400, 330).0;
                ReleaseDC(None, screen);
                println!("{color:06x}");
                color == 0x0000ff
            };
            settle(200);
            let dc = GetDC(Some(bar));
            FillRect(dc, &RECT { left: 0, top: 0, right: 200, bottom: 60 }, CreateSolidBrush(windows::Win32::Foundation::COLORREF(0x0000ff)));
            ReleaseDC(Some(bar), dc);
            settle(200);
            let before = red();
            live_preview(true, front, bar);
            settle(700);
            let without = red();
            live_preview(false, HWND::default(), HWND::default());
            settle(500);
            stay(bar);
            live_preview(true, front, bar);
            settle(700);
            let with = red();
            live_preview(false, HWND::default(), HWND::default());
            let _ = DestroyWindow(bar);
            println!("평소 {before}, 속성 없이 비추기 {without}, 속성 넣고 비추기 {with}");
            assert!(before && with);
        }
    }
}
