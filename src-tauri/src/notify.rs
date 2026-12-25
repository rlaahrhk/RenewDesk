//! Windows 알림을 읽어 자체 카드로 띄우고, 그동안 Windows 배너만 끈다. 알림 센터에는 그대로 쌓인다.
use crate::{apps, center, image, settings, system};
use serde::Serialize;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter};
use windows::core::{Interface, GUID, HSTRING};
use windows::Data::Xml::Dom::{XmlDocument, XmlElement};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ToastActivatorCLSID;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_LOCAL_SERVER};
use windows::Win32::UI::Notifications::INotificationActivationCallback;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{NotificationKinds, UserNotification};
use windows_registry::{Key, CURRENT_USER, LOCAL_MACHINE};

const SETTINGS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const BANNER: &str = "ShowBanner";

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Notice {
    id: u32,
    /// 앱 ID. 화면이 아이콘을 찾을 때도 쓴다.
    app: String,
    name: String,
    title: String,
    body: String,
    /// 도착한 시각(유닉스 밀리초)
    at: u64,
    /// 보낸 사람 사진처럼 알림에 딸린 그림
    picture: Option<String>,
    buttons: Vec<String>,
    #[serde(skip)]
    launch: Action,
    #[serde(skip)]
    actions: Vec<Action>,
}

/// 알림이나 단추를 눌렀을 때 앱에 넘길 내용.
#[derive(Clone, PartialEq, Debug, Default)]
struct Action {
    label: String,
    args: String,
    protocol: bool,
}

enum Request {
    Remove(u32),
    Clear,
}

static LIST: Mutex<Vec<Notice>> = Mutex::new(Vec::new());
static REQUESTS: OnceLock<Sender<Request>> = OnceLock::new();
/// 배너 설정을 바꾸는 일과 되돌리는 일이 겹치지 않게 한다.
static BANNERS: Mutex<()> = Mutex::new(());

pub fn list() -> Vec<Notice> {
    LIST.lock().unwrap().clone()
}

fn ask(request: Request) {
    if let Some(tx) = REQUESTS.get() {
        let _ = tx.send(request);
    }
}
pub fn remove(id: u32) {
    ask(Request::Remove(id));
}
pub fn clear() {
    ask(Request::Clear);
}

/* ---------- Windows 배너 끄고 되돌리기 ---------- */

/// 다시 알림이나 블루투스 확인처럼 Windows만 처리할 수 있는 단추가 있는 알림은 그대로 둔다.
fn keeps_native(app: &str) -> bool {
    app.starts_with("Windows.SystemToast.") || app.starts_with("Microsoft.WindowsAlarms_")
}

