//! Windows 알림 센터에 있는 알림을 대신 누른다. 누를 때 넘길 값을 알림에 적지 않는 앱(Discord 등)은
//! Windows가 직접 눌러 줘야만 어느 알림인지 알고 해당 화면으로 이동한다.
use crate::apps;
use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, Result, BSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetForegroundWindow};

/// 알림 센터는 하나뿐이라 연달아 눌러도 한 번에 하나씩 처리한다.
static ONE: Mutex<()> = Mutex::new(());
/// 알림 센터를 쓴 차례. 늦게 열린 알림 센터를 닫으려고 기다리다가 다음 차례가 오면 그만둔다.
static TURN: AtomicU32 = AtomicU32::new(0);
/// 눌러도 받지 않은 앱. 다음부터는 알림 센터를 열지 않는다. 앱을 다시 켜면 새로 확인한다.
static DEAF: Mutex<Option<HashSet<String>>> = Mutex::new(None);

struct Entry {
    app: String,
    text: String,
    item: IUIAutomationElement,
    /// 같은 앱의 나머지 알림을 펼치는 단추
    more: Option<IUIAutomationElement>,
}

/// 줄바꿈과 빈칸은 Windows가 다르게 보여 줄 수 있어 빼고 견준다.
fn squash(parts: &[&str]) -> String {
    parts.iter().flat_map(|p| p.chars()).filter(|c| !c.is_whitespace()).collect()
}

fn client() -> Result<IUIAutomation> {
    unsafe {
        let ui: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        ui.SetConnectionTimeout(1000)?;
        ui.SetTransactionTimeout(2000)?;
        windows::core::Interface::cast(&ui)
    }
}

fn by_id(ui: &IUIAutomation, id: &str) -> Result<IUIAutomationCondition> {
    unsafe { ui.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(BSTR::from(id))) }
}

/// 열려 있는 알림 센터의 목록. 알림 센터는 열리면 늘 맨 앞 창이 된다.
fn list(ui: &IUIAutomation) -> Option<(HWND, IUIAutomationElement)> {
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut class = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut class) as usize;
        if class[..len] != *w!("Windows.UI.Core.CoreWindow").as_wide() {
            return None;
        }
        let found = ui.ElementFromHandle(hwnd).ok()?.FindFirst(TreeScope_Descendants, &by_id(ui, "MainListView").ok()?).ok()?;
        Some((hwnd, found))
    }
}

fn entries(ui: &IUIAutomation, list: &IUIAutomationElement) -> Result<Vec<Entry>> {
    unsafe {
        let kind = |k: UIA_CONTROLTYPE_ID| ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(k.0));
        let texts = ui.CreateOrCondition(&by_id(ui, "Title")?, &by_id(ui, "Content")?)?;
        let texts = ui.CreateOrCondition(&texts, &by_id(ui, "SeeMoreLessButton")?)?;
        let boxes = ui.CreateOrCondition(&kind(UIA_ListItemControlTypeId)?, &kind(UIA_GroupControlTypeId)?)?;
        let cache = ui.CreateCacheRequest()?;
        for p in [UIA_NamePropertyId, UIA_ControlTypePropertyId] {
            cache.AddProperty(p)?;
        }
        let all = list.FindAllBuildCache(TreeScope_Descendants, &ui.CreateOrCondition(&texts, &boxes)?, &cache)?;
        // 앱 이름 줄 다음에 그 앱의 알림이 차례로 나온다.
        let (mut found, mut app, mut header) = (Vec::<Entry>::new(), String::new(), false);
        for i in 0..all.Length()? {
            let e = all.GetElement(i)?;
            let kind = e.CachedControlType()?;
            if kind == UIA_ListItemControlTypeId {
                header = false;
                found.push(Entry { app: app.clone(), text: String::new(), item: e, more: None });
            } else if kind == UIA_GroupControlTypeId {
                header = true;
            } else if kind == UIA_ButtonControlTypeId {
                if let Some(last) = found.last_mut() {
                    last.more = Some(e);
                }
            } else if header {
                app = e.CachedName()?.to_string();
            } else if let Some(last) = found.last_mut() {
                last.text += &squash(&[&e.CachedName()?.to_string()]);
            }
        }
        Ok(found)
    }
}

fn invoke(e: &IUIAutomationElement) -> bool {
    unsafe { e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).and_then(|p| p.Invoke()).is_ok() }
}

