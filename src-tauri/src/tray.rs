//! 시스템 트레이와 앱 아이콘의 배지: 앱이 작업 표시줄로 보내는 메시지를 함께 받고 원래 작업 표시줄에도 전달한다.
use crate::{apps, image, settings, sound, system, taskbar, usage};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter};
use windows::core::{w, GUID, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows_registry::CURRENT_USER;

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

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
struct Icon {
    id: String,
    /// 계정 이름이 들어 있기도 해서 파일에는 남기지 않는다.
    #[serde(skip)]
    tip: String,
    image: Option<String>,
    hidden: bool,
    hwnd: isize,
    pid: u32,
    uid: u32,
    guid: Option<[u32; 4]>,
    callback: u32,
    version: u32,
}

/// 화면에 보일 것.
#[derive(Clone, Serialize, PartialEq)]
pub struct Shown {
    id: String,
    tip: String,
    image: Option<String>,
    /// 누르는 방법을 받지 못해 프로그램으로 대신 보이는 것
    stand_in: bool,
}

/// 탐색기에는 있는데 등록을 받지 못한 아이콘.
#[derive(Clone, PartialEq, Debug)]
struct Missed {
    id: String,
    hwnd: isize,
    uid: u32,
    guid: Option<[u32; 4]>,
    exe: String,
    /// 시스템 계정의 프로그램이라 대신 열어 줄 수 없는 것
    system: bool,
}

/// 끝까지 다시 등록하지 않는 앱. 아이콘 대신 프로그램을 보이고, 누르면 그 프로그램을 연다.
static STAND_INS: Mutex<Vec<Missed>> = Mutex::new(Vec::new());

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

/// 앱이 배지를 단 창과 그 그림(Discord의 안 읽은 수 등)
static BADGES: Mutex<Vec<(isize, String)>> = Mutex::new(Vec::new());
/// ITaskbarList3가 보내는 메시지. 진행률(값, 상태)과 배지는 창 번호와 값만 담겨 있어 그대로 넘길 수 있다.
const PROGRESS: std::ops::RangeInclusive<u32> = WM_USER + 64..=WM_USER + 65;
const OVERLAY: u32 = WM_USER + 79;

/// 이 앱의 창들 가운데 처음 나오는 배지
pub fn badge(windows: &[isize]) -> Option<String> {
    let badges = BADGES.lock().unwrap();
    windows.iter().find_map(|w| badges.iter().find(|(h, _)| h == w)).map(|(_, image)| image.clone())
}
fn set_badge(window: isize, image: Option<String>) {
    let mut badges = BADGES.lock().unwrap();
    badges.retain(|(h, _)| *h != window && unsafe { IsWindow(Some(HWND(*h as *mut _))) }.as_bool());
    badges.extend(image.map(|image| (window, image)));
}

/// 앱은 작업 표시줄의 TaskbandHWND 속성에 적힌 창으로 배지를 보낸다. 속성이 없으면 배지를 아예 달지 못한다.
unsafe extern "system" fn band(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg != OVERLAY && !PROGRESS.contains(&msg) {
        // 나머지에는 받는 프로세스의 번호로 만든 공유 메모리가 들어 있기도 해서 넘기지 않는다.
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    // 탐색기가 받은 그림을 지울 수 있으므로 먼저 그린다.
    if msg == OVERLAY {
        set_badge(wp.0 as isize, (lp.0 != 0).then(|| image::from_icon(HICON(lp.0 as *mut _))).flatten());
    }
    let mut result = 0usize;
    let real = taskbar::main_taskbar().map(|t| HWND(GetPropW(t, BAND).0)).filter(|h| !h.is_invalid());
    if let Some(real) = real {
        SendMessageTimeoutW(real, msg, wp, lp, SMTO_ABORTIFHUNG, 1000, Some(&mut result));
    }
    LRESULT(result as isize)
}
const BAND: PCWSTR = w!("TaskbandHWND");

fn owner(hwnd: isize) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid)) };
    pid
}

fn guid_id(guid: &[u32; 4]) -> String {
    format!("{guid:x?}")
}