fn state_file() -> PathBuf {
    settings::dir().join("banners.json")
}
/// 앱 ID → 원래 값. 값이 없던 앱은 None.
type Saved = BTreeMap<String, Option<u32>>;
fn saved() -> Saved {
    std::fs::read_to_string(state_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
fn save(all: &Saved) -> bool {
    serde_json::to_string_pretty(all).is_ok_and(|s| settings::write(&state_file(), &s).is_ok())
}

/// 경로가 앱 ID인 앱은 키가 여러 겹이라 끝까지 내려가며 찾는다.
fn app_keys(key: &Key, path: &str, found: &mut Vec<String>) {
    let children: Vec<String> = key.keys().map(|k| k.collect()).unwrap_or_default();
    if !path.is_empty() && (children.is_empty() || key.values().is_ok_and(|mut v| v.next().is_some())) {
        found.push(path.to_owned());
    }
    for name in children {
        if let Ok(child) = key.open(&name) {
            app_keys(&child, &if path.is_empty() { name } else { format!(r"{path}\{name}") }, found);
        }
    }
}

/// 원래 값을 파일에 남긴 앱만 배너를 끈다.
fn hide_banners(root: &str, all: &mut Saved, names: &[String], store: impl Fn(&Saved) -> bool) {
    let mut added = false;
    let mut todo = Vec::new();
    for name in names.iter().filter(|n| !keeps_native(n)) {
        let path = format!(r"{root}\{name}");
        let now = CURRENT_USER.open(&path).and_then(|k| k.get_u32(BANNER)).ok();
        if !all.contains_key(name) {
            all.insert(name.clone(), now);
            added = true;
        }
        if now != Some(0) {
            todo.push(path);
        }
    }
    if added && !store(all) {
        return;
    }
    for path in todo {
        let _ = CURRENT_USER.create(&path).and_then(|k| k.set_u32(BANNER, 0));
    }
}

/// 되돌리지 못한 앱을 돌려준다. 그사이 사용자가 직접 바꾼 값은 건드리지 않는다.
fn show_banners(root: &str, all: Saved) -> Saved {
    all.into_iter()
        .filter(|(name, old)| {
            let Ok(key) = CURRENT_USER.options().read().write().open(format!(r"{root}\{name}")) else { return false };
            if key.get_u32(BANNER).ok() != Some(0) {
                return false;
            }
            match old {
                Some(value) => key.set_u32(BANNER, *value),
                None => key.remove_value(BANNER),
            }
            .is_err()
        })
        .collect()
}

/// 배너를 끈 적이 있을 때만 원래대로 되돌린다.
pub fn restore() {
    let _lock = BANNERS.lock().unwrap();
    if !state_file().exists() {
        return;
    }
    let left = show_banners(SETTINGS, saved());
    if left.is_empty() {
        let _ = std::fs::remove_file(state_file());
    } else {
        save(&left);
    }
}

fn suppress(names: Option<&str>) {
    let _lock = BANNERS.lock().unwrap();
    // 끄는 순간에 돌던 마지막 확인이 방금 되돌린 값을 다시 바꾸지 않게 한다.
    if !settings::get().own_toast || crate::overlay::stopped() {
        return;
    }
    let mut found = Vec::new();
    match names {
        Some(name) => found.push(name.to_owned()),
        None => {
            if let Ok(key) = CURRENT_USER.open(SETTINGS) {
                app_keys(&key, "", &mut found);
            }
        }
    }
    hide_banners(SETTINGS, &mut saved(), &found, save);
}

/* ---------- 알림 내용 ---------- */

mod sqlite {
    use std::ffi::{c_char, c_void};
    // Windows에 들어 있는 SQLite.
    #[link(name = "winsqlite3", kind = "raw-dylib")]
    extern "system" {
        pub fn sqlite3_open_v2(file: *const c_char, db: *mut *mut c_void, flags: i32, vfs: *const c_char) -> i32;
        pub fn sqlite3_busy_timeout(db: *mut c_void, ms: i32) -> i32;
        pub fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, len: i32, out: *mut *mut c_void, tail: *mut *const c_char) -> i32;
        pub fn sqlite3_bind_int64(s: *mut c_void, at: i32, value: i64) -> i32;
        pub fn sqlite3_step(s: *mut c_void) -> i32;
        pub fn sqlite3_column_blob(s: *mut c_void, at: i32) -> *const u8;
        pub fn sqlite3_column_bytes(s: *mut c_void, at: i32) -> i32;
        pub fn sqlite3_finalize(s: *mut c_void) -> i32;
        pub fn sqlite3_close(db: *mut c_void) -> i32;
    }
}

fn database() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Notifications\wpndatabase.db")
}

/// 알림의 원본 XML. 단추와 누를 때 넘길 값은 알림 읽기 API에 없어 Windows 기록에서 읽기만 한다.
fn payload(id: u32) -> Option<String> {
    use sqlite::*;
    let file = std::ffi::CString::new(database().to_string_lossy().as_bytes()).ok()?;
    let (mut db, mut query): (*mut c_void, *mut c_void) = (std::ptr::null_mut(), std::ptr::null_mut());
    unsafe {
        let mut found = None;
        // 1 = SQLITE_OPEN_READONLY, 100 = SQLITE_ROW
        if sqlite3_open_v2(file.as_ptr(), &mut db, 1, std::ptr::null()) == 0 {
            sqlite3_busy_timeout(db, 200);
            let sql = c"SELECT Payload FROM Notification WHERE Id = ?1 AND Type = 'toast'";
            if sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut query, std::ptr::null_mut()) == 0 {
                sqlite3_bind_int64(query, 1, id as i64);
                if sqlite3_step(query) == 100 {
                    let (data, size) = (sqlite3_column_blob(query, 0), sqlite3_column_bytes(query, 0));
                    if !data.is_null() && size > 0 {
                        found = Some(decode(std::slice::from_raw_parts(data, size as usize)));
                    }
                }
            }
            sqlite3_finalize(query);
        }
        sqlite3_close(db);
        found
    }
}