/// 화면에 만들어진 알림에서 찾고, 없으면 그 앱의 묶음을 펼치고 끝까지 내려가며 찾는다.
fn find(ui: &IUIAutomation, list: &IUIAutomationElement, app: &str, text: &str) -> Option<IUIAutomationElement> {
    let scroll = unsafe { list.GetCurrentPatternAs::<IUIAutomationScrollPattern>(UIA_ScrollPatternId) }.ok();
    if let Some(s) = &scroll {
        let _ = unsafe { s.SetScrollPercent(UIA_ScrollPatternNoScroll, 0.0) };
    }
    let mut expanded: Option<Instant> = None;
    for _ in 0..60 {
        let mut same: Vec<Entry> = entries(ui, list).ok()?.into_iter().filter(|e| e.app == app).collect();
        if let Some(at) = same.iter().position(|e| e.text == text) {
            return Some(same.swap_remove(at).item);
        }
        // 접힌 묶음은 하나만 보인다. 펼쳐진 묶음의 단추를 누르면 도로 접힌다.
        if let [Entry { more: Some(more), .. }] = same.as_slice() {
            if expanded.is_none() {
                invoke(more);
            }
            if expanded.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(1) {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
        }
        unsafe {
            let scroll = scroll.as_ref()?;
            if !scroll.CurrentVerticallyScrollable().ok()?.as_bool() || scroll.CurrentVerticalScrollPercent().ok()? >= 99.9 {
                return None;
            }
            scroll.Scroll(ScrollAmount_NoAmount, ScrollAmount_LargeIncrement).ok()?;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
    None
}

fn tap(hwnd: HWND, code: VIRTUAL_KEY) {
    let key = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: code, dwFlags: flags, ..Default::default() } } };
    unsafe {
        if GetForegroundWindow() == hwnd {
            SendInput(&[key(KEYBD_EVENT_FLAGS(0)), key(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32);
        }
    }
}

/// 기다리다 포기한 알림 센터가 뒤늦게 열리면 닫는다.
fn close_late(turn: u32) {
    std::thread::spawn(move || {
        crate::system::com();
        let Ok(ui) = client() else { return };
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) && TURN.load(Ordering::SeqCst) == turn {
            if let Some((hwnd, _)) = list(&ui) {
                tap(hwnd, VK_ESCAPE);
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
}

/// 알림 센터를 열어 `act`에 넘긴다. `act`가 참이면 Windows가 스스로 닫는다.
fn with_center(wait: Duration, act: impl Fn(&IUIAutomation, &IUIAutomationElement) -> bool) -> bool {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    let Ok(ui) = client() else { return false };
    let start = Instant::now();
    let mut center = list(&ui);
    if center.is_none() {
        apps::launch("ms-actioncenter:");
    }
    while center.is_none() && start.elapsed() < wait {
        std::thread::sleep(Duration::from_millis(30));
        center = list(&ui);
    }
    let Some((hwnd, list)) = center else {
        close_late(turn);
        return false;
    };
    let done = act(&ui, &list);
    if !done {
        tap(hwnd, VK_ESCAPE);
        // 닫히는 중에 다음 차례가 열려 있는 것으로 잘못 보지 않게 한다.
        let start = Instant::now();
        while self::list(&ui).is_some() && start.elapsed() < Duration::from_millis(500) {
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    done
}

pub fn press(app: &str, title: &str, body: &str) -> bool {
    if DEAF.lock().unwrap().as_ref().is_some_and(|d| d.contains(app)) {
        return false;
    }
    let text = squash(&[title, body]);
    with_center(Duration::from_secs(2), |ui, list| {
        // 방금 온 알림은 목록에 조금 늦게 나타날 수 있다.
        let item = find(ui, list, app, &text).or_else(|| {
            std::thread::sleep(Duration::from_millis(300));
            find(ui, list, app, &text)
        });
        if !item.is_some_and(|e| invoke(&e)) {
            return false;
        }
        // 누름이 앱에 전달되면 알림 센터가 닫힌다. 누름을 받지 않는 앱의 알림은 그대로 남는다.
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1200) {
            if self::list(ui).is_none() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        DEAF.lock().unwrap().get_or_insert_default().insert(app.to_owned());
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::ffi::c_void;
    use windows::core::{implement, IUnknown, Interface, Ref, BOOL, GUID, HSTRING, PCWSTR};
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::TypedEventHandler;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Notifications::*;
    use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
    use windows_registry::CURRENT_USER;

    #[implement(INotificationActivationCallback)]
    struct Target;
    impl INotificationActivationCallback_Impl for Target_Impl {
        fn Activate(&self, _: &PCWSTR, _: &PCWSTR, _: *const NOTIFICATION_USER_INPUT_DATA, _: u32) -> Result<()> {
            Ok(())
        }
    }
    #[implement(IClassFactory)]
    struct Factory;
    impl IClassFactory_Impl for Factory_Impl {
        fn CreateInstance(&self, _: Ref<IUnknown>, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
            // 앱이 늦게 답해도 받지 않는 앱으로 여기지 않는지 본다.
            std::thread::sleep(Duration::from_millis(1500));
            unsafe { IUnknown::from(Target).query(iid, out).ok() }
        }
        fn LockServer(&self, _: BOOL) -> Result<()> {
            Ok(())
        }
    }

    /// Discord처럼 넘길 값이 없는 알림을 띄우고, 눌렀을 때 띄운 쪽이 누름을 받는지 본다.
    #[test]
    #[ignore]
    fn toast_without_arguments_is_pressed() {
        crate::system::com();
        let (key, clsid) = (r"Software\Classes\AppUserModelId\RenewDesk.Test", GUID::from_u128(0x5b1f0c52_7a0e_4d6b_9a35_2f1d8c0e7711));
        let k = CURRENT_USER.create(key).unwrap();
        k.set_string("DisplayName", "RenewDesk Test").unwrap();
        k.set_string("CustomActivator", format!("{{{clsid:?}}}")).unwrap();
        let factory: IClassFactory = Factory.into();
        let cookie = unsafe { CoRegisterClassObject(&clsid, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE).unwrap() };
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from("RenewDesk.Test")).unwrap();
        let (tx, rx) = channel();
        // 셋을 띄워 묶음 안에 접힌 알림도 찾는지 본다.
        let toasts: Vec<_> = (0..3).map(|i| {
            let doc = XmlDocument::new().unwrap();
            doc.LoadXml(&HSTRING::from(format!("<toast><visual><binding template='ToastGeneric'><text>RenewDesk 시험 {i}</text><text>첫 줄\n둘째 줄</text></binding></visual><audio silent='true'/></toast>"))).unwrap();
            let toast = ToastNotification::CreateToastNotification(&doc).unwrap();
            let tx = tx.clone();
            toast.Activated(&TypedEventHandler::new(move |_, _| { let _ = tx.send(i); Ok(()) })).unwrap();
            notifier.Show(&toast).unwrap();
            std::thread::sleep(Duration::from_millis(400));
            toast
        }).collect();
        std::thread::sleep(Duration::from_millis(1000));
        let wrong = press("RenewDesk Test", "RenewDesk 시험 0", "다른 내용");
        std::thread::sleep(Duration::from_millis(700));
        let t = Instant::now();
        // 둘을 한꺼번에 누른다.
        let press = |i: i32| press("RenewDesk Test", &format!("RenewDesk 시험 {i}"), "첫 줄\n둘째 줄");
        let pressed = std::thread::scope(|s| {
            let other = s.spawn(|| { crate::system::com(); press(1) });
            (press(0), other.join().unwrap())
        });
        println!("누름 {pressed:?} {:?}", t.elapsed());
        let mut got: Vec<i32> = (0..2).filter_map(|_| rx.recv_timeout(Duration::from_secs(4)).ok()).collect();
        got.sort();
        toasts.iter().for_each(|t| { let _ = notifier.Hide(t); });
        let _ = unsafe { CoRevokeClassObject(cookie) };
        CURRENT_USER.remove_tree(key).unwrap();
        let _ = CURRENT_USER.remove_tree(r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings\RenewDesk.Test");
        assert!(!wrong, "없는 알림은 누르지 않는다");
        assert_eq!((pressed, got), ((true, true), vec![0, 1]));
    }
    /// 등록이 없는 앱은 눌러도 받지 않는다. 두 번째부터는 알림 센터를 열지 않는다.
    #[test]
    #[ignore]
    fn deaf_app_is_remembered() {
        crate::system::com();
        let doc = XmlDocument::new().unwrap();
        doc.LoadXml(&HSTRING::from("<toast><visual><binding template='ToastGeneric'><text>RenewDesk 시험</text></binding></visual><audio silent='true'/></toast>")).unwrap();
        let toast = ToastNotification::CreateToastNotification(&doc).unwrap();
        let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe")).unwrap();
        notifier.Show(&toast).unwrap();
        std::thread::sleep(Duration::from_millis(1200));
        let tries = [0, 1].map(|_| { let t = Instant::now(); (press("Windows PowerShell", "RenewDesk 시험", ""), t.elapsed()) });
        let _ = notifier.Hide(&toast);
        println!("{tries:?}");
        assert!(!tries[0].0 && !tries[1].0 && tries[0].1 > Duration::from_secs(1) && tries[1].1 < Duration::from_millis(50));
    }
    /// 기다리다 포기한 뒤에 열린 알림 센터는 스스로 닫힌다.
    #[test]
    #[ignore]
    fn late_center_is_closed() {
        crate::system::com();
        let ui = client().unwrap();
        assert!(!with_center(Duration::ZERO, |_, _| true));
        let (start, mut seen) = (Instant::now(), false);
        while start.elapsed() < Duration::from_secs(3) {
            seen |= list(&ui).is_some();
            std::thread::sleep(Duration::from_millis(10));
        }
        println!("열린 것을 봄 {seen}");
        assert!(list(&ui).is_none());
    }
    /// 읽은 알림을 알림 센터에서 모두 찾는지 본다. 누르지 않고, 내용은 찍지 않는다.
    #[test]
    #[ignore]
    fn every_notice_is_found() {
        crate::system::com();
        let all = crate::notify::texts_for_test();
        with_center(Duration::from_secs(2), |ui, list| {
            for (app, title, body) in &all {
                let t = Instant::now();
                println!("{app}: {} {:?}", find(ui, list, app, &squash(&[title, body])).is_some(), t.elapsed());
            }
            false
        });
    }
}