/// 탐색기가 이 아이콘을 가지고 있는지.
fn registered(hwnd: isize, uid: u32, guid: Option<[u32; 4]>) -> bool {
    let mut who = NOTIFYICONIDENTIFIER { cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32, ..Default::default() };
    match guid {
        // 셸의 배치는 GUID를 32비트 네 칸으로 읽은 것과 같다.
        Some(g) => who.guidItem = unsafe { std::mem::transmute::<[u32; 4], GUID>(g) },
        None => (who.hWnd, who.uID) = (HWND(hwnd as *mut _), uid),
    }
    unsafe { Shell_NotifyIconGetRect(&who) }.is_ok()
}

fn state_file() -> std::path::PathBuf {
    settings::dir().join("tray.json")
}

/// NVIDIA처럼 다시 등록해 달라는 신호에 답하지 않는 앱이 있어, 이 앱만 다시 켜졌을 때 쓰려고 남긴다.
/// 그림과 설명은 자주 바뀌므로 누르는 방법이 바뀔 때만 쓴다.
fn save(icons: &[Icon]) {
    static LAST: Mutex<Vec<(String, isize, u32, u32, bool)>> = Mutex::new(Vec::new());
    let now: Vec<_> = icons.iter().map(|i| (i.id.clone(), i.hwnd, i.callback, i.version, i.hidden)).collect();
    let mut last = LAST.lock().unwrap();
    if *last != now {
        if let Ok(text) = serde_json::to_string(icons) {
            let _ = settings::write(&state_file(), &text);
        }
        *last = now;
        learn(icons);
    }
}

/// 앱을 누르는 방법. 앱마다 정해져 있어, 한 번 받으면 등록을 놓친 때에도 쓸 수 있다.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
struct Way {
    callback: u32,
    version: u32,
    uid: u32,
    /// 메시지를 받는 창의 종류. GUID로 등록한 아이콘은 어느 창의 것인지 이것으로만 알 수 있다.
    class: String,
}

fn class_of(hwnd: isize) -> String {
    let mut buf = [0u16; 256];
    let n = unsafe { GetClassNameW(HWND(hwnd as *mut _), &mut buf) } as usize;
    String::from_utf16_lossy(&buf[..n])
}

fn ways_file() -> std::path::PathBuf {
    settings::dir().join("tray-apps.json")
}

fn way_key(exe: &str, uid: u32, guid: Option<&[u32; 4]>) -> String {
    format!("{}|{}", file_name(exe), guid.map_or(uid.to_string(), guid_id))
}

