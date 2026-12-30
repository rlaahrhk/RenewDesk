//! 고정된 앱과 실행 중인 창 목록, 앱 전환.
use crate::{image, tray};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{collections::HashMap, sync::Mutex};
use windows::core::{w, Interface, BOOL, BSTR, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Security::{TOKEN_DUPLICATE, TOKEN_QUERY};
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_TargetParsingPath};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::*;
use windows::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, Default)]
struct Pin {
    id: String,
    name: String,
    lnk: String,
    target: String,
    args: String,
    aumid: String,
}

#[derive(Clone, Debug)]
struct Win {
    hwnd: isize,
    exe: String,
    /// 패키지 앱이면 실행에 쓸 수 있는 앱 ID
    package: String,
    /// 창이나 패키지에 지정된 앱 ID
    aumid: String,
}

#[derive(Clone, Serialize, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub active: bool,
    /// 앱이 작업 표시줄 아이콘에 단 작은 그림
    pub badge: Option<String>,
    pub windows: Vec<isize>,
    pub pinned: bool,
    #[serde(skip)]
    launch: String,
    /// 점프 목록과 메뉴에서 쓰는 정보. 창이 있으면 창의 것이 먼저다.
    #[serde(skip)]
    pub aumid: String,
    #[serde(skip)]
    pub exe: String,
    #[serde(skip)]
    pub packaged: bool,
}

static APPS: Mutex<Vec<App>> = Mutex::new(Vec::new());
/// 원본 → 이름, 아이콘, 읽은 때
static CACHE: Mutex<Option<HashMap<String, (String, Option<String>, Instant)>>> = Mutex::new(None);
/// 읽지 못한 아이콘이나 고정된 앱은 이만큼 지난 뒤 다시 읽는다. 로그인 직후에는 셸이 아직 준비되지 않았을 수 있다.
const AGAIN: Duration = Duration::from_secs(10);

fn aumid_of(store: &IPropertyStore) -> String {
    unsafe { store.GetValue(&PKEY_AppUserModel_ID) }
        .ok()
        .and_then(|v| BSTR::try_from(&v).ok())
        .map(|s| s.to_string())
        .unwrap_or_default()
}

fn read_pin(path: &Path) -> Option<Pin> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let lnk = path.to_string_lossy().to_string();
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(&lnk), STGM_READ).ok()?;
        let (mut target, mut args) = ([0u16; 1024], [0u16; 1024]);
        let _ = link.GetPath(&mut target, std::ptr::null_mut(), 0);
        let _ = link.GetArguments(&mut args);
        let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
        let mut pin = Pin {
            id: lnk.clone(),
            name: path.file_stem()?.to_string_lossy().to_string(),
            lnk,
            target: text(&target),
            args: text(&args),
            aumid: link.cast::<IPropertyStore>().map(|s| aumid_of(&s)).unwrap_or_default(),
        };
        if pin.name == "File Explorer" || pin.aumid == "Microsoft.Windows.Explorer" {
            pin.name = "파일 탐색기".into();
            pin.target = format!(r"{}\explorer.exe", std::env::var("WINDIR").unwrap_or(r"C:\Windows".into()));
        }
        Some(pin)
    }
}

/// 목록은 0.4초마다 만들지만 바로 가기는 거의 바뀌지 않으므로, 파일이 그대로면 앞서 읽은 것을 쓴다.
/// 읽지 못한 것과 파일이 아닌 앱은 `AGAIN`마다 다시 읽는다.
fn known_pin(source: &str, read: impl Fn() -> Option<Pin>) -> Option<Pin> {
    type Known = (Option<std::time::SystemTime>, Instant, Option<Pin>);
    static KNOWN: Mutex<Option<HashMap<String, Known>>> = Mutex::new(None);
    let modified = std::fs::metadata(source).and_then(|m| m.modified()).ok();
    if let Some((at, when, pin)) = KNOWN.lock().unwrap().get_or_insert_with(HashMap::new).get(source) {
        if *at == modified && ((modified.is_some() && pin.is_some()) || when.elapsed() < AGAIN) {
            return pin.clone();
        }
    }
    let pin = read();
    KNOWN.lock().unwrap().get_or_insert_with(HashMap::new).insert(source.into(), (modified, Instant::now(), pin.clone()));
    pin
}
fn link_pin(path: &Path) -> Option<Pin> {
    known_pin(&path.to_string_lossy(), || read_pin(path))
}

/// 바로 가기의 이름과 앱 ID.
pub fn link_app(link: &Path) -> Option<(String, String)> {
    read_pin(link).map(|p| (p.name, p.aumid))
}

/// 바로 가기가 가리키는 경로.
pub fn link_target(link: &Path) -> Option<String> {
    read_pin(link).map(|p| p.target).filter(|t| !t.is_empty())
}

/// 바에 고정한 앱. Windows 작업 표시줄의 고정에서 뺀 것을 빼고, 바에서 직접 고정한 것을 뒤에 붙인다.
fn pins() -> Vec<Pin> {
    let s = crate::settings::get();
    let mut list: Vec<Pin> = windows_pins().into_iter().filter(|p| !s.bar_unpins.contains(&p.id)).collect();
    // 바에서 고정한 뒤 Windows에도 고정한 앱이 두 번 나오지 않게 한다.
    let own: Vec<Pin> = s.bar_pins.iter().filter(|source| !list.iter().any(|p| p.id == **source)).filter_map(|source| own_pin(source)).collect();
    list.extend(own);
    list
}