fn decode(bytes: &[u8]) -> String {
    let wide = bytes.starts_with(&[0xFF, 0xFE]) || bytes.get(1) == Some(&0);
    if wide {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units).trim_start_matches('\u{feff}').to_owned()
    } else {
        String::from_utf8_lossy(bytes).trim_start_matches('\u{feff}').to_owned()
    }
}

#[derive(Default, Debug, PartialEq)]
struct Detail {
    launch: Action,
    actions: Vec<Action>,
    picture: Option<String>,
}

fn parse(xml: &str) -> windows::core::Result<Detail> {
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml))?;
    let get = |e: &XmlElement, name: &str| e.GetAttribute(&HSTRING::from(name)).map(|s| s.to_string()).unwrap_or_default();
    let all = |name: &str| -> Vec<XmlElement> {
        doc.GetElementsByTagName(&HSTRING::from(name)).map(|l| l.into_iter().filter_map(|n| n.cast().ok()).collect()).unwrap_or_default()
    };
    let toast = doc.DocumentElement()?;
    let launch = Action { label: String::new(), args: get(&toast, "launch"), protocol: get(&toast, "activationType") == "protocol" };
    // 입력 칸과 짝인 단추, 다시 알림 같은 시스템 단추, 오른쪽 단추 메뉴는 대신 눌러 줄 수 없다.
    let actions = all("action")
        .iter()
        .filter(|a| get(a, "hint-inputId").is_empty() && get(a, "activationType") != "system" && get(a, "placement") != "contextMenu")
        .map(|a| Action { label: get(a, "content"), args: get(a, "arguments"), protocol: get(a, "activationType") == "protocol" })
        .filter(|a| !a.label.is_empty())
        .collect();
    let picture = all("image").iter().find(|i| get(i, "placement") == "appLogoOverride").map(|i| get(i, "src")).filter(|s| !s.is_empty());
    Ok(Detail { launch, actions, picture })
}

/// 이 컴퓨터에 있는 그림만 쓴다. 웹 주소의 그림은 받지 않는다.
fn picture(src: &str) -> Option<String> {
    let path = src.strip_prefix("file:///").unwrap_or(src).replace('/', r"\");
    let local = path.as_bytes().get(1) == Some(&b':');
    let path = percent_decode(&path);
    (local && std::path::Path::new(&path).is_file()).then(|| image::thumbnail_png(&path, 64).map(|p| image::data_url(&p)))?
}

fn percent_decode(text: &str) -> String {
    let (bytes, mut out, mut i) = (text.as_bytes(), Vec::new(), 0);
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| text.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

/// 앱이 알림 누름을 받으려고 등록한 COM 클래스.
fn activator(app: &str) -> Option<GUID> {
    let path = format!(r"Software\Classes\AppUserModelId\{app}");
    let registered = [CURRENT_USER, LOCAL_MACHINE].iter().find_map(|root| root.open(&path).ok()?.get_string("CustomActivator").ok());
    if let Some(guid) = registered.and_then(|s| u128::from_str_radix(&s.replace(['{', '}', '-'], ""), 16).ok()) {
        return Some(GUID::from_u128(guid));
    }
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(format!(r"shell:AppsFolder\{app}")), None).ok()?;
        item.GetCLSID(&PKEY_AppUserModel_ToastActivatorCLSID).ok()
    }
}