fn ways() -> BTreeMap<String, Way> {
    std::fs::read_to_string(ways_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// 프로세스 번호를 실행 파일로 바꾼다. NVIDIA처럼 시스템 계정으로 도는 것은 경로를 읽을 수 없어 파일 이름만 안다.
struct Names(std::cell::OnceCell<HashMap<u32, String>>);
impl Names {
    fn new() -> Self {
        Self(Default::default())
    }
    /// 실행 파일과, 경로까지 읽었는지
    fn exe(&self, pid: u32) -> Option<(String, bool)> {
        sound::exe_of(pid).map(|exe| (exe, true)).or_else(|| Some((self.0.get_or_init(usage::file_names).get(&pid)?.clone(), false)))
    }
}

fn learn(icons: &[Icon]) {
    let names = Names::new();
    let before = ways();
    let mut all = before.clone();
    // 0xC000부터는 Windows를 켤 때마다 달라지는 번호라 기억해도 쓸 수 없다.
    for icon in icons.iter().filter(|i| (1..0xC000).contains(&i.callback)) {
        if let Some((exe, _)) = names.exe(icon.pid) {
            all.insert(way_key(&exe, icon.uid, icon.guid.as_ref()), Way { callback: icon.callback, version: icon.version, uid: icon.uid, class: class_of(icon.hwnd) });
        }
    }
    if all != before {
        if let Ok(text) = serde_json::to_string(&all) {
            let _ = settings::write(&ways_file(), &text);
        }
    }
}

/// 켤 때마다 아이콘 번호가 달라지는 앱도 있어, 같은 앱에서 받은 방법이 하나뿐이면 그것을 쓴다.
fn way_of(ways: &BTreeMap<String, Way>, exe: &str, uid: u32, guid: Option<&[u32; 4]>) -> Option<Way> {
    let app = format!("{}|", file_name(exe));
    ways.get(&way_key(exe, uid, guid)).or_else(|| {
        let mut same = ways.iter().filter(|(k, _)| guid.is_none() && k.starts_with(&app)).map(|(_, w)| w);
        let first = same.next()?;
        same.all(|w| (w.callback, w.version) == (first.callback, first.version)).then_some(first)
    }).cloned()
}

/// GUID로 등록한 아이콘은 창 번호를 모르므로, 기억한 종류의 창을 찾는다. 없으면 엉뚱한 창에 보내지 않게 그만둔다.
fn locate(mut missed: Missed, way: &Way) -> Option<Missed> {
    if missed.guid.is_some() {
        missed.hwnd = *windows_by_exe().get(&file_name(&missed.exe))?.iter().find(|h| class_of(**h) == way.class)?;
        missed.uid = way.uid;
    }
    Some(missed)
}

/// 누르는 방법을 아는 앱은 등록을 받은 것처럼 목록에 넣는다. 나중에 등록이 오면 그 값으로 바뀐다.
fn adopt(icons: &mut Vec<Icon>, missed: &Missed, way: &Way, pid: u32, name: String, image: Option<String>) {
    let index = icons.iter().position(|i| i.id == missed.id).unwrap_or_else(|| {
        icons.push(Icon { id: missed.id.clone(), ..Default::default() });
        icons.len() - 1
    });
    let icon = &mut icons[index];
    if icon.callback != 0 {
        return;
    }
    (icon.hwnd, icon.pid, icon.uid, icon.guid) = (missed.hwnd, pid, missed.uid, missed.guid);
    (icon.callback, icon.version) = (way.callback, way.version);
    icon.image = icon.image.take().or(image);
    if icon.tip.is_empty() {
        icon.tip = name;
    }
}

/// 지난번에 남긴 것 중 같은 앱이 아직 띄워 둔 아이콘만 되살린다.
fn restore() -> Vec<Icon> {
    let text = std::fs::read_to_string(state_file()).unwrap_or_default();
    let mut icons: Vec<Icon> = serde_json::from_str(&text).unwrap_or_default();
    icons.retain(|i| i.pid != 0 && owner(i.hwnd) == i.pid && registered(i.hwnd, i.uid, i.guid));
    // 앱이 설명을 다시 보내 줄 때까지는 프로그램 이름을 보인다.
    for icon in &mut icons {
        icon.tip = sound::exe_of(icon.pid).and_then(|exe| apps::file_description(&exe)).unwrap_or_default();
    }
    icons
}

fn file_name(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or_default().to_lowercase()
}

/// 이 부모 아래의 창과 그 프로세스
fn each_window(parent: Option<HWND>) -> Vec<(isize, u32)> {
    let (mut prev, mut seen, mut found) = (None, HashSet::new(), Vec::new());
    while let Ok(h) = unsafe { FindWindowExW(parent, prev, PCWSTR::null(), PCWSTR::null()) } {
        // 훑는 사이 창 순서가 바뀌면 지나온 창으로 되돌아갈 수 있다.
        if !seen.insert(h.0 as isize) {
            break;
        }
        found.push((h.0 as isize, owner(h.0 as isize)));
        prev = Some(h);
    }
    found
}

/// 방송은 메시지 전용 창에 가지 않는다. 등록을 받지 못한 앱의 그런 창에는 직접 알린다.
fn nudge(pids: &HashSet<u32>, message: u32) {
    for (hwnd, _) in each_window(Some(HWND_MESSAGE)).into_iter().filter(|(_, pid)| pids.contains(pid)) {
        let _ = unsafe { SendNotifyMessageW(HWND(hwnd as *mut _), message, WPARAM(0), LPARAM(0)) };
    }
}

/// 실행 파일 이름별 창. 트레이 아이콘은 메시지 전용 창에 달려 있기도 하다.
fn windows_by_exe() -> HashMap<String, Vec<isize>> {
    let programs = Names::new();
    let (mut names, mut found) = (HashMap::<u32, String>::new(), HashMap::<String, Vec<isize>>::new());
    for parent in [None, Some(HWND_MESSAGE)] {
        for (hwnd, pid) in each_window(parent) {
            let name = names.entry(pid).or_insert_with(|| programs.exe(pid).map(|(exe, _)| file_name(&exe)).unwrap_or_default());
            found.entry(name.clone()).or_default().push(hwnd);
        }
    }
    found
}

/// Windows가 적어 둔 "{폴더 번호}\Sunshine\sunshine.exe" 같은 경로를 실제 경로로 바꾼다.
fn full_path(path: &str) -> String {
    let real = || {
        let (id, rest) = path.strip_prefix('{')?.split_once('}')?;
        let raw = unsafe { SHGetKnownFolderPath(&GUID::try_from(id).ok()?, KF_FLAG_DEFAULT, None) }.ok()?;
        let folder = unsafe { raw.to_string() }.ok();
        unsafe { CoTaskMemFree(Some(raw.0 as *const _)) };
        Some(folder? + rest)
    };
    real().unwrap_or_else(|| path.into())
}

/// Windows가 기억하는 트레이 앱 가운데 탐색기에는 있는데 이 앱이 놓친 아이콘.
fn missed() -> Vec<Missed> {
    let known: HashSet<String> = ICONS.lock().unwrap().iter().filter(|i| i.callback != 0).map(|i| i.id.clone()).collect();
    let Ok(root) = CURRENT_USER.open(r"Control Panel\NotifyIconSettings") else { return Vec::new() };
    let Ok(keys) = root.keys() else { return Vec::new() };
    let (windows, mut found) = (windows_by_exe(), Vec::new());
    let mut add = |id: String, hwnd: isize, uid: u32, guid: Option<[u32; 4]>, path: &str| {
        // 탐색기의 아이콘은 대신 열 프로그램이 없다.
        if file_name(path) != "explorer.exe" {
            let exe = sound::exe_of(owner(hwnd));
            found.push(Missed { id, hwnd, uid, guid, system: exe.is_none(), exe: exe.unwrap_or_else(|| full_path(path)) });
        }
    };
    for key in keys.filter_map(|k| root.open(k).ok()) {
        if let Ok(text) = key.get_string("IconGuid") {
            let Ok(guid) = GUID::try_from(text.trim_matches(['{', '}'])) else { continue };
            let guid = unsafe { std::mem::transmute::<GUID, [u32; 4]>(guid) };
            let id = guid_id(&guid);
            if !BUILT_IN.contains(&guid[0]) && !known.contains(&id) && registered(0, 0, Some(guid)) {
                let path = key.get_string("ExecutablePath").unwrap_or_default();
                if let Some(hwnd) = windows.get(&file_name(&path)).and_then(|list| list.first()) {
                    add(id, *hwnd, 0, Some(guid), &path);
                }
            }
        } else if let (Ok(path), Ok(uid)) = (key.get_string("ExecutablePath"), key.get_u32("UID")) {
            for hwnd in windows.get(&file_name(&path)).into_iter().flatten() {
                let id = format!("{}:{uid}", *hwnd as u32);
                if !known.contains(&id) && registered(*hwnd, uid, None) {
                    add(id, *hwnd, uid, None, &path);
                }
            }
        }
    }
    found
}

/// 놓친 아이콘이 있으면 다시 등록해 달라고 알린다. 답하지 않는 앱도 있으므로 아이콘마다 한 번만 하고,
/// 그동안에는 프로그램으로 대신 보인다. 등록이 오면 저절로 진짜 아이콘으로 바뀐다.
fn watch() {
    system::com();
    let mut asked = HashSet::new();
    // 처음에는 켤 때의 등록이 끝날 만큼만 기다린다.
    let mut wait = Duration::from_secs(8);
    loop {
        std::thread::sleep(wait);
        if gathering() {
            wait = Duration::from_secs(1);
            continue;
        }
        wait = Duration::from_secs(30);
        let now = missed();
        let new = now.iter().filter(|m| asked.insert(m.id.clone())).count();
        let before = list();
        let ways = ways();
        let mut unknown = Vec::new();
        for m in now {
            let known = way_of(&ways, &m.exe, m.uid, m.guid.as_ref()).and_then(|way| Some((locate(m.clone(), &way)?, way)));
            let Some((m, way)) = known else {
                if !m.system {
                    unknown.push(m);
                }
                continue;
            };
            let (name, image) = apps::describe_exe(&m.exe);
            adopt(&mut ICONS.lock().unwrap(), &m, &way, owner(m.hwnd), name, image);
        }
        *STAND_INS.lock().unwrap() = unknown;
        let after = list();
        if before != after {
            if let Some(app) = APP.get() {
                let _ = app.emit("tray", after);
            }
        }
        if new > 0 {
            announce();
        }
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
    let id = if has(NIF_GUID) { guid_id(&d.guid) } else { format!("{}:{}", d.hwnd, d.uid) };
    let found = list.iter().position(|i| i.id == id);
    match message {
        NIM_ADD | NIM_MODIFY => {
            if has(NIF_GUID) && BUILT_IN.contains(&d.guid[0]) {
                return;
            }
            let index = found.unwrap_or_else(|| {
                list.push(Icon { id, guid: has(NIF_GUID).then_some(d.guid), ..Default::default() });
                list.len() - 1
            });
            let icon = &mut list[index];
            // GUID로 등록한 아이콘은 창 없이 고칠 수도 있다.
            if d.hwnd != 0 {
                (icon.hwnd, icon.uid, icon.pid) = (d.hwnd as isize, d.uid, owner(d.hwnd as isize));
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
pub fn list() -> Vec<Shown> {
    let alive = |hwnd: isize| unsafe { IsWindow(Some(HWND(hwnd as *mut _))) }.as_bool();
    let stand_ins: Vec<_> = STAND_INS.lock().unwrap().iter().filter(|m| alive(m.hwnd)).map(|m| (m.clone(), apps::describe_exe(&m.exe))).collect();
    let mut icons = ICONS.lock().unwrap();
    icons.retain(|i| alive(i.hwnd));
    arrange(&icons, stand_ins)
}

/// stand_ins는 대신 보일 프로그램과 그 이름·그림이다.
fn arrange(icons: &[Icon], stand_ins: Vec<(Missed, (String, Option<String>))>) -> Vec<Shown> {
    let mut shown: Vec<&Icon> = icons.iter().filter(|i| !i.hidden && i.callback != 0 && i.image.is_some()).collect();
    // 등록 순서는 켤 때마다 달라지므로 자리가 바뀌지 않게 정렬한다.
    shown.sort_by_key(|i| (i.hwnd, i.uid));
    let mut all: Vec<Shown> = shown.into_iter().map(|i| Shown { id: i.id.clone(), tip: i.tip.clone(), image: i.image.clone(), stand_in: false }).collect();
    for (missed, (name, image)) in stand_ins {
        // 누르는 방법 없이 그림만 바꾼 적이 있으면 그 그림을 쓴다.
        let part = icons.iter().find(|i| i.id == missed.id);
        if part.is_some_and(|i| i.hidden || i.callback != 0) {
            continue;
        }
        let image = part.and_then(|i| i.image.clone()).or(image);
        if image.is_some() {
            all.push(Shown { id: missed.id, tip: name, image, stand_in: true });
        }
    }
    all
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

/// 트레이만 맡는 프로그램은 다시 실행해도 창이 없으므로 본래 앱을 연다.
fn open_program(exe: &str) {
    if file_name(exe) == "nvcontainer.exe" {
        let app = format!(r"{}\NVIDIA Corporation\NVIDIA App\CEF\NVIDIA App.exe", std::env::var("ProgramFiles").unwrap_or_default());
        if std::path::Path::new(&app).is_file() {
            apps::show_exe(&app);
        } else {
            apps::launch_installed("NVIDIACorp.NVIDIAControlPanel_56jybvy8sckqj!NVIDIACorp.NVIDIAControlPanel");
        }
    } else {
        apps::show_exe(exe);
    }
}

pub fn click(id: &str, button: &str) {
    let Some(icon) = ICONS.lock().unwrap().iter().find(|i| i.id == id && i.callback != 0).cloned() else {
        let missed = STAND_INS.lock().unwrap().iter().find(|m| m.id == id).cloned();
        // 두 번 누르면 left 뒤에 double이 또 오므로 한 번만 연다.
        if let Some(missed) = missed.filter(|_| button == "left") {
            apps::claim_foreground();
            open_program(&missed.exe);
        }
        return;
    };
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
            save(&ICONS.lock().unwrap());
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
            let pids = STAND_INS.lock().unwrap().iter().map(|m| owner(m.hwnd)).collect();
            nudge(&pids, created);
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

/// 화면이 준비된 뒤 부른다. 시작할 때의 작업 표시줄 숨김·자리 확보가 끝난 뒤 알려야 등록 신호를 놓치지 않는다.
pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    announce();
    std::thread::spawn(watch);
}

/// 다시 등록하지 않는 앱의 첫 등록도 받도록, 작업 표시줄이 생기면 화면보다 먼저 부른다.
pub fn listen() {
    std::thread::spawn(|| unsafe {
        *ICONS.lock().unwrap() = restore();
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
        let name = w!("RenewDeskTaskband");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(band), hInstance: module.into(), lpszClassName: name, ..Default::default() });
        if let Ok(band) = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, name, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(module.into()), None) {
            for m in PROGRESS.chain([OVERLAY]) {
                let _ = ChangeWindowMessageFilterEx(band, m, MSGFLT_ALLOW, None);
            }
            let _ = SetPropW(hwnd, BAND, Some(HANDLE(band.0)));
        }
        taskbar::TRAY_HOST.store(hwnd.0 as isize, SeqCst);
        let _ = ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, None);
        SetTimer(Some(hwnd), KEEP_TOP, 200, None);
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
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
    fn badges_follow_their_windows() {
        let real = unsafe { GetDesktopWindow() }.0 as isize;
        set_badge(real, Some("3".into()));
        assert_eq!((badge(&[1, real]).as_deref(), badge(&[1])), (Some("3"), None));
        set_badge(real, Some("4".into()));
        assert_eq!(badge(&[real]).as_deref(), Some("4"));
        set_badge(real, None);
        assert_eq!(badge(&[real]), None);
    }
    #[test]
    fn layout_matches_shell() {
        assert_eq!(size_of::<IconData>(), 956);
        assert!(parse(&[0; 2000]).is_none(), "표식이 없으면 무시한다");
        assert!(parse(&MAGIC.to_le_bytes()).is_none(), "짧은 메시지는 읽지 않는다");
    }
    #[test]
    fn saved_icons_keep_how_to_click() {
        let mut icon = Icon { id: "7:3".into(), tip: "계정 이름".into(), hwnd: 7, pid: 9, uid: 3, guid: Some([1, 2, 3, 4]), callback: 0x500, version: 4, ..Default::default() };
        let text = serde_json::to_string(&[icon.clone()]).unwrap();
        assert!(!text.contains("계정 이름"), "설명은 파일에 남기지 않는다");
        icon.tip.clear();
        assert_eq!(serde_json::from_str::<Vec<Icon>>(&text).unwrap(), [icon]);
    }
    #[test]
    fn unanswered_icons_are_shown_as_programs() {
        let missed = |id: &str| (Missed { id: id.into(), hwnd: 1, uid: 0, guid: None, exe: "a.exe".into(), system: false }, ("앱".to_string(), Some("exe".to_string())));
        let icon = |id: &str, callback, hidden| Icon { id: id.into(), callback, hidden, image: Some("own".into()), ..Default::default() };
        let icons = [icon("real", 5, false), icon("part", 0, false), icon("hidden", 0, true)];
        let all = arrange(&icons, ["real", "part", "hidden", "new"].map(missed).to_vec());
        let seen: Vec<_> = all.iter().map(|s| (s.id.as_str(), s.image.as_deref().unwrap(), s.stand_in)).collect();
        assert_eq!(seen, [("real", "own", false), ("part", "own", true), ("new", "exe", true)]);
    }
    #[test]
    fn known_apps_open_their_own_menu_when_missed() {
        let way = |callback, version| Way { callback, version, ..Default::default() };
        let ways: BTreeMap<String, Way> = [("a.exe|1", way(0x401, 0)), ("b.exe|1", way(0x500, 4)), ("b.exe|2", way(0x501, 4))].map(|(k, w)| (k.to_string(), w)).into();
        assert_eq!(way_of(&ways, r"C:\1.2\A.exe", 1, None), Some(way(0x401, 0)));
        assert_eq!(way_of(&ways, "a.exe", 9, None), Some(way(0x401, 0)), "아이콘 번호만 달라진 앱");
        assert_eq!(way_of(&ways, "b.exe", 2, None), Some(way(0x501, 4)));
        assert_eq!(way_of(&ways, "b.exe", 9, None), None, "어느 것인지 알 수 없으면 쓰지 않는다");
        assert_eq!(way_of(&ways, "aa.exe", 1, None), None);

        let missed = Missed { id: "7:3".into(), hwnd: 7, uid: 3, guid: None, exe: "a.exe".into(), system: false };
        let mut icons = Vec::new();
        adopt(&mut icons, &missed, &way(0x401, 0), 9, "앱".into(), Some("exe".into()));
        assert!(!arrange(&icons, vec![(missed.clone(), Default::default())])[0].stand_in);
        assert_eq!(message_params(&icons[0], WM_RBUTTONUP, 0, 0), (3, WM_RBUTTONUP as isize));
        // 진짜 등록이 오면 그 값이 남고, 다시 덮어쓰지 않는다.
        apply(&mut icons, NIM_ADD, &data(NIF_MESSAGE | NIF_ICON | NIF_TIP), draw);
        adopt(&mut icons, &missed, &way(0x401, 0), 9, "앱".into(), None);
        assert_eq!((icons.len(), icons[0].callback, icons[0].tip.as_str()), (1, 0x500, "hi"));
    }
    #[test]
    #[ignore = "이 PC의 트레이를 읽는다"]
    fn real_missed_icons_find_their_way() {
        let (saved, names) = (restore(), Names::new());
        let ways: BTreeMap<String, Way> = saved.iter().filter_map(|i| Some((way_key(&names.exe(i.pid)?.0, i.uid, i.guid.as_ref()), Way { callback: i.callback, version: i.version, uid: i.uid, class: class_of(i.hwnd) }))).collect();
        // 목록이 비어 있어 탐색기의 아이콘이 모두 놓친 것으로 나온다.
        for m in missed() {
            let real = saved.iter().find(|i| i.id == m.id).map(|i| (i.hwnd, i.uid, i.callback, i.version));
            let guess = m.hwnd;
            let way = way_of(&ways, &m.exe, m.uid, m.guid.as_ref()).and_then(|w| Some((locate(m.clone(), &w)?, w))).map(|(m, w)| (m.hwnd, m.uid, w.callback, w.version));
            println!("{} 시스템 {} 그림 {} guid {} 맞음 {} 첫 창이 맞음 {}", file_name(&m.exe), m.system, apps::describe_exe(&m.exe).1.is_some(), m.guid.is_some(), real == way, real.is_some_and(|r| r.0 == guess));
            assert!(real.is_none() || real == way);
        }
    }
    #[test]
    fn hidden_message_windows_are_told_too() {
        static GOT: AtomicBool = AtomicBool::new(false);
        unsafe extern "system" fn hear(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_APP + 9 {
                GOT.store(true, SeqCst);
            }
            DefWindowProcW(h, m, w, l)
        }
        unsafe {
            let class = w!("RenewDeskNudgeTest");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(hear), lpszClassName: class, ..Default::default() });
            let window = CreateWindowExW(Default::default(), class, None, WS_POPUP, 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap();
            nudge(&HashSet::new(), WM_APP + 9);
            assert!(!GOT.load(SeqCst), "놓친 앱에만 보낸다");
            nudge(&HashSet::from([std::process::id()]), WM_APP + 9);
            assert!(GOT.load(SeqCst));
            let _ = DestroyWindow(window);
        }
    }
    #[test]
    fn known_folder_paths_become_real() {
        let system = std::env::var("SystemRoot").unwrap() + r"\System32\a\b.exe";
        assert_eq!(full_path(r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\a\b.exe").to_lowercase(), system.to_lowercase());
        assert_eq!(full_path(r"C:\a.exe"), r"C:\a.exe");
        assert_eq!(full_path(r"{x}\a.exe"), r"{x}\a.exe");
    }
    #[test]
    fn guid_from_windows_matches_message() {
        let guid = GUID::try_from("7820AE73-23E3-4229-82C1-E41CB67D5B9C").unwrap();
        let parts = unsafe { std::mem::transmute::<GUID, [u32; 4]>(guid) };
        assert!(BUILT_IN.contains(&parts[0]));
        assert_eq!(guid_id(&parts), "[7820ae73, 422923e3, 1ce4c182, 9c5b7db6]");
        assert_eq!(file_name(r"{6D809377-6AF0}\ShareX\ShareX.exe"), "sharex.exe");
    }
    #[test]
    #[ignore = "이 PC의 트레이를 읽는다"]
    fn probe_missed() {
        // 목록이 비어 있으므로 탐색기에 있는 아이콘이 모두 나온다.
        println!("{:#?}", missed());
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