const APPS_FOLDER: &str = r"shell:AppsFolder\";

fn own_pin(source: &str) -> Option<Pin> {
    known_pin(source, || read_own(source))
}
fn read_own(source: &str) -> Option<Pin> {
    let mut pin = Pin { id: source.into(), lnk: source.into(), ..Default::default() };
    match source.strip_prefix(APPS_FOLDER) {
        Some(id) => {
            let item: IShellItem2 = unsafe { SHCreateItemFromParsingName(&HSTRING::from(source), None) }.ok()?;
            pin.aumid = id.into();
            pin.target = unsafe { item.GetString(&PKEY_Link_TargetParsingPath).map(|s| { let t = s.to_string().unwrap_or_default(); CoTaskMemFree(Some(s.0 as *const _)); t }) }.unwrap_or_default();
            pin.name = shell_name(source)?;
        }
        None => {
            if !Path::new(source).is_file() {
                return None;
            }
            pin.target = source.into();
            pin.name = describe_exe(source).0;
        }
    }
    Some(pin)
}

/// 고정하거나 뺀 뒤의 `bar_pins`와 `bar_unpins`. 저장은 화면이 한다.
pub fn toggle_pin(id: &str) -> Option<(Vec<String>, Vec<String>)> {
    let (app, s) = (find(id)?, crate::settings::get());
    let (mut own, mut hidden) = (s.bar_pins, s.bar_unpins);
    if app.pinned {
        own.retain(|p| *p != app.id);
        if windows_pins().iter().any(|p| p.id == app.id) && !hidden.contains(&app.id) {
            hidden.push(app.id);
        }
        return Some((own, hidden));
    }
    // 바에서 뺐던 Windows 고정이면 원래 자리로 되돌린다.
    let win = Win { hwnd: 0, exe: app.exe.clone(), package: String::new(), aumid: app.aumid.clone() };
    match windows_pins().iter().find(|p| hidden.contains(&p.id) && matches(p, &win)) {
        Some(pin) => hidden.retain(|p| *p != pin.id),
        // 실행 파일 자리는 업데이트하면 바뀔 수 있어 시작 메뉴에 등록된 앱이면 그쪽을 쓴다.
        None => {
            let listed = format!("{APPS_FOLDER}{}", app.aumid);
            let source = if !app.aumid.is_empty() && own_pin(&listed).is_some() { listed } else { app.launch };
            if !own.contains(&source) { own.push(source) }
        }
    }
    Some((own, hidden))
}

/// Windows가 점프 목록을 저장할 때 썼을 앱 ID 후보. 앞의 것이 더 확실하다.
pub fn list_ids(app: &App) -> Vec<String> {
    let mut ids = vec![app.aumid.clone()];
    if app.exe.to_lowercase().ends_with(r"\explorer.exe") {
        ids.push("Microsoft.Windows.Explorer".into());
    }
    if !app.packaged {
        ids.extend(folder_id(&app.exe));
        ids.push(app.exe.clone());
    }
    ids.retain(|id| !id.is_empty());
    ids.dedup();
    ids
}

/// 앱 ID를 정하지 않은 프로그램은 경로가 ID가 되고, 잘 알려진 폴더는 GUID로 바뀐다.
fn folder_id(exe: &str) -> Option<String> {
    [FOLDERID_ProgramFilesX64, FOLDERID_ProgramFilesX86, FOLDERID_System, FOLDERID_Windows].iter().find_map(|id| unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let folder = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        let folder = folder?;
        let inside = exe.get(..folder.len()).is_some_and(|start| start.eq_ignore_ascii_case(&folder)) && exe[folder.len()..].starts_with('\\');
        inside.then(|| format!("{{{id:?}}}{}", &exe[folder.len()..]))
    })
}

/// 작업 표시줄에 고정된 항목. 스토어 앱은 바로 가기 파일 없이 앱 ID로만 고정된다. 파일이 고정 폴더 밖에 있을 수도 있다.
#[derive(Clone, Debug)]
enum Fixed {
    Link(PathBuf),
    App(Pin),
}

/// 고정 목록에서 항목의 셸 주소(ITEMIDLIST)를 차례로 꺼낸다. 항목은 0, 길이 4바이트, 주소로 되어 있고 0xFF로 끝난다.
fn split_favorites(mut data: &[u8]) -> Option<Vec<&[u8]>> {
    let mut found = Vec::new();
    loop {
        match data.split_first()? {
            (0xFF, _) => return Some(found),
            (0, rest) => {
                let (len, rest) = rest.split_first_chunk::<4>()?;
                let len = u32::from_le_bytes(*len) as usize;
                let list = rest.get(..len)?;
                if !is_id_list(list) {
                    return None;
                }
                found.push(list);
                data = &rest[len..];
            }
            _ => return None,
        }
    }
}

/// 길이가 앞에 붙은 조각들이 버퍼 안에서 0으로 끝나는지. 깨진 값을 셸에 넘기지 않게 한다.
fn is_id_list(mut data: &[u8]) -> bool {
    while let Some((len, _)) = data.split_first_chunk::<2>() {
        match u16::from_le_bytes(*len) as usize {
            0 => return true,
            1 => return false,
            len => match data.get(len..) {
                Some(rest) => data = rest,
                None => return false,
            },
        }
    }
    false
}