fn read(n: &UserNotification) -> windows::core::Result<Notice> {
    let (id, info) = (n.Id()?, n.AppInfo()?);
    let app = info.AppUserModelId()?.to_string();
    let name = info.DisplayInfo()?.DisplayName()?.to_string();
    let mut texts = Vec::new();
    for binding in n.Notification()?.Visual()?.Bindings()? {
        for text in binding.GetTextElements()? {
            texts.push(text.Text()?.to_string());
        }
        break;
    }
    let detail = payload(id).and_then(|x| parse(&x).ok()).unwrap_or_default();
    // 패키지 앱의 단추는 다른 앱이 대신 누를 수 없다.
    let packaged = app.contains('!');
    let direct = detail.actions.iter().any(|a| !a.protocol) && !packaged && activator(&app).is_some();
    let actions: Vec<Action> = detail.actions.into_iter().filter(|a| a.protocol || direct).take(3).collect();
    let mut texts = texts.into_iter().filter(|t| !t.trim().is_empty());
    Ok(Notice {
        id,
        title: texts.next().unwrap_or_else(|| name.clone()),
        body: texts.collect::<Vec<_>>().join("\n"),
        name,
        // Windows 시각은 1601년부터 100나노초 단위로 센다.
        at: (n.CreationTime()?.UniversalTime / 10_000 - 11_644_473_600_000).max(0) as u64,
        picture: detail.picture.as_deref().and_then(picture),
        buttons: actions.iter().map(|a| a.label.clone()).collect(),
        launch: detail.launch,
        actions,
        app,
    })
}

/* ---------- 누르기 ---------- */

/// Edge의 웹 알림은 알림을 띄운 사이트로 가도록 Chromium의 알림 실행 인자로 넘긴다.
fn open_in_edge(args: &str) -> bool {
    let path = r"Software\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe";
    let exe = [CURRENT_USER, LOCAL_MACHINE].iter().find_map(|root| root.open(path).ok()?.get_string("").ok());
    !args.is_empty() && exe.is_some_and(|exe| std::process::Command::new(exe).arg(format!("--notification-launch-id={args}")).spawn().is_ok())
}

/// `button`이 없으면 알림 본문을 누른 것이다.
pub fn open(id: u32, button: Option<usize>) -> Result<(), String> {
    let notice = list().into_iter().find(|n| n.id == id).ok_or("이미 사라진 알림입니다.")?;
    let action = match button {
        Some(i) => notice.actions.get(i).ok_or("단추를 찾지 못했습니다.")?,
        None => &notice.launch,
    };
    apps::claim_foreground();
    let done = if action.protocol {
        // 주소만 연다. 드라이브 문자로 시작하는 파일 경로는 실행하지 않는다.
        let web = action.args.split_once(':').is_some_and(|(scheme, _)| scheme.len() > 1 && !scheme.eq_ignore_ascii_case("file"));
        if web {
            apps::launch(&action.args);
        }
        web
    } else {
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let (app, args) = (HSTRING::from(&notice.app), HSTRING::from(&action.args));
            if notice.app.starts_with("Microsoft.MicrosoftEdge.") {
                open_in_edge(&notice.launch.args)
            } else if notice.app.contains('!') || action.args.is_empty() {
                false
            } else {
                activator(&notice.app)
                    .and_then(|clsid| CoCreateInstance::<_, INotificationActivationCallback>(&clsid, None, CLSCTX_LOCAL_SERVER).ok())
                    .is_some_and(|target| target.Activate(&app, &args, &[]).is_ok())
            }
        }
    };
    if !done {
        if button.is_some() {
            return Err(format!("{}에 전달하지 못했습니다.", notice.name));
        }
        // 직접 전할 수 없으면 Windows 알림 센터에서 누르고, 그것도 안 되면 창만 앞으로 가져온다.
        if center::press(&notice.name, &notice.title, &notice.body) {
            return Ok(());
        }
        apps::show_app(&notice.app);
    }
    remove(id);
    Ok(())
}

/* ---------- 지켜보기 ---------- */

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQueryWnfStateData(name: *const u64, kind: *const c_void, scope: *const c_void, stamp: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
}
/// 방해 금지(집중 지원)가 켜져 있는지. 전체 화면 게임 때문에 저절로 켜진 경우도 포함한다.
fn quiet() -> bool {
    const ACTIVE_PROFILE: u64 = 0x0D83_063E_A3BF_1C75;
    let (mut stamp, mut value, mut size) = (0u32, 0u32, 4u32);
    let status = unsafe { NtQueryWnfStateData(&ACTIVE_PROFILE, std::ptr::null(), std::ptr::null(), &mut stamp, &mut value as *mut _ as *mut _, &mut size) };
    status == 0 && size == 4 && value != 0
}

