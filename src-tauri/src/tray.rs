//! 시스템 트레이: 앱이 작업 표시줄로 보내는 아이콘 메시지를 함께 받고 원래 작업 표시줄에도 전달한다.
use crate::{apps, image, taskbar};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// 셸이 주고받는 32비트 배치의 NOTIFYICONDATAW.
#[repr(C)]
#[derive(Clone, Copy)]
struct IconData {
    size: u32,
    hwnd: u32,
    uid: u32,
    flags: u32,
    callback: u32,
    icon: u32,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    title: [u16; 64],
    info_flags: u32,
    guid: [u32; 4],
    balloon: u32,
}

const KEEP_TOP: usize = 1;
const ANNOUNCE: usize = 2;
const GATHERED: usize = 3;
const SOON: usize = 4;
const MAGIC: u32 = 0x3475_3423;
/// 소리·네트워크·전원. 퀵패널에 이미 있어 숨긴다.
const BUILT_IN: [u32; 3] = [0x7820_ae73, 0x7820_ae74, 0x7820_ae75];

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Icon {
    id: String,
    tip: String,
    image: Option<String>,
    #[serde(skip)]
    hidden: bool,
    #[serde(skip)]
    hwnd: isize,
    #[serde(skip)]
    uid: u32,
    #[serde(skip)]
    callback: u32,
    #[serde(skip)]
    version: u32,
}

static ICONS: Mutex<Vec<Icon>> = Mutex::new(Vec::new());
static APP: OnceLock<AppHandle> = OnceLock::new();
static GATHERING: AtomicBool = AtomicBool::new(false);

/// 앱들이 아이콘을 다시 등록하는 중인지. 이때 자리 확보를 요청하면 taskbar.rs가 트레이 창을 맨 뒤로 비켜서
/// 그 순간의 등록이 탐색기로만 가고 이 앱은 놓친다.
pub fn gathering() -> bool {
    GATHERING.load(SeqCst)
}

/// 실행 중인 앱들에 아이콘을 다시 등록해 달라고 잠시 뒤에 알린다.
pub fn announce() {
    let host = taskbar::TRAY_HOST.load(SeqCst);
    if host != 0 {
        // 타이머는 창을 만든 스레드에서만 걸 수 있다.
        let _ = unsafe { PostMessageW(Some(HWND(host as *mut _)), WM_TIMER, WPARAM(SOON), LPARAM(0)) };
    }
}

fn parse(bytes: &[u8]) -> Option<(NOTIFY_ICON_MESSAGE, IconData)> {
    if bytes.len() < 8 + size_of::<IconData>() || bytes[..4] != MAGIC.to_le_bytes() {
        return None;
    }
    let message = u32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let data = unsafe { std::ptr::read_unaligned(bytes[8..].as_ptr() as *const IconData) };
    Some((NOTIFY_ICON_MESSAGE(message), data))
}

fn apply(list: &mut Vec<Icon>, message: NOTIFY_ICON_MESSAGE, d: &IconData, draw: impl Fn(u32) -> Option<String>) {
    let has = |flag: NOTIFY_ICON_DATA_FLAGS| d.flags & flag.0 != 0;
    let id = if has(NIF_GUID) { format!("{:x?}", d.guid) } else { format!("{}:{}", d.hwnd, d.uid) };
    let found = list.iter().position(|i| i.id == id);
    match message {
        NIM_ADD | NIM_MODIFY => {
            if has(NIF_GUID) && BUILT_IN.contains(&d.guid[0]) {
                return;
            }
            let index = found.unwrap_or_else(|| {
                list.push(Icon {
                    id, tip: String::new(), image: None, hidden: false, hwnd: 0, uid: 0, callback: 0, version: 0,
                });
                list.len() - 1
            });
            let icon = &mut list[index];
            // GUID로 등록한 아이콘은 창 없이 고칠 수도 있다.
            if d.hwnd != 0 {
                (icon.hwnd, icon.uid) = (d.hwnd as isize, d.uid);
            }
            if has(NIF_MESSAGE) {
                icon.callback = d.callback;
            }
            if has(NIF_ICON) {
                // 그리지 못한 그림으로 바꾸면 아이콘이 통째로 사라지므로 쓰던 그림을 둔다.
                icon.image = draw(d.icon).or(icon.image.take());
            }
            if has(NIF_TIP) {
                let end = d.tip.iter().position(|c| *c == 0).unwrap_or(d.tip.len());
                icon.tip = String::from_utf16_lossy(&d.tip[..end]);
            }
            if has(NIF_STATE) && d.state_mask & NIS_HIDDEN.0 != 0 {
                icon.hidden = d.state & NIS_HIDDEN.0 != 0;
            }
        }
        NIM_DELETE => {
            if let Some(i) = found {
                list.remove(i);
            }
        }
        NIM_SETVERSION => {
            if let Some(i) = found {
                list[i].version = d.version;
            }
        }
        _ => {}
    }
}