fn read_fixed(list: &[u8]) -> Option<Fixed> {
    unsafe {
        let item: IShellItem = SHCreateItemFromIDList(list.as_ptr() as *const _).ok()?;
        let text = |kind| {
            let raw = item.GetDisplayName(kind).ok()?;
            let s = raw.to_string().ok();
            CoTaskMemFree(Some(raw.0 as *const _));
            s
        };
        if let Some(path) = text(SIGDN_FILESYSPATH) {
            return Some(Fixed::Link(path.into()));
        }
        own_pin(&format!("{APPS_FOLDER}{}", text(SIGDN_PARENTRELATIVEPARSING)?)).map(Fixed::App)
    }
}

/// Windows의 고정 목록. 읽을 수 없는 형식이면 비어 있다.
fn favorites(data: &[u8]) -> Vec<Fixed> {
    static LAST: Mutex<Option<(Vec<u8>, Vec<Fixed>, bool, Instant)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap();
    if let Some((known, list, whole, at)) = &*last {
        if known == data && (*whole || at.elapsed() < AGAIN) {
            return list.clone();
        }
    }
    let lists = split_favorites(data).unwrap_or_default();
    let found: Vec<Fixed> = lists.iter().filter_map(|l| read_fixed(l)).collect();
    *last = Some((data.to_vec(), found.clone(), found.len() == lists.len(), Instant::now()));
    found
}

/// Windows 작업 표시줄에 고정된 순서대로 돌려준다.
fn windows_pins() -> Vec<Pin> {
    let dir = Path::new(&std::env::var_os("APPDATA").unwrap_or_default())
        .join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let order = windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband")
        .and_then(|k| k.get_value("Favorites"))
        .map(|v| v.to_vec())
        .unwrap_or_default();
    let fixed = favorites(&order);
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let place = |file: &str| fixed.iter().position(|f| matches!(f, Fixed::Link(p) if name(p) == file));
    let mut list: Vec<(usize, Pin)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|e| {
            // 목록을 읽지 못해도 파일 이름이 나오는 차례로 순서를 맞춘다.
            let raw = || {
                let file: Vec<u8> = e.file_name().to_string_lossy().encode_utf16().flat_map(u16::to_le_bytes).collect();
                order.windows(file.len()).position(|w| w == file).map(|at| fixed.len() + at)
            };
            let at = place(&name(&e.path())).or_else(raw).unwrap_or(usize::MAX);
            Some((at, link_pin(&e.path())?))
        })
        .collect();
    let here: Vec<String> = list.iter().map(|(_, p)| name(Path::new(&p.lnk))).collect();
    list.extend(fixed.iter().enumerate().filter_map(|(at, f)| match f {
        Fixed::App(pin) => Some((at, pin.clone())),
        Fixed::Link(path) if here.contains(&name(path)) => None,
        // 시작 메뉴처럼 다른 폴더에 있는 바로 가기를 가리키는 고정도 있다.
        Fixed::Link(path) if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) => path.is_file().then(|| link_pin(path)).flatten().map(|p| (at, p)),
        Fixed::Link(path) => own_pin(&path.to_string_lossy()).map(|p| (at, p)),
    }));
    list.sort_by_key(|(at, _)| *at);
    list.into_iter().map(|(_, p)| p).collect()
}

unsafe extern "system" fn collect(hwnd: HWND, out: LPARAM) -> BOOL {
    (*(out.0 as *mut Vec<HWND>)).push(hwnd);
    true.into()
}

fn is_app_window(h: HWND) -> bool {
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        IsWindowVisible(h).as_bool()
            && cloaked == 0
            && ex & WS_EX_TOOLWINDOW.0 == 0
            && (!owned || ex & WS_EX_APPWINDOW.0 != 0)
            && GetWindowTextLengthW(h) > 0
    }
}

fn describe(h: HWND) -> Option<Win> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == std::process::id() {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let exe = if ok { String::from_utf16_lossy(&buf[..len as usize]) } else { String::new() };
        let mut len = buf.len() as u32;
        let packaged = GetApplicationUserModelId(process, &mut len, Some(PWSTR(buf.as_mut_ptr()))) == ERROR_SUCCESS;
        let mut package = if packaged { String::from_utf16_lossy(&buf[..len as usize - 1]) } else { String::new() };
        let _ = CloseHandle(process);
        let mut aumid =
            SHGetPropertyStoreForWindow::<IPropertyStore>(h).map(|s| aumid_of(&s)).unwrap_or_default();
        if exe.to_lowercase().ends_with(r"\applicationframehost.exe") {
            package = aumid.clone();
        }
        if aumid.is_empty() {
            aumid = package.clone();
        }
        (!exe.is_empty()).then_some(Win { hwnd: h.0 as isize, exe, package, aumid })
    }
}

fn windows_in_z_order() -> Vec<Win> {
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize));
    }
    all.into_iter().filter(|h| is_app_window(*h)).filter_map(describe).collect()
}

fn same_id(pin: &Pin, win: &Win) -> bool {
    !pin.aumid.is_empty() && (pin.aumid == win.aumid || pin.aumid == win.package)
}

