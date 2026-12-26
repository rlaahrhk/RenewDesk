//! 앱 아이콘의 우클릭 메뉴: Windows 점프 목록(고정·최근·작업) 읽기와 실행, 창과 앱 관리.
#![allow(non_snake_case)]
use crate::{apps, files, image};
use serde::Serialize;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};
use windows::core::{w, Interface, BSTR, GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::Common::IObjectCollection;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// 최근·자주 쓰는 항목을 분류마다 이만큼 보인다.
const MOST: usize = 12;
/// 응답이 없는 네트워크 파일 때문에 메뉴가 늦어지지 않게, 이보다 오래 걸리면 목록 없이 연다.
const PATIENCE: Duration = Duration::from_millis(1500);
/// 아이콘은 이만큼만 기다리고, 늦는 것은 기본 그림으로 보인다.
const ICON_PATIENCE: Duration = Duration::from_millis(400);

/* ---------- 공개 문서가 없는 점프 목록 인터페이스. 모르는 Windows 버전이면 IID가 맞지 않아 목록만 빠진다. ---------- */

const AUTOMATIC: GUID = GUID::from_u128(0xf0ae1542_f497_484b_a175_a20db09144ba);
/// Windows 10 뒤로 쓰는 두 가지 IID. 메서드 차례는 같다.
const CUSTOM_IIDS: [GUID; 2] = [GUID::from_u128(0xfebd543d_1f7b_4b38_940b_5933bd2cb21b), GUID::from_u128(0x507101cd_f6ad_46c8_8e20_eeb9e6bac47f)];

#[repr(C)]
struct Category {
    /// 0 앱이 만든 분류, 1 Windows 분류(최근·자주), 2 작업
    kind: i32,
    /// kind가 0이면 이름의 주소, 1이면 1 자주·2 최근
    value: Value,
    count: i32,
    spare: [i32; 10],
}
#[repr(C)]
union Value {
    name: PWSTR,
    known: i32,
}

#[windows_core::interface("febd543d-1f7b-4b38-940b-5933bd2cb21b")]
unsafe trait ICustomList: IUnknown {
    fn SetMinItems(&self, count: i32) -> HRESULT;
    fn SetApplicationID(&self, id: PCWSTR) -> HRESULT;
    fn GetSlotCount(&self, count: *mut u32) -> HRESULT;
    fn GetCategoryCount(&self, count: *mut u32) -> HRESULT;
    fn GetCategory(&self, index: u32, flags: i32, category: *mut Category) -> HRESULT;
    fn DeleteCategory(&self, index: u32, flags: i32) -> HRESULT;
    fn EnumerateCategoryDestinations(&self, index: u32, iid: *const GUID, out: *mut *mut core::ffi::c_void) -> HRESULT;
    fn RemoveDestination(&self, item: *mut core::ffi::c_void) -> HRESULT;
}

#[windows_core::interface("e9c5ef8d-fd41-4f72-ba87-eb03bad5817c")]
unsafe trait IAutomaticList: IUnknown {
    fn Initialize(&self, id: PCWSTR, link: PCWSTR, other: PCWSTR) -> HRESULT;
    fn HasList(&self, has: *mut i32) -> HRESULT;
    fn GetList(&self, kind: i32, most: u32, flags: u32, iid: *const GUID, out: *mut *mut core::ffi::c_void) -> HRESULT;
    fn AddUsagePoint(&self, item: *mut core::ffi::c_void) -> HRESULT;
    /// -1 고정, -2 고정 해제
    fn PinItem(&self, item: *mut core::ffi::c_void, at: i32) -> HRESULT;
    fn IsPinned(&self, item: *mut core::ffi::c_void, at: *mut i32) -> HRESULT;
    fn RemoveDestination(&self, item: *mut core::ffi::c_void) -> HRESULT;
}

/* ---------- 목록 읽기 ---------- */

#[derive(Serialize, Clone)]
pub struct Item {
    /// 다시 찾을 때 쓰는 이름: 경로와 인자
    key: String,
    name: String,
    /// 커서를 올리면 보일 전체 경로
    tip: String,
    icon: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct Group {
    /// pinned · recent · custom · tasks
    kind: &'static str,
    name: String,
    items: Vec<Item>,
}

/// 화면에 보일 정보와 실제 COM 객체. 객체는 만든 스레드에서만 쓴다.
type Found = (Item, IUnknown);
struct Section {
    kind: &'static str,
    name: String,
    items: Vec<Found>,
}

struct Lists {
    automatic: Option<IAutomaticList>,
    custom: Option<ICustomList>,
}

/// COM이 넘겨준 문자열을 옮기고 지운다.
unsafe fn take(raw: PWSTR) -> String {
    let text = raw.to_string().unwrap_or_default();
    CoTaskMemFree(Some(raw.0 as *const _));
    text
}

fn text_of(store: &IPropertyStore, key: &PROPERTYKEY) -> String {
    unsafe { store.GetValue(key) }.ok().and_then(|v| BSTR::try_from(&v).ok()).map(|s| s.to_string()).unwrap_or_default()
}

/// `@파일,-번호`처럼 다른 파일에 있는 글자를 읽는다. 앱 안의 자원 이름은 읽을 수 없어 빈 글자로 본다.
fn resolve(text: &str) -> String {
    if text.starts_with("ms-resource:") {
        return String::new();
    }
    if !text.starts_with('@') {
        return text.to_owned();
    }
    let mut buf = [0u16; 512];
    match unsafe { SHLoadIndirectString(&HSTRING::from(text), &mut buf, None) } {
        Ok(()) => String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(0)]),
        Err(_) => String::new(),
    }
}