/// 지금 누를 수 있는 아이콘. 비정상 종료한 앱의 것은 치운다.
pub fn list() -> Vec<Icon> {
    let mut icons = ICONS.lock().unwrap();
    icons.retain(|i| unsafe { IsWindow(Some(HWND(i.hwnd as *mut _))) }.as_bool());
    let mut shown: Vec<Icon> = icons.iter().filter(|i| !i.hidden && i.callback != 0 && i.image.is_some()).cloned().collect();
    // 등록 순서는 켤 때마다 달라지므로 자리가 바뀌지 않게 정렬한다.
    shown.sort_by_key(|i| (i.hwnd, i.uid));
    shown
}

/// 앱에 보낼 (wParam, lParam). 버전 4부터 자리와 번호의 위치가 바뀐다.
fn message_params(icon: &Icon, event: u32, x: i32, y: i32) -> (usize, isize) {
    if icon.version >= NOTIFYICON_VERSION_4 {
        let at = (x as u16 as usize) | ((y as u16 as usize) << 16);
        (at, ((event & 0xffff) | (icon.uid << 16)) as isize)
    } else {
        (icon.uid as usize, event as isize)
    }
}

pub fn click(id: &str, button: &str) {
    let Some(icon) = ICONS.lock().unwrap().iter().find(|i| i.id == id).cloned() else { return };
    let events: &[u32] = match button {
        "right" => &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
        "double" => &[WM_LBUTTONDBLCLK, WM_LBUTTONUP],
        _ => &[WM_LBUTTONDOWN, WM_LBUTTONUP, NIN_SELECT],
    };
    unsafe {
        let hwnd = HWND(icon.hwnd as *mut _);
        let (mut p, mut pid) = (POINT::default(), 0);
        let _ = GetCursorPos(&mut p);
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        // 앱이 메뉴나 창을 맨 앞에 띄울 수 있게 권한을 넘긴다.
        apps::claim_foreground();
        let _ = AllowSetForegroundWindow(pid);
        for e in events {
            // 마지막 메시지는 버전 3 이상만 이해한다.
            if matches!(*e, WM_CONTEXTMENU | NIN_SELECT) && icon.version < NOTIFYICON_VERSION {
                continue;
            }
            let (wp, lp) = message_params(&icon, *e, p.x, p.y);
            let _ = SendNotifyMessageW(hwnd, icon.callback, WPARAM(wp), LPARAM(lp));
        }
    }
}