/// 창이 속한 고정. 앱 ID가 같은 것이 먼저다. 브라우저로 설치한 웹 앱은 실행 파일이 브라우저와 같다.
fn pin_of<'a>(pins: &'a [Pin], win: &Win) -> Option<&'a Pin> {
    pins.iter().find(|p| same_id(p, win)).or_else(|| pins.iter().find(|p| matches(p, win)))
}

fn matches(pin: &Pin, win: &Win) -> bool {
    let (exe, target) = (win.exe.to_lowercase(), pin.target.to_lowercase());
    if (!target.is_empty() && exe == target) || same_id(pin, win) {
        return true;
    }
    // Discord처럼 바깥 폴더의 실행기가 하위 폴더의 같은 이름(또는 인자로 준) 파일을 여는 경우
    let (Some(file), Some(dir)) = (exe.rsplit('\\').next(), target.rsplit_once('\\').map(|x| x.0)) else {
        return false;
    };
    (target.ends_with(&format!("\\{file}")) || pin.args.to_lowercase().contains(file)) && exe.starts_with(&format!("{dir}\\"))
}

pub fn file_description(exe: &str) -> Option<String> {
    unsafe {
        let path = HSTRING::from(exe);
        let size = GetFileVersionInfoSizeW(&path, None);
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr() as *mut _).ok()?;
        let (mut ptr, mut len) = (std::ptr::null_mut(), 0u32);
        VerQueryValueW(data.as_ptr() as *const _, w!(r"\VarFileInfo\Translation"), &mut ptr, &mut len).ok().ok()?;
        if len < 4 {
            return None;
        }
        let (lang, page) = (*(ptr as *const u16), *(ptr as *const u16).add(1));
        let key = HSTRING::from(format!(r"\StringFileInfo\{lang:04x}{page:04x}\FileDescription"));
        VerQueryValueW(data.as_ptr() as *const _, &key, &mut ptr, &mut len).ok().ok()?;
        PCWSTR(ptr as *const u16).to_string().ok().filter(|s| !s.trim().is_empty())
    }
}

fn shell_name(path: &str) -> Option<String> {
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let raw = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let name = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        name
    }
}

/// 읽는 동안에는 잠그지 않는다. 느린 네트워크 파일 하나 때문에 앱 목록과 창 전환기까지 멈추지 않게 한다.
fn cached(source: &str, name: impl Fn() -> String) -> (String, Option<String>) {
    let known = CACHE.lock().unwrap().get_or_insert_with(HashMap::new).get(source).cloned();
    let fresh = known.as_ref().is_some_and(|(_, icon, at)| icon.is_some() || at.elapsed() < AGAIN);
    let (old, mut icon, mut at) = known.unwrap_or_else(|| (String::new(), None, Instant::now()));
    if fresh && !old.is_empty() {
        return (old, icon);
    }
    // 아이콘만 먼저 읽은 것(검색, 시작 화면)에는 이름이 비어 있다.
    let name = Some(name()).filter(|n| !n.is_empty()).unwrap_or(old);
    if !fresh {
        (icon, at) = (image::icon(source), Instant::now());
    }
    CACHE.lock().unwrap().get_or_insert_with(HashMap::new).insert(source.into(), (name.clone(), icon.clone(), at));
    (name, icon)
}

/// 실행 파일의 이름과 아이콘. 설명이 없으면 파일 이름을 쓴다.
pub fn describe_exe(exe: &str) -> (String, Option<String>) {
    cached(exe, || {
        let stem = || Path::new(exe).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        file_description(exe).unwrap_or_else(stem)
    })
}

pub fn refresh() -> Vec<App> {
    let foreground = unsafe { GetForegroundWindow() }.0 as isize;
    let mut apps: Vec<App> = Vec::new();
    let pins = pins();
    for pin in &pins {
        let source = if pin.name == "파일 탐색기" { &pin.target } else { &pin.lnk };
        let (name, icon) = cached(source, || pin.name.clone());
        let packaged = pin.target.is_empty() && !pin.aumid.is_empty();
        apps.push(App { id: pin.id.clone(), name, icon, active: false, badge: None, windows: vec![], pinned: true, launch: pin.lnk.clone(), aumid: pin.aumid.clone(), exe: pin.target.clone(), packaged });
    }
    let mut wins = windows_in_z_order();
    // 새 창은 핸들 순서로 붙여서 z 순서가 바뀌어도 아이콘 자리가 흔들리지 않게 한다.
    let previous: Vec<String> = APPS.lock().unwrap().iter().map(|a| a.id.clone()).collect();
    let z: Vec<isize> = wins.iter().map(|w| w.hwnd).collect();
    let id_of = |w: &Win| if w.package.is_empty() { w.exe.to_lowercase() } else { w.package.clone() };
    wins.sort_by_key(|w| (previous.iter().position(|p| *p == id_of(w)).unwrap_or(usize::MAX), w.hwnd));
    for win in &wins {
        let id = match pin_of(&pins, win) {
            Some(p) => p.id.clone(),
            None => id_of(win),
        };
        let index = apps.iter().position(|a| a.id == id).unwrap_or_else(|| {
            let source =
                if win.package.is_empty() { win.exe.clone() } else { format!(r"shell:AppsFolder\{}", win.package) };
            let (name, icon) = cached(&source, || {
                let stem = Path::new(&win.exe).file_stem().map(|s| s.to_string_lossy().to_string());
                if win.package.is_empty() { file_description(&win.exe) } else { shell_name(&source) }
                    .or(stem)
                    .unwrap_or_default()
            });
            apps.push(App { id, name, icon, active: false, badge: None, windows: vec![], pinned: false, launch: source, aumid: String::new(), exe: String::new(), packaged: false });
            apps.len() - 1
        });
        let app = &mut apps[index];
        app.windows.push(win.hwnd);
        if app.windows.len() == 1 {
            app.exe = win.exe.clone();
            app.packaged = !win.package.is_empty();
            if !win.aumid.is_empty() {
                app.aumid = win.aumid.clone();
            }
        }
        apps[index].active |= win.hwnd == foreground;
    }
    for app in &mut apps {
        app.windows.sort_by_key(|h| z.iter().position(|x| x == h));
        app.badge = tray::badge(&app.windows);
    }
    *APPS.lock().unwrap() = apps.clone();
    apps
}