impl Lists {
    fn new(id: &str) -> Self {
        let id = HSTRING::from(id);
        unsafe {
            let automatic = CoCreateInstance::<_, IUnknown>(&AUTOMATIC, None, CLSCTX_INPROC_SERVER)
                .and_then(|o| o.cast::<IAutomaticList>())
                .ok()
                .filter(|l| l.Initialize(PCWSTR(id.as_ptr()), PCWSTR::null(), PCWSTR::null()).is_ok());
            let custom = CoCreateInstance::<_, IUnknown>(&DestinationList, None, CLSCTX_INPROC_SERVER).ok().and_then(|o| {
                CUSTOM_IIDS.iter().find_map(|iid| {
                    let mut raw = std::ptr::null_mut();
                    o.query(iid, &mut raw).is_ok().then(|| ICustomList::from_raw(raw))
                })
            });
            let custom = custom.filter(|l| l.SetApplicationID(PCWSTR(id.as_ptr())).is_ok());
            Self { automatic, custom }
        }
    }

    /// 0 고정, 1 최근, 2 자주
    fn known(&self, kind: i32) -> Vec<Found> {
        let Some(list) = &self.automatic else { return Vec::new() };
        let mut raw = std::ptr::null_mut();
        // 고정한 항목은 모두 보인다.
        let most = if kind == 0 { 40 } else { MOST as u32 };
        unsafe { list.GetList(kind, most, 1, &IObjectCollection::IID, &mut raw).is_ok().then(|| collection(raw)).unwrap_or_default() }
    }

    fn groups(&self) -> Vec<Section> {
        let mut out = vec![Section { kind: "pinned", name: "고정됨".into(), items: self.known(0) }];
        let recent = |kind| Section { kind: "recent", name: if kind == 1 { "최근 항목" } else { "자주 사용하는 항목" }.into(), items: self.known(kind) };
        let (mut count, mut tasks) = (0, None);
        if let Some(list) = &self.custom {
            unsafe {
                let _ = list.GetCategoryCount(&mut count);
                for i in 0..count {
                    let mut category = Category { kind: -1, value: Value { name: PWSTR::null() }, count: 0, spare: [0; 10] };
                    if list.GetCategory(i, 1, &mut category).is_err() {
                        continue;
                    }
                    let items = || {
                        let mut raw = std::ptr::null_mut();
                        list.EnumerateCategoryDestinations(i, &IObjectCollection::IID, &mut raw).is_ok().then(|| collection(raw)).unwrap_or_default()
                    };
                    match category.kind {
                        0 if !category.value.name.is_null() => out.push(Section { kind: "custom", name: resolve(&take(category.value.name)), items: items() }),
                        1 if category.value.known == 1 => out.push(recent(2)),
                        1 if category.value.known == 2 => out.push(recent(1)),
                        2 if tasks.is_none() => tasks = Some(Section { kind: "tasks", name: "작업".into(), items: items() }),
                        _ => {}
                    }
                }
            }
        }
        // 앱이 따로 정하지 않았으면 최근 항목을 보인다.
        if count == 0 {
            out.push(recent(1));
        }
        out.extend(tasks);
        let pinned: Vec<String> = out[0].items.iter().map(|(i, _)| i.key.clone()).collect();
        for group in &mut out[1..] {
            group.items.retain(|(i, _)| !pinned.contains(&i.key));
            if group.kind != "tasks" {
                group.items.truncate(MOST);
            }
        }
        out.retain(|g| !g.items.is_empty());
        out
    }
}