fn forward(msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let mut result = 0usize;
    // 찾는 사이에 이 앱의 창이 맨 뒤로 비키면 한 번 놓칠 수 있다.
    if let Some(real) = taskbar::main_taskbar().or_else(taskbar::main_taskbar) {
        unsafe { SendMessageTimeoutW(real, msg, wp, lp, SMTO_ABORTIFHUNG, 1000, Some(&mut result)) };
    }
    LRESULT(result as isize)
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_COPYDATA => {
            let copy = &*(lp.0 as *const COPYDATASTRUCT);
            let result = forward(msg, wp, lp);
            if copy.dwData != 1 || copy.lpData.is_null() {
                return result;
            }
            let bytes = std::slice::from_raw_parts(copy.lpData as *const u8, copy.cbData as usize);
            let Some((message, data)) = parse(bytes) else { return result };
            let before = list();
            apply(&mut ICONS.lock().unwrap(), message, &data, |h| image::from_icon(HICON(h as usize as *mut _)));
            let after = list();
            if before != after {
                if let Some(app) = APP.get() {
                    let _ = app.emit("tray", after);
                }
            }
            LRESULT(1)
        }
        // 다른 프로그램이 작업 표시줄에 직접 보내는 명령. 0xC000부터는 방송이라 이미 도착한다.
        WM_COMMAND | WM_USER..=0xBFFF => forward(msg, wp, lp),
        WM_TIMER if wp.0 == SOON => {
            SetTimer(Some(hwnd), ANNOUNCE, 1500, None);
            LRESULT(0)
        }
        WM_TIMER if wp.0 == ANNOUNCE && !GATHERING.swap(true, SeqCst) => {
            // 자리 확보를 먼저 멈추고, 이미 시작한 것이 끝날 틈을 준 뒤에 알린다.
            SetTimer(Some(hwnd), ANNOUNCE, 500, None);
            LRESULT(0)
        }
        WM_TIMER if wp.0 == ANNOUNCE => {
            let _ = KillTimer(Some(hwnd), ANNOUNCE);
            SetTimer(Some(hwnd), GATHERED, 3000, None);
            let created = RegisterWindowMessageW(w!("TaskbarCreated"));
            let _ = SendNotifyMessageW(HWND_BROADCAST, created, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        WM_TIMER if wp.0 == GATHERED => {
            let _ = KillTimer(Some(hwnd), GATHERED);
            GATHERING.store(false, SeqCst);
            LRESULT(0)
        }
        WM_TIMER => {
            // FindWindow가 이 창을 먼저 찾도록 맨 위를 지킨다.
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    std::thread::spawn(|| unsafe {
        let Ok(module) = GetModuleHandleW(None) else { return };
        let class = w!("Shell_TrayWnd");
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        let style = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let Ok(hwnd) =
            CreateWindowExW(style, class, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(module.into()), None)
        else {
            return;
        };
        taskbar::TRAY_HOST.store(hwnd.0 as isize, SeqCst);
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, None);
        SetTimer(Some(hwnd), KEEP_TOP, 200, None);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        // 시작할 때의 작업 표시줄 숨김·자리 확보가 끝난 뒤 알려야 등록 신호를 놓치지 않는다.
        announce();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn data(flags: NOTIFY_ICON_DATA_FLAGS) -> IconData {
        let mut d: IconData = unsafe { std::mem::zeroed() };
        (d.hwnd, d.uid, d.flags, d.callback) = (7, 3, flags.0, 0x500);
        d.tip[..2].copy_from_slice(&[b'h' as u16, b'i' as u16]);
        d
    }
    fn draw(_: u32) -> Option<String> {
        Some("png".into())
    }
    #[test]
    fn layout_matches_shell() {
        assert_eq!(size_of::<IconData>(), 956);
        assert!(parse(&[0; 2000]).is_none(), "표식이 없으면 무시한다");
        assert!(parse(&MAGIC.to_le_bytes()).is_none(), "짧은 메시지는 읽지 않는다");
    }
    #[test]
    fn add_modify_version_delete() {
        let mut l = Vec::new();
        apply(&mut l, NIM_ADD, &data(NIF_MESSAGE | NIF_ICON | NIF_TIP), draw);
        apply(&mut l, NIM_ADD, &data(NIF_MESSAGE), draw);
        assert_eq!((l.len(), l[0].tip.as_str(), l[0].callback), (1, "hi", 0x500));
        let mut hide = data(NIF_STATE);
        (hide.state, hide.state_mask) = (1, 1);
        apply(&mut l, NIM_MODIFY, &hide, draw);
        assert!(l[0].hidden && l[0].image.is_some());
        let mut later = data(NIF_ICON);
        later.hwnd = 0;
        let mut by_guid = vec![Icon { id: "0:3".into(), ..l[0].clone() }];
        apply(&mut by_guid, NIM_MODIFY, &later, |_| None);
        assert!(by_guid[0].hwnd == 7 && by_guid[0].image.is_some(), "창 번호나 그림이 빠진 수정으로 사라지지 않는다");
        let mut v = data(NOTIFY_ICON_DATA_FLAGS(0));
        v.version = 4;
        apply(&mut l, NIM_SETVERSION, &v, draw);
        assert_eq!(message_params(&l[0], 0x202, 10, 20), (10 | 20 << 16, 0x202 | 3 << 16));
        l[0].version = 0;
        assert_eq!(message_params(&l[0], 0x202, 10, 20), (3, 0x202));
        apply(&mut l, NIM_DELETE, &data(NOTIFY_ICON_DATA_FLAGS(0)), draw);
        assert!(l.is_empty());
    }
}