pub fn find(id: &str) -> Option<App> {
    APPS.lock().unwrap().iter().find(|a| a.id == id).cloned()
}

/// Windows 시작 메뉴나 검색이 앞에 떠 있는지.
pub fn windows_start_open() -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(process);
        let exe = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
        ok && [r"\searchhost.exe", r"\startmenuexperiencehost.exe"].iter().any(|name| exe.ends_with(name))
    }
}

/// 켠 뒤에 바뀐 환경 변수(PATH 등)를 받아 온다. 탐색기와 달리 저절로 바뀌지 않아, 여는 앱이 옛 값을 물려받는다.
pub fn fresh_environment() {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY | TOKEN_DUPLICATE, &mut token).is_err() {
            return;
        }
        let mut block = std::ptr::null_mut();
        if CreateEnvironmentBlock(&mut block, Some(token), false).is_ok() {
            let mut at = block as *const u16;
            while *at != 0 {
                let line = PCWSTR(at);
                at = at.add(line.len() + 1);
                let Ok(line) = line.to_string() else { continue };
                // "=C:=..."처럼 =로 시작하는 것은 셸이 안에서만 쓰는 값이다.
                if let Some((name, value)) = line.split_once('=').filter(|(name, _)| !name.is_empty()) {
                    if std::env::var(name).as_deref() != Ok(value) {
                        std::env::set_var(name, value);
                    }
                }
            }
            let _ = DestroyEnvironmentBlock(block);
        }
        let _ = CloseHandle(token);
    }
}

/// 프로그램을 시작할 폴더. 자기 폴더의 파일을 찾는 프로그램이 있다. 바로 가기는 안에 적힌 폴더를 쓴다.
fn home_of(target: &str) -> Option<&Path> {
    let path = Path::new(target);
    let link = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"));
    (path.is_absolute() && !link && path.is_file()).then(|| path.parent()).flatten()
}

pub fn launch(target: &str) {
    fresh_environment();
    let folder = home_of(target).map(HSTRING::from);
    let folder = folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr()));
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(target), None, folder, SW_SHOWNORMAL);
    }
}

/// 빈 입력을 보내 이 프로세스가 전경 창을 바꿀 권한을 얻는다.
pub fn claim_foreground() {
    unsafe { SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32) };
}