unsafe fn collection(raw: *mut core::ffi::c_void) -> Vec<Found> {
    if raw.is_null() {
        return Vec::new();
    }
    let list = IObjectCollection::from_raw(raw);
    (0..list.GetCount().unwrap_or(0)).filter_map(|i| read(list.GetAt::<IUnknown>(i).ok()?)).collect()
}

fn link_text(link: &IShellLinkW, get: impl Fn(&IShellLinkW, &mut [u16]) -> windows::core::Result<()>) -> String {
    let mut buf = vec![0u16; 4096];
    let _ = get(link, &mut buf);
    String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(0)])
}

fn read(object: IUnknown) -> Option<Found> {
    unsafe {
        if let Ok(item) = object.cast::<IShellItem>() {
            let tip = take(item.GetDisplayName(SIGDN_DESKTOPABSOLUTEEDITING).ok()?);
            let key = take(item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?);
            let name = take(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?);
            return Some((Item { key, name, tip, icon: None }, object));
        }
        let link = object.cast::<IShellLinkW>().ok()?;
        let store = object.cast::<IPropertyStore>().ok()?;
        if store.GetValue(&PKEY_AppUserModel_IsDestListSeparator).is_ok_and(|v| bool::try_from(&v).unwrap_or(false)) {
            return None;
        }
        let path = link_text(&link, |l, b| l.GetPath(b, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32));
        let args = text_of(&store, &PKEY_Link_Arguments);
        let mut name = resolve(&text_of(&store, &PKEY_Title));
        if name.is_empty() {
            name = link.GetIDList().ok().and_then(|list| {
                let name = SHGetNameFromIDList(list, SIGDN_NORMALDISPLAY).ok().map(|n| take(n));
                CoTaskMemFree(Some(list as *const _));
                name
            })?;
        }
        let tip = link_text(&link, |l, b| l.GetDescription(b));
        Some((Item { key: format!("{path}|{args}|{name}"), tip: resolve(&tip), name, icon: None }, object))
    }
}

fn icon_of((item, object): &Found) -> Option<String> {
    // 연결이 끊긴 네트워크 폴더에서는 아이콘을 읽느라 오래 멈춘다.
    let near = |path: &str| !path.is_empty() && !path.starts_with(r"\\");
    let Ok(link) = object.cast::<IShellLinkW>() else { return near(&item.key).then(|| apps::file_icon(&item.key)).flatten() };
    let mut index = 0;
    let mut place = vec![0u16; 1024];
    let _ = unsafe { link.GetIconLocation(&mut place, &mut index) };
    let mut full = vec![0u16; 1024];
    unsafe { ExpandEnvironmentStringsW(PCWSTR(place.as_ptr()), Some(&mut full)) };
    let place = String::from_utf16_lossy(&full[..full.iter().position(|c| *c == 0).unwrap_or(0)]);
    if near(&place) {
        let mut icon = HICON::default();
        let found = unsafe { SHDefExtractIconW(&HSTRING::from(&place), index, 0, Some(&mut icon), None, 32) };
        if found == S_OK && !icon.is_invalid() {
            let png = image::from_icon(icon);
            let _ = unsafe { DestroyIcon(icon) };
            return png;
        }
    }
    let path = link_text(&link, |l, b| unsafe { l.GetPath(b, std::ptr::null_mut(), 0) });
    near(&path).then(|| apps::file_icon(&path)).flatten()
}