/// 읽는 일이 가볍지 않아 Windows의 알림 기록이 바뀌었을 때만 다시 읽는다.
fn stamp() -> Vec<(u64, Option<SystemTime>)> {
    let db = database();
    [db.clone(), db.with_extension("db-wal")].iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| (m.len(), m.modified().ok())).collect()
}

fn fetch(listener: &UserNotificationListener, known: &mut HashMap<u32, Notice>) -> windows::core::Result<Vec<Notice>> {
    let all = listener.GetNotificationsAsync(NotificationKinds::Toast)?.get()?;
    let mut list: Vec<Notice> = Vec::new();
    for n in all {
        let Ok(id) = n.Id() else { continue };
        let at = n.CreationTime().map(|t| t.UniversalTime).unwrap_or(0) / 10_000 - 11_644_473_600_000;
        // 같은 번호로 내용만 바뀐 알림은 도착한 시각이 달라진다.
        match known.get(&id).filter(|k| k.at as i64 == at) {
            Some(old) => list.push(old.clone()),
            None => list.extend(read(&n)),
        }
    }
    list.sort_by(|a, b| (b.at, b.id).cmp(&(a.at, a.id)));
    *known = list.iter().map(|n| (n.id, n.clone())).collect();
    Ok(list)
}

pub fn watch(app: AppHandle) {
    let (tx, rx) = channel();
    let _ = REQUESTS.set(tx);
    std::thread::spawn(move || {
        system::com();
        let listener = UserNotificationListener::Current().and_then(|l| Ok((l.RequestAccessAsync()?.get()?, l)));
        let listener = match listener {
            Ok((UserNotificationListenerAccessStatus::Allowed, l)) => l,
            // 읽지 못하면 Windows 알림을 그대로 둔다. 지난번에 되돌리지 못한 값이 있으면 되돌린다.
            _ => return restore(),
        };
        let (mut on, mut first, mut known, mut last) = (false, true, HashMap::new(), Vec::new());
        let mut checked = Instant::now() - Duration::from_secs(60);
        loop {
            if settings::get().own_toast != on || first {
                on = settings::get().own_toast;
                if on { suppress(None) } else { restore() }
            }
            let now = stamp();
            if now != last || now.is_empty() || checked.elapsed() > Duration::from_secs(60) {
                (last, checked) = (now, Instant::now());
                if let Ok(list) = fetch(&listener, &mut known) {
                    let old = std::mem::replace(&mut *LIST.lock().unwrap(), list.clone());
                    let mut fresh: Vec<u32> = Vec::new();
                    for n in list.iter().filter(|n| !first && !old.iter().any(|o| (o.id, o.at) == (n.id, n.at))) {
                        if on && !keeps_native(&n.app) {
                            suppress(Some(&n.app));
                            // 사용자가 원래 배너를 꺼 둔 앱은 여기서도 띄우지 않는다.
                            if !matches!(saved().get(&n.app), Some(Some(0))) {
                                fresh.push(n.id);
                            }
                        }
                    }
                    if first || list != old {
                        let _ = app.emit("notices", json!({ "list": list, "fresh": if quiet() { Vec::new() } else { fresh } }));
                    }
                    first = false;
                }
            }
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(request) => {
                    let _ = match request {
                        Request::Remove(id) => listener.RemoveNotification(id),
                        Request::Clear => listener.ClearNotifications(),
                    };
                    last.clear();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
        }
    });
}

#[cfg(test)]
pub fn texts_for_test() -> Vec<(String, String, String)> {
    let l = UserNotificationListener::Current().unwrap();
    fetch(&l, &mut HashMap::new()).unwrap().into_iter().map(|n| (n.name, n.title, n.body)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toast_xml_keeps_only_buttons_we_can_press() {
        let d = parse(r#"<toast launch="a=1&amp;b=2"><visual><binding template="ToastGeneric"><image placement="appLogoOverride" src="file:///C:/a%20b.png"/><text>t</text></binding></visual>
            <actions><input id="r" type="text"/><action content="답장" arguments="r" hint-inputId="r"/><action content="열기" arguments="https://a.b" activationType="protocol"/>
            <action content="다시 알림" arguments="snooze" activationType="system"/><action content="읽음" arguments="read"/></actions></toast>"#).unwrap();
        assert_eq!(d.launch.args, "a=1&b=2");
        assert_eq!(d.actions.iter().map(|a| (a.label.as_str(), a.protocol)).collect::<Vec<_>>(), [("열기", true), ("읽음", false)]);
        assert_eq!(percent_decode(&d.picture.unwrap()), "file:///C:/a b.png");
        assert!(parse("깨진 내용").is_err());
    }
    #[test]
    fn payload_text_is_decoded() {
        assert_eq!(decode("<toast>가</toast>".as_bytes()), "<toast>가</toast>");
        let wide: Vec<u8> = "\u{feff}<a>가</a>".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(&wide), "<a>가</a>");
    }
    /// 진짜 설정 대신 시험용 키에서 끄고 되돌린다.
    #[test]
    fn banners_return_to_what_they_were() {
        let root = r"Software\RenewDeskTest\Banners";
        let _ = CURRENT_USER.remove_tree(r"Software\RenewDeskTest");
        let key = |name: &str| CURRENT_USER.create(format!(r"{root}\{name}")).unwrap();
        key("On").set_u32(BANNER, 1).unwrap();
        key("Off").set_u32(BANNER, 0).unwrap();
        key(r"{A}\b\c.exe").set_u32("Other", 5).unwrap();
        key("Mine").set_u32(BANNER, 1).unwrap();
        key("Windows.SystemToast.X").set_u32("Other", 1).unwrap();
        let mut names = Vec::new();
        app_keys(&CURRENT_USER.open(root).unwrap(), "", &mut names);
        names.sort();
        assert_eq!(names, ["Mine", "Off", "On", "Windows.SystemToast.X", r"{A}\b\c.exe"]);
        let mut all = Saved::new();
        hide_banners(root, &mut all, &names, |_| false);
        assert_eq!(key("On").get_u32(BANNER).unwrap(), 1, "원래 값을 남기지 못하면 바꾸지 않는다");
        all.clear();
        hide_banners(root, &mut all, &names, |_| true);
        hide_banners(root, &mut all, &names, |_| true);
        for name in ["On", "Off", r"{A}\b\c.exe"] {
            assert_eq!(key(name).get_u32(BANNER).unwrap(), 0);
        }
        assert!(key("Windows.SystemToast.X").get_u32(BANNER).is_err());
        key("Mine").set_u32(BANNER, 2).unwrap();
        assert!(show_banners(root, all).is_empty());
        assert_eq!(key("On").get_u32(BANNER).unwrap(), 1);
        assert_eq!(key("Off").get_u32(BANNER).unwrap(), 0);
        assert_eq!(key("Mine").get_u32(BANNER).unwrap(), 2, "그사이 직접 바꾼 값은 둔다");
        assert!(key(r"{A}\b\c.exe").get_u32(BANNER).is_err());
        CURRENT_USER.remove_tree(r"Software\RenewDeskTest").unwrap();
    }
    /// 이 컴퓨터의 알림을 읽는다. 내용은 찍지 않는다.
    #[test]
    #[ignore]
    fn reads_this_computer() {
        system::com();
        let l = UserNotificationListener::Current().unwrap();
        let t = Instant::now();
        let list = fetch(&l, &mut HashMap::new()).unwrap();
        println!("{}개, {:?}, 방해 금지 {}", list.len(), t.elapsed(), quiet());
        let mut apps: BTreeMap<&str, Vec<&Notice>> = BTreeMap::new();
        list.iter().for_each(|n| apps.entry(&n.app).or_default().push(n));
        for (app, l) in apps {
            println!("{app}: {}개, 누름 값 {}, 단추 {}, 그림 {}, 등록 {}, 아이콘 {}", l.len(), l.iter().filter(|n| !n.launch.args.is_empty()).count(),
                l.iter().filter(|n| !n.buttons.is_empty()).count(), l.iter().filter(|n| n.picture.is_some()).count(), activator(app).is_some(), crate::apps::app_icon(app).is_some());
        }
    }
}