fn focus(hwnd: HWND) {
    claim_foreground();
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// 작업 표시줄 버튼과 같은 동작: 실행, 앞으로, 최소화, 여러 창 순환.
pub fn activate(id: &str) {
    let Some(app) = find(id) else { return };
    let foreground = unsafe { GetForegroundWindow() }.0 as isize;
    match app.windows.as_slice() {
        [] => launch(&app.launch),
        [only] if *only == foreground => unsafe {
            let _ = ShowWindowAsync(HWND(*only as *mut _), SW_MINIMIZE);
        },
        list if list.contains(&foreground) => focus(HWND(list[list.len() - 1] as *mut _)),
        list => focus(HWND(list[0] as *mut _)),
    }
}

/// 앱 ID가 같은 창을 앞으로 가져온다. 창이 없으면 앱을 연다.
pub fn show_app(aumid: &str) {
    match windows_in_z_order().iter().find(|w| w.aumid == aumid || w.package == aumid) {
        Some(win) => focus(HWND(win.hwnd as *mut _)),
        None => launch_installed(aumid),
    }
}

/// 앱 ID나 실행 파일이 맞는 가장 앞의 창과 그 실행 파일
pub fn window_of(fits: impl Fn(&str, &str) -> bool) -> Option<(isize, String)> {
    windows_in_z_order().into_iter().find(|w| fits(&w.aumid, &w.exe) || fits(&w.package, &w.exe)).map(|w| (w.hwnd, w.exe))
}

/// 실행 파일이 같은 창을 앞으로 가져온다. 트레이에 숨어 창이 없으면 다시 실행해 창을 띄운다.
pub fn show_exe(exe: &str) {
    match windows_in_z_order().iter().find(|w| w.exe.eq_ignore_ascii_case(exe)) {
        Some(win) => focus(HWND(win.hwnd as *mut _)),
        None => launch(exe),
    }
}

pub fn open_new(id: &str) {
    if let Some(app) = find(id) {
        launch(&app.launch);
    }
}

#[derive(Clone, Serialize)]
pub struct OpenWindow {
    pub hwnd: isize,
    title: String,
    app: String,
    icon: Option<String>,
    pub minimized: bool,
}

/// 앞에 나온 차례로 적어 둔 창. 최소화하면 z 순서로는 맨 뒤로 가므로(전체 화면 게임 등) 따로 적는다.
static RECENT: Mutex<Vec<isize>> = Mutex::new(Vec::new());
/// 창을 바꾸는 동안 잠깐 앞에 나오는 다른 창은 쓴 것으로 치지 않는다. (끝나는 때, 고른 창)
static MOVING: Mutex<Option<(Instant, isize)>> = Mutex::new(None);
const SETTLE: Duration = Duration::from_millis(500);

fn to_front(list: &mut Vec<isize>, hwnd: isize) {
    list.retain(|h| *h != hwnd);
    list.insert(0, hwnd);
    // 닫힌 창과 목록에 나오지 않는 작은 창이 끝없이 쌓이지 않게 한다.
    list.truncate(200);
}

/// 창이 앞에 나왔다. 대화 상자는 주인 창을 쓴 것으로 본다.
fn used(hwnd: HWND) {
    let root = unsafe { GetAncestor(hwnd, GA_ROOTOWNER) }.0 as isize;
    if root == 0 || MOVING.lock().unwrap().is_some_and(|(until, chosen)| Instant::now() < until && chosen != root) {
        return;
    }
    to_front(&mut RECENT.lock().unwrap(), root);
}

/// 앞에 나오는 창을 지켜본다.
pub fn watch_recent() {
    unsafe extern "system" fn changed(_: HWINEVENTHOOK, _: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
        used(hwnd);
    }
    std::thread::spawn(|| unsafe {
        used(GetForegroundWindow());
        let hook = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(changed), 0, 0, WINEVENT_OUTOFCONTEXT);
        if hook.is_invalid() {
            return eprintln!("창을 쓴 차례를 지켜보지 못했습니다.");
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    });
}

/// 쓴 적이 있는 창을 최근 차례로 앞에 두고, 나머지는 원래 차례대로 뒤에 둔다.
fn by_recent(all: &mut [HWND], recent: &[isize], foreground: HWND) {
    all.sort_by_key(|h| (*h != foreground, recent.iter().position(|r| *r == h.0 as isize).unwrap_or(usize::MAX)));
}

/// 최근에 쓴 순서의 창 목록. 지금 쓰는 창이 맨 앞이다.
pub fn open_windows() -> Vec<OpenWindow> {
    let apps = refresh();
    let foreground = unsafe { GetForegroundWindow() };
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut all as *mut _ as isize));
    }
    by_recent(&mut all, &RECENT.lock().unwrap(), foreground);
    all.into_iter()
        .filter_map(|h| {
            let hwnd = h.0 as isize;
            apps.iter().find(|a| a.windows.contains(&hwnd)).map(|a| describe_open(a, hwnd))
        })
        .collect()
}

fn describe_open(app: &App, hwnd: isize) -> OpenWindow {
    let h = HWND(hwnd as *mut _);
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, &mut buf) } as usize;
    OpenWindow {
        hwnd,
        title: String::from_utf16_lossy(&buf[..n]),
        app: app.name.clone(),
        icon: app.icon.clone(),
        minimized: unsafe { IsIconic(h) }.as_bool(),
    }
}

/// 바에 있는 앱 하나의 창. 방금 닫힌 창은 뺀다.
pub fn windows_of(id: &str) -> Vec<OpenWindow> {
    let Some(app) = find(id) else { return Vec::new() };
    app.windows.iter().filter(|h| unsafe { IsWindow(Some(HWND(**h as *mut _))) }.as_bool()).map(|h| describe_open(&app, *h)).collect()
}

#[derive(Clone, Serialize)]
pub struct Installed {
    pub id: String,
    pub name: String,
}

/// 시작 메뉴에 있는 앱. 웹 링크와 제거 프로그램은 뺀다.
pub fn installed() -> Vec<Installed> {
    let mut found = Vec::new();
    unsafe {
        let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(w!("shell:AppsFolder"), None) else {
            return found;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return found };
        let text = |item: &IShellItem, kind| {
            let raw = item.GetDisplayName(kind).ok()?;
            let s = raw.to_string().ok();
            CoTaskMemFree(Some(raw.0 as *const _));
            s
        };
        let mut next = [None];
        while items.Next(&mut next, None).is_ok() {
            let Some(item) = next[0].take() else { break };
            let (Some(name), Some(id)) = (text(&item, SIGDN_NORMALDISPLAY), text(&item, SIGDN_PARENTRELATIVEPARSING))
            else {
                continue;
            };
            let lower = name.to_lowercase();
            if !id.starts_with("http") && !lower.contains("uninstall") && !lower.ends_with(" 제거") {
                found.push(Installed { id, name });
            }
        }
    }
    found
}

pub fn app_icon(id: &str) -> Option<String> {
    cached(&format!(r"shell:AppsFolder\{id}"), String::new).1
}

pub fn file_icon(path: &str) -> Option<String> {
    cached(path, String::new).1
}

pub fn open_file(path: &str) {
    claim_foreground();
    launch(path);
}