/// 앱의 점프 목록. 앱 ID 후보 가운데 목록이 있는 첫 번째 것을 쓴다.
fn lists_of(app: &apps::App) -> Option<(Lists, Vec<Section>)> {
    apps::list_ids(app).iter().map(|id| Lists::new(id)).map(|l| { let g = l.groups(); (l, g) }).find(|(_, g)| !g.is_empty())
}

/// 셸 확장이 바라는 단일 스레드 COM에서 실행한다.
fn sta<T: Send + 'static>(work: impl FnOnce(&Sender<T>) + Send + 'static) -> Receiver<T> {
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        work(&tx);
        drop(tx);
        // 속성 창처럼 이 스레드에 붙은 창이 남아 있으면 닫힐 때까지 돌려 준다.
        let start = Instant::now();
        let mut msg = MSG::default();
        while start.elapsed() < Duration::from_secs(3) || has_windows() {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            MsgWaitForMultipleObjects(None, false, 200, QS_ALLINPUT);
        }
        CoUninitialize();
    });
    rx
}

unsafe extern "system" fn visible(hwnd: HWND, out: LPARAM) -> windows::core::BOOL {
    *(out.0 as *mut bool) |= IsWindowVisible(hwnd).as_bool();
    true.into()
}
fn has_windows() -> bool {
    let mut found = false;
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(visible), LPARAM(&mut found as *mut _ as isize));
    }
    found
}

/* ---------- 메뉴 ---------- */

#[derive(Serialize, Default)]
pub struct Menu {
    groups: Vec<Group>,
    pinned: bool,
    /// 파일이 있는 데스크톱 앱이라 관리자 실행·파일 위치·속성을 쓸 수 있다.
    file: bool,
    /// 셸은 끝낼 수 없다.
    end: bool,
    zoomed: bool,
    iconic: bool,
    sizable: bool,
}

pub fn menu(id: &str) -> Option<Menu> {
    let app = apps::find(id)?;
    let copy = app.clone();
    enum Part {
        Groups(Vec<Group>),
        Icon(usize, usize, String),
    }
    let parts = sta(move |tx| {
        let Some((_, sections)) = lists_of(&copy) else { return };
        let shown = |s: &Section| Group { kind: s.kind, name: s.name.clone(), items: s.items.iter().map(|(i, _)| i.clone()).collect() };
        let _ = tx.send(Part::Groups(sections.iter().map(shown).collect()));
        for (g, section) in sections.iter().enumerate() {
            for (i, found) in section.items.iter().enumerate() {
                let Some(icon) = icon_of(found) else { continue };
                let _ = tx.send(Part::Icon(g, i, icon));
            }
        }
    });
    let mut groups: Vec<Group> = Vec::new();
    let mut end = Instant::now() + PATIENCE;
    while let Ok(part) = parts.recv_timeout(end.saturating_duration_since(Instant::now())) {
        match part {
            Part::Groups(found) => (groups, end) = (found, Instant::now() + ICON_PATIENCE),
            Part::Icon(g, i, icon) => {
                if let Some(item) = groups.get_mut(g).and_then(|g| g.items.get_mut(i)) {
                    item.icon = Some(icon);
                }
            }
        }
    }
    let front = app.windows.first().map(|h| HWND(*h as *mut _));
    let style = front.map_or(0, |h| unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32);
    Some(Menu {
        groups,
        pinned: app.pinned,
        file: std::path::Path::new(&app.exe).is_file() && !app.packaged,
        end: !app.windows.is_empty() && !app.exe.to_lowercase().ends_with(r"\explorer.exe"),
        zoomed: front.is_some_and(|h| unsafe { IsZoomed(h) }.as_bool()),
        iconic: front.is_some_and(|h| unsafe { IsIconic(h) }.as_bool()),
        sizable: style & WS_MAXIMIZEBOX.0 != 0,
    })
}

