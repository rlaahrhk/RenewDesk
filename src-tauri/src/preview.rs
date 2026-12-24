//! 앱 아이콘에 커서를 올리면 뜨는 창 미리보기: 창 그림, 고른 창만 잠깐 비추기.
use crate::image;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use windows::core::{s, w, PCSTR};
use windows::Win32::Foundation::{HWND, RECT};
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
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    /// 지금 쓰는 창을 1초 동안 비춘다.
    #[test]
    #[ignore]
    fn real_peek() {
        let front = unsafe { GetForegroundWindow() };
        assert!(live_preview(true, front, HWND::default()));
        std::thread::sleep(std::time::Duration::from_secs(1));
        assert!(live_preview(false, HWND::default(), HWND::default()));
    }
}