/// 웹 주소만 연다.
pub fn open_url(url: &str) {
    if url.starts_with("https://") || url.starts_with("http://") {
        claim_foreground();
        launch(url);
    }
}

pub fn launch_installed(id: &str) {
    claim_foreground();
    launch(&format!(r"shell:AppsFolder\{id}"));
}

/// 주소에 넣을 수 있게 UTF-8 바이트 단위로 바꾼다.
fn percent_encode(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

pub fn search_web(query: &str) {
    claim_foreground();
    launch(&search_url(&crate::settings::get().search_engine, query));
}

fn search_url(engine: &str, query: &str) -> String {
    let base = match engine {
        "naver" => "https://search.naver.com/search.naver?query=",
        "daum" => "https://search.daum.net/search?q=",
        "bing" => "https://www.bing.com/search?q=",
        "duckduckgo" => "https://duckduckgo.com/?q=",
        _ => "https://www.google.com/search?q=",
    };
    format!("{base}{}", percent_encode(query))
}

pub fn switch_to(hwnd: isize) {
    *MOVING.lock().unwrap() = Some((Instant::now() + SETTLE, hwnd));
    to_front(&mut RECENT.lock().unwrap(), hwnd);
    focus(HWND(hwnd as *mut _));
}

pub fn close(hwnd: isize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

pub fn close_all(id: &str) {
    for h in find(id).map(|a| a.windows).unwrap_or_default() {
        close(h);
    }
}

pub fn press(keys: &[VIRTUAL_KEY]) {
    let key = |k: &VIRTUAL_KEY, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: flags, ..Default::default() } },
    };
    let mut seq: Vec<INPUT> = keys.iter().map(|k| key(k, KEYBD_EVENT_FLAGS(0))).collect();
    seq.extend(keys.iter().rev().map(|k| key(k, KEYEVENTF_KEYUP)));
    unsafe { SendInput(&seq, size_of::<INPUT>() as i32) };
}