/// 점프 목록 항목을 열거나(`open`) 고정하거나(`pin`·`unpin`) 목록에서 뺀다(`remove`).
pub fn item(id: &str, key: String, action: String) -> Result<(), String> {
    let app = apps::find(id).ok_or("앱을 찾지 못했습니다.")?;
    apps::claim_foreground();
    let work = move || {
        let (lists, groups) = lists_of(&app).ok_or("목록을 읽지 못했습니다.")?;
        let (kind, (item, object)) = groups.into_iter().find_map(|g| { let kind = g.kind; g.items.into_iter().find(|(i, _)| i.key == key).map(|i| (kind, i)) }).ok_or("목록에 더 없는 항목입니다.")?;
        let pin = |at| lists.automatic.as_ref().map(|l| unsafe { l.PinItem(object.as_raw(), at) }.ok()).unwrap_or(Err(E_NOTIMPL.into()));
        match (action.as_str(), kind) {
            ("open", _) => open(&app, &item, &object),
            ("pin", _) => pin(-1),
            ("unpin", _) => pin(-2),
            ("remove", "recent") => lists.automatic.as_ref().map(|l| unsafe { l.RemoveDestination(object.as_raw()) }.ok()).unwrap_or(Ok(())),
            ("remove", "custom") => lists.custom.as_ref().map(|l| unsafe { l.RemoveDestination(object.as_raw()) }.ok()).unwrap_or(Ok(())),
            _ => Ok(()),
        }
        .map_err(|e| e.message())
    };
    sta(move |tx| drop(tx.send(work()))).recv_timeout(Duration::from_secs(10)).unwrap_or(Ok(()))
}

fn execute(verb: PCWSTR, file: PCWSTR, args: PCWSTR, dir: PCWSTR, list: *mut core::ffi::c_void) -> windows::core::Result<()> {
    let mut info = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, lpVerb: verb, lpFile: file, lpParameters: args, lpDirectory: dir, nShow: SW_SHOWNORMAL.0, ..Default::default() };
    info.fMask = if !list.is_null() { SEE_MASK_IDLIST } else if verb.is_null() { 0 } else { SEE_MASK_INVOKEIDLIST };
    info.lpIDList = list;
    apps::fresh_environment();
    unsafe { ShellExecuteExW(&mut info) }
}

const NONE: PCWSTR = PCWSTR::null();

fn open(app: &apps::App, item: &Item, object: &IUnknown) -> windows::core::Result<()> {
    unsafe {
        if let Ok(file) = object.cast::<IShellItem>() {
            // 메모장의 점프 목록에서 고르면 기본 앱이 달라도 메모장으로 연다.
            if let Some(handler) = handler_for(app, &item.key) {
                let data: IDataObject = file.BindToHandler(None, &BHID_DataObject)?;
                return handler.Invoke(&data);
            }
            let list = SHGetIDListFromObject(&file)?;
            let done = execute(NONE, NONE, NONE, NONE, list as *mut _);
            CoTaskMemFree(Some(list as *const _));
            return done;
        }
        let link = object.cast::<IShellLinkW>()?;
        let store = object.cast::<IPropertyStore>()?;
        const fn model(pid: u32) -> PROPERTYKEY {
            PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid }
        }
        let args = text_of(&store, &PKEY_Link_Arguments);
        // 스토어 앱의 작업은 실행 파일이 아니라 앱 ID로 연다.
        let id = text_of(&store, &PKEY_AppUserModel_ID);
        let host = |id: &str| SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(format!(r"shell:AppsFolder\{id}")), None).and_then(|i| i.GetUInt32(&model(14))).unwrap_or(0);
        if !id.is_empty() && host(&id) != 0 {
            let context = text_of(&store, &model(20));
            let manager: IApplicationActivationManager = CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)?;
            return manager.ActivateApplication(&HSTRING::from(id), &HSTRING::from(if context.is_empty() { args } else { context }), AO_NONE).map(drop);
        }
        let path = HSTRING::from(link_text(&link, |l, b| l.GetPath(b, std::ptr::null_mut(), 0)));
        let (args, dir) = (HSTRING::from(args), HSTRING::from(link_text(&link, |l, b| l.GetWorkingDirectory(b))));
        if !path.is_empty() {
            return execute(NONE, PCWSTR(path.as_ptr()), PCWSTR(args.as_ptr()), PCWSTR(dir.as_ptr()), std::ptr::null_mut());
        }
        let list = link.GetIDList()?;
        let done = execute(NONE, NONE, PCWSTR(args.as_ptr()), NONE, list as *mut _);
        CoTaskMemFree(Some(list as *const _));
        done
    }
}

/// 이 파일 형식을 열 수 있다고 등록된 것 가운데 지금 앱.
fn handler_for(app: &apps::App, path: &str) -> Option<IAssocHandler> {
    let path = std::path::Path::new(path);
    if !path.is_file() {
        return None;
    }
    let extension = HSTRING::from(format!(".{}", path.extension()?.to_string_lossy()));
    unsafe {
        let all = SHAssocEnumHandlers(&extension, ASSOC_FILTER_NONE).ok()?;
        loop {
            let mut next = [None];
            let mut got = 0;
            all.Next(&mut next, Some(&mut got)).ok()?;
            let handler = next[0].take()?;
            let id = handler.cast::<IObjectWithAppUserModelID>().and_then(|o| o.GetAppID()).map(|s| take(s)).unwrap_or_default();
            let exe = handler.GetName().map(|s| take(s)).unwrap_or_default();
            if (!id.is_empty() && id == app.aumid) || (!app.packaged && !exe.is_empty() && exe.eq_ignore_ascii_case(&app.exe)) {
                return Some(handler);
            }
        }
    }
}

/// 메뉴의 나머지: 관리자 실행, 파일 위치, 속성, 창 조절, 작업 끝내기.
pub fn act(id: &str, action: String) -> Result<(), String> {
    let app = apps::find(id).ok_or("앱을 찾지 못했습니다.")?;
    let front = app.windows.first().map(|h| HWND(*h as *mut _));
    let each = |command| for h in &app.windows { let _ = unsafe { ShowWindowAsync(HWND(*h as *mut _), command) }; };
    let system = |command: u32| if let Some(h) = front {
        apps::switch_to(h.0 as isize);
        let _ = unsafe { PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0)) };
    };
    match action.as_str() {
        "admin" | "properties" => {
            apps::claim_foreground();
            let admin = action == "admin";
            let file = HSTRING::from(&app.exe);
            // 사용자가 권한 창에서 "아니요"를 누른 것은 오류가 아니다.
            let work = move || execute(if admin { w!("runas") } else { w!("properties") }, PCWSTR(file.as_ptr()), NONE, NONE, std::ptr::null_mut()).map_err(|e| (e.code(), e.message()));
            let done = sta(move |tx| drop(tx.send(work()))).recv_timeout(Duration::from_secs(60));
            match done {
                Ok(Err((code, message))) if code != ERROR_CANCELLED.to_hresult() => return Err(message),
                _ => {}
            }
        }
        "reveal" => files::reveal(&app.exe),
        "minimize" => each(SW_MINIMIZE),
        "restore" => each(SW_RESTORE),
        "maximize" => system(SC_MAXIMIZE),
        "move" => system(SC_MOVE),
        "size" => system(SC_SIZE),
        "end" if !app.exe.to_lowercase().ends_with(r"\explorer.exe") => {
            let mut ids: Vec<u32> = app.windows.iter().map(|h| process_of(HWND(*h as *mut _))).collect();
            ids.sort();
            ids.dedup();
            for pid in ids.into_iter().filter(|p| *p != 0 && *p != std::process::id()) {
                unsafe {
                    let process = match OpenProcess(PROCESS_TERMINATE, false, pid) {
                        Ok(process) => process,
                        // 앞의 프로세스를 끝내면서 함께 끝났다.
                        Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => continue,
                        Err(_) => return Err("권한이 없어 끝내지 못했습니다. 관리자 권한으로 실행한 앱일 수 있습니다.".into()),
                    };
                    let done = TerminateProcess(process, 1);
                    let _ = CloseHandle(process);
                    done.map_err(|e| e.message())?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// 창의 프로세스. 스토어 앱은 여러 앱이 함께 쓰는 틀이 아니라 안쪽 창의 것을 쓴다.
fn process_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe {
        let inner = FindWindowExW(Some(hwnd), None, w!("Windows.UI.Core.CoreWindow"), None);
        GetWindowThreadProcessId(inner.clone().unwrap_or(hwnd), Some(&mut pid));
        let mut class = [0u16; 64];
        let n = GetClassNameW(hwnd, &mut class) as usize;
        if inner.is_err() && String::from_utf16_lossy(&class[..n]) == "ApplicationFrameWindow" {
            return 0;
        }
    }
    pid
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plain_titles_stay_and_app_resources_are_dropped() {
        assert_eq!(resolve("새 창"), "새 창");
        assert_eq!(resolve("ms-resource:Title"), "");
        assert_eq!(resolve("@없는파일.dll,-1"), "");
        assert!(!resolve(r"@%SystemRoot%\system32\shell32.dll,-4161").is_empty());
    }
    /// 이 컴퓨터의 실제 목록을 읽는다. 파일 이름은 찍지 않고 개수만 센다.
    #[test]
    #[ignore = "이 컴퓨터의 실제 점프 목록을 읽는다"]
    fn real_lists() {
        crate::system::com();
        for app in apps::refresh() {
            let t = Instant::now();
            let m = menu(&app.id).unwrap();
            let groups: Vec<String> = m.groups.iter().map(|g| format!("{} {}개(아이콘 {})", g.kind, g.items.len(), g.items.iter().filter(|i| i.icon.is_some()).count())).collect();
            println!("{}: {:?} 후보 {} 파일 {} 고정 {} {:?}", app.name, groups, apps::list_ids(&app).len(), m.file, m.pinned, t.elapsed());
        }
    }
    /// 없는 앱 이름으로 고정했다 풀어 보고, 그때 생긴 파일만 지운다.
    #[test]
    #[ignore = "점프 목록 폴더에 잠깐 파일을 만든다"]
    fn pinning_round_trip() {
        crate::system::com();
        let dir = std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap()).join(r"Microsoft\Windows\Recent\AutomaticDestinations");
        let files = || std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect::<Vec<_>>();
        let before = files();
        let counts = sta(|tx| {
            let lists = Lists::new("RenewDesk.Test.Pinning");
            let item: IShellItem = unsafe { SHCreateItemFromParsingName(w!(r"C:\Windows\win.ini"), None) }.unwrap();
            let list = lists.automatic.as_ref().unwrap();
            let first = unsafe { list.PinItem(item.as_raw(), -1) };
            let on = lists.known(0).len();
            let second = unsafe { list.PinItem(item.as_raw(), -2) };
            let _ = tx.send((first, on, second, lists.known(0).len()));
        })
        .recv_timeout(Duration::from_secs(10))
        .unwrap();
        for new in files().into_iter().filter(|f| !before.contains(f)) {
            let _ = std::fs::remove_file(new);
        }
        assert_eq!(counts, (S_OK, 1, S_OK, 0));
        assert_eq!(files().len(), before.len());
    }
    #[test]
    #[ignore = "속성 창을 잠깐 띄운다"]
    fn properties_window_opens() {
        let rx = sta(|tx| {
            let file = HSTRING::from(r"C:\Windows\notepad.exe");
            let _ = tx.send(execute(w!("properties"), PCWSTR(file.as_ptr()), NONE, NONE, std::ptr::null_mut()).is_ok());
        });
        assert!(rx.recv_timeout(Duration::from_secs(10)).unwrap());
        let mine = || unsafe {
            let (mut at, mut found) = (None, None);
            while let Ok(h) = FindWindowExW(None, at, w!("#32770"), None) {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                if pid == std::process::id() && IsWindowVisible(h).as_bool() { found = Some(h.0 as isize) }
                at = Some(h);
            }
            found
        };
        std::thread::sleep(Duration::from_secs(5));
        // 부른 스레드의 처음 3초가 지난 뒤에도 남아 있어야 한다.
        let window = mine().expect("속성 창이 없습니다.");
        apps::close(window);
        std::thread::sleep(Duration::from_secs(1));
        assert!(mine().is_none());
    }
}