#[cfg(test)]
mod tests {
    use super::*;
    fn win(exe: &str, aumid: &str) -> Win {
        Win { hwnd: 1, exe: exe.into(), package: String::new(), aumid: aumid.into() }
    }
    #[test]
    fn minimized_game_stays_next_in_line() {
        let h = |n: isize| HWND(n as *mut _);
        let mut recent = vec![];
        for n in [1, 2, 3, 2] {
            to_front(&mut recent, n);
        }
        // 게임(3)이 최소화되어 z 순서로는 맨 뒤이고, 4는 아직 쓴 적이 없다.
        let mut all = [2, 4, 1, 3].map(h);
        by_recent(&mut all, &recent, h(2));
        assert_eq!(all, [2, 3, 1, 4].map(h));
        by_recent(&mut all, &recent, h(4));
        assert_eq!(all[0], h(4), "적히기 전이라도 지금 쓰는 창이 맨 앞이다");
    }
    #[test]
    fn name_is_read_even_if_icon_came_first() {
        crate::system::com();
        let exe = format!(r"{}\System32\notepad.exe", std::env::var("WINDIR").unwrap());
        assert_eq!(cached(&exe, String::new).0, "");
        assert_eq!(cached(&exe, || "메모장".into()).0, "메모장");
        assert_eq!(cached(&exe, String::new).0, "메모장", "이름 없이 다시 물어도 지우지 않는다");
    }
    #[test]
    fn programs_start_in_their_own_folder() {
        let windir = std::env::var("WINDIR").unwrap();
        assert_eq!(home_of(&format!(r"{windir}\explorer.exe")), Some(Path::new(&windir)));
        for other in ["ms-settings:", "https://example.com/", r"shell:AppsFolder\App", r"C:\없는 폴더\a.exe"] {
            assert_eq!(home_of(other), None);
        }
    }
    #[test]
    fn environment_is_read_again() {
        std::env::set_var("OS", "옛 값");
        fresh_environment();
        assert_eq!(std::env::var("OS").as_deref(), Ok("Windows_NT"));
    }
    #[test]
    fn search_url_follows_engine_and_encodes_query() {
        assert_eq!(search_url("naver", "a&b"), "https://search.naver.com/search.naver?query=a%26b");
        assert!(search_url("?", "a").starts_with("https://www.google.com/"));
    }
    #[test]
    fn pin_matches_same_exe_ignoring_case() {
        let pin = Pin { target: r"C:\Edge\msedge.exe".into(), ..Default::default() };
        assert!(matches(&pin, &win(r"c:\edge\MSEDGE.exe", "")));
        assert!(!matches(&pin, &win(r"C:\other\app.exe", "")));
    }
    #[test]
    fn pin_matches_squirrel_apps() {
        let pin = Pin {
            target: r"C:\Discord\Update.exe".into(),
            args: "--processStart Discord.exe".into(),
            ..Default::default()
        };
        assert!(matches(&pin, &win(r"C:\Discord\app-1.0\Discord.exe", "")));
        assert!(!matches(&pin, &win(r"C:\Fake\Discord.exe", "")));
    }
    #[test]
    fn pin_matches_same_name_in_subfolder_only() {
        let pin = Pin { target: r"C:\Discord\Discord.exe".into(), ..Default::default() };
        assert!(matches(&pin, &win(r"C:\Discord\app-1.0\Discord.exe", "")));
        assert!(!matches(&pin, &win(r"C:\Discord\app-1.0\Helper.exe", "")));
        assert!(!matches(&pin, &win(r"C:\Other\Discord.exe", "")));
    }
    #[test]
    fn web_query_is_encoded() {
        assert_eq!(percent_encode("가 a&b"), "%EA%B0%80%20a%26b");
    }
    #[test]
    fn known_folders_become_ids() {
        let windows = std::env::var("WINDIR").unwrap();
        assert_eq!(folder_id(&format!(r"{windows}\notepad.exe")).unwrap(), r"{F38BF404-1D43-42F2-9305-67DE0B28FC23}\notepad.exe");
        assert_eq!(folder_id(r"D:\tools\a.exe"), None);
    }
    #[test]
    fn favorites_are_split_into_lists() {
        let data = [0, 6, 0, 0, 0, 4, 0, 9, 9, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0xFF, 1, 2];
        assert_eq!(split_favorites(&data).unwrap(), [&[4, 0, 9, 9, 0, 0][..], &[0, 0][..]]);
        assert_eq!(split_favorites(&[0xFF]).unwrap(), Vec::<&[u8]>::new());
        // 중간에 잘렸거나, 길이가 버퍼를 넘거나, 모르는 형식
        assert!(split_favorites(&data[..18]).is_none());
        assert!(split_favorites(&[0, 200, 0, 0, 0, 4, 0]).is_none());
        assert!(split_favorites(&[0, 4, 0, 0, 0, 9, 0, 0, 0, 0xFF]).is_none());
        assert!(split_favorites(&[0, 2, 0, 0, 0, 1, 0, 0xFF]).is_none());
        assert!(split_favorites(&[7]).is_none());
        assert!(split_favorites(&[]).is_none());
    }
    #[test]
    fn app_id_wins_over_the_browser_exe() {
        let exe = r"C:\Chrome\chrome.exe";
        let browser = Pin { id: "browser".into(), target: exe.into(), aumid: "Chrome".into(), ..Default::default() };
        let site = Pin { id: "site".into(), target: r"C:\Chrome\chrome_proxy.exe".into(), aumid: "Chrome._crx_a".into(), ..Default::default() };
        let pins = [browser, site];
        assert_eq!(pin_of(&pins, &win(exe, "Chrome._crx_a")).unwrap().id, "site");
        assert_eq!(pin_of(&pins, &win(exe, "Chrome")).unwrap().id, "browser");
        assert_eq!(pin_of(&pins, &win(exe, "")).unwrap().id, "browser");
    }
    #[test]
    fn store_pin_matches_the_package_id() {
        let pin = Pin { aumid: "A_1!App".into(), ..Default::default() };
        assert!(matches(&pin, &Win { package: "A_1!App".into(), ..win(r"C:\a.exe", "other") }));
        assert!(!matches(&pin, &win(r"C:\a.exe", "")));
    }
    /// 이 PC에 고정된 앱을 모두 찾는지 본다.
    #[test]
    #[ignore]
    fn real_pins_are_all_found() {
        crate::system::com();
        let key = windows_registry::CURRENT_USER.open(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband").unwrap();
        let data = key.get_value("Favorites").unwrap().to_vec();
        let lists = split_favorites(&data).unwrap();
        println!("목록 {}개, 읽음 {}개", lists.len(), favorites(&data).len());
        for f in favorites(&data) {
            println!("  {}", match f { Fixed::Link(p) => format!("파일 {} 있음 {}", p.file_name().unwrap().to_string_lossy(), p.exists()), Fixed::App(p) => format!("앱 {}", p.aumid) });
        }
        for p in windows_pins() {
            println!("고정 {} / 아이콘 {}", p.name, image::icon(&p.lnk).is_some());
        }
        assert_eq!(windows_pins().len(), lists.len());
        let now = Instant::now();
        windows_pins();
        println!("다시 읽기 {:?}", now.elapsed());
    }
    #[test]
    fn unchanged_links_are_read_once() {
        let file = std::env::temp_dir().join(format!("renewdesk-pin-{}.lnk", std::process::id()));
        let source = file.to_string_lossy().to_string();
        let reads = std::cell::Cell::new(0);
        let read = || known_pin(&source, || { reads.set(reads.get() + 1); Some(Pin { name: reads.get().to_string(), ..Default::default() }) }).unwrap().name;
        std::fs::write(&file, "1").unwrap();
        assert_eq!((read(), read()), ("1".into(), "1".into()));
        let later = std::time::SystemTime::now() + Duration::from_secs(5);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(later).unwrap();
        assert_eq!(read(), "2", "파일이 바뀌면 다시 읽는다");
        std::fs::remove_file(&file).unwrap();
        assert_eq!(read(), "3");
    }
    #[test]
    #[ignore = "이 PC의 창과 고정을 읽는다"]
    fn real_refresh_is_cheap() {
        crate::system::com();
        let before = refresh();
        let now = Instant::now();
        for _ in 0..20 {
            assert_eq!(refresh().iter().map(|a| &a.id).collect::<Vec<_>>(), before.iter().map(|a| &a.id).collect::<Vec<_>>());
        }
        println!("한 번에 {:?}", now.elapsed() / 20);
    }
    #[test]
    fn empty_pin_matches_nothing() {
        assert!(!matches(&Pin::default(), &win(r"C:\a.exe", "")));
    }
}
