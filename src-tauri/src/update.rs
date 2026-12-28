//! GitHub Releases에서 새 버전을 받아 설치하고, 설치 프로그램이 부를 때 깨끗하게 끝내거나 지운다.
use crate::{call, logon, media, notify, settings, taskbar, timer, widgets};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

/// 새 버전을 확인하는 간격. 저절로 설치하다 실패했을 때도 이만큼 쉰다.
const EVERY: Duration = Duration::from_secs(30 * 60);
const DOWNLOAD: Duration = Duration::from_secs(30 * 60);
const IDLE_MS: u32 = 5 * 60 * 1000;

pub const MAIN_MUTEX: PCWSTR = w!("Local\\RenewDesk");
pub const WATCHDOG_MUTEX: PCWSTR = w!("Local\\RenewDesk.Watchdog");
const QUIT_EVENT: PCWSTR = w!("Local\\RenewDesk.Quit");

/// step: off(설치하지 않고 실행) · idle · checking · latest · available · downloading · installing · failed(version이 있으면 다시 시도할 수 있음)
#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct State {
    step: &'static str,
    version: Option<String>,
    error: Option<&'static str>,
    /// 받은 만큼. 크기를 모르면 없다.
    percent: Option<u8>,
}

#[derive(PartialEq)]
enum Ask {
    Check,
    Install,
}

static STATE: Mutex<State> = Mutex::new(State { step: "off", version: None, error: None, percent: None });
static ASK: Mutex<Option<Sender<Ask>>> = Mutex::new(None);

pub fn current() -> State {
    STATE.lock().unwrap().clone()
}

fn show(app: &AppHandle, step: &'static str, version: Option<&str>, error: Option<&'static str>) {
    put(app, State { step, version: version.map(Into::into), error, percent: None });
}

fn put(app: &AppHandle, next: State) {
    let mut now = STATE.lock().unwrap();
    if *now != next {
        *now = next.clone();
        let _ = app.emit("update", next);
    }
}

/// 받은 비율. 다 받기 전에는 100이 되지 않는다.
fn percent(got: u64, total: Option<u64>) -> Option<u8> {
    total.filter(|&t| t > 0).map(|t| (got.saturating_mul(100) / t).min(100) as u8)
}

/// 설치 프로그램으로 넣은 실행 파일인지. 개발 중인 실행 파일이 스스로를 바꾸지 않게 한다.
fn installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").exists())
}

fn idle_ms() -> u32 {
    let mut last = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe {
        if !GetLastInputInfo(&mut last).as_bool() {
            return 0;
        }
        GetTickCount().wrapping_sub(last.dwTime)
    }
}

/// 바가 잠깐 사라져도 방해되지 않는 때인지.
fn free() -> bool {
    idle_ms() >= IDLE_MS && call::current().is_none() && !media::playing() && timer::get().is_none()
}

async fn check(app: &AppHandle, left: &'static AtomicBool, trial: bool) -> Result<Option<Update>, tauri_plugin_updater::Error> {
    let mut builder = app.updater_builder();
    if trial {
        builder = builder.version_comparator(|_, _| true);
    }
    builder
        .timeout(Duration::from_secs(60))
        .on_before_exit(move || {
            left.store(true, SeqCst);
            crate::cleanup();
        })
        .build()?
        .check()
        .await
}

pub fn ask(install: bool) -> Result<(), String> {
    let sent = ASK.lock().unwrap().as_ref().is_some_and(|tx| tx.send(if install { Ask::Install } else { Ask::Check }).is_ok());
    sent.then_some(()).ok_or("설치한 RenewDesk에서만 업데이트할 수 있습니다.".into())
}

pub fn watch(app: AppHandle) {
    let quit = app.clone();
    std::thread::spawn(move || unsafe {
        if let Ok(event) = CreateEventW(None, false, false, QUIT_EVENT) {
            WaitForSingleObject(event, INFINITE);
            quit.exit(0);
        }
    });
    // 설치하지 않은 실행 파일에서 알림과 내려받기를 눈으로 볼 때 쓴다. 최신 배포판을 받기만 하고 설치하지 않는다.
    let trial = !installed() && std::env::var_os("RENEWDESK_TRY_UPDATE").is_some();
    if !installed() && !trial {
        return;
    }
    // 다른 폴더에 다시 설치했거나 개발용 실행 파일을 쓰던 경우에 자동 실행 경로를 맞춘다. 예전 Run 키 등록도 옮긴다.
    std::thread::spawn(move || {
        if let (false, true, Ok(exe)) = (trial, logon::enabled(), std::env::current_exe()) {
            let _ = logon::set(true, &exe);
        }
    });
    show(&app, "idle", None, None);
    let (tx, rx) = channel();
    *ASK.lock().unwrap() = Some(tx);
    std::thread::spawn(move || {
        /// 설치 프로그램을 부르기 직전의 정리가 끝났는지
        static LEFT: AtomicBool = AtomicBool::new(false);
        // 찾은 새 버전과 받아 둔 파일
        let mut found: Option<(Update, Option<Vec<u8>>)> = None;
        let mut next = Instant::now() + Duration::from_secs(if trial { 5 } else { 60 });
        let mut auto_at = Instant::now();
        loop {
            let asked = rx.recv_timeout(Duration::from_secs(if trial { 2 } else { 30 })).ok();
            let pressed = asked == Some(Ask::Install);
            let auto = || !trial && settings::get().auto_update && free();
            if let Some((update, file)) = &mut found {
                if pressed || Instant::now() >= auto_at && auto() {
                    let version = update.version.clone();
                    let error = if file.is_none() { fetch(&app, update).map(|bytes| *file = Some(bytes)).err() } else { None };
                    if let Some(e) = error {
                        auto_at = Instant::now() + EVERY;
                        if pressed { show(&app, "failed", Some(&version), Some(e)) } else { show(&app, "available", Some(&version), None) }
                        continue;
                    }
                    // 저절로 받는 사이에 다시 쓰기 시작했으면 다음에 설치한다.
                    if !pressed && !auto() {
                        show(&app, "available", Some(&version), None);
                        continue;
                    }
                    show(&app, "installing", Some(&version), None);
                    if trial {
                        std::thread::sleep(Duration::from_secs(3));
                        return show(&app, "off", None, None);
                    }
                    // 성공하면 돌아오지 않는다. 설치 프로그램이 새 버전을 다시 실행한다.
                    let _ = update.install(file.take().unwrap_or_default());
                    if LEFT.load(SeqCst) {
                        // 이미 작업 표시줄을 되돌렸으므로 그대로 끝낸다.
                        return app.exit(0);
                    }
                    auto_at = Instant::now() + EVERY;
                    show(&app, "failed", Some(&version), Some("업데이트를 설치하지 못했습니다."));
                    continue;
                }
            }
            let manual = asked == Some(Ask::Check);
            if !manual && Instant::now() < next {
                continue;
            }
            if manual && found.is_none() {
                show(&app, "checking", None, None);
            }
            let result = tauri::async_runtime::block_on(check(&app, &LEFT, trial));
            next = Instant::now() + EVERY;
            let failed = result.is_err();
            if let Ok(update) = result {
                let same = matches!((&found, &update), (Some((old, _)), Some(new)) if old.version == new.version);
                if !same {
                    found = update.map(|u| (u, None));
                }
            }
            match &found {
                Some((update, _)) => show(&app, "available", Some(&update.version), None),
                None if failed && manual => show(&app, "failed", None, Some("새 버전을 확인하지 못했습니다. 인터넷 연결을 확인해 주세요.")),
                None if failed => show(&app, "idle", None, None),
                None => show(&app, "latest", None, None),
            }
        }
    });
}

/// 새 버전 파일을 받는다. 받는 동안 비율을 화면에 알린다.
fn fetch(app: &AppHandle, update: &mut Update) -> Result<Vec<u8>, &'static str> {
    let version = update.version.clone();
    show(app, "downloading", Some(&version), None);
    // 확인할 때의 제한 시간이 받을 때도 쓰여, 느린 인터넷에서는 늘 중간에 끊긴다.
    update.timeout = Some(DOWNLOAD);
    let mut got = 0;
    let chunk = |len: usize, total: Option<u64>| {
        got += len as u64;
        put(app, State { step: "downloading", version: Some(version.clone()), error: None, percent: percent(got, total) });
    };
    tauri::async_runtime::block_on(update.download(chunk, || {})).map_err(|_| "업데이트 파일을 받지 못했습니다. 잠시 뒤 다시 시도해 주세요.")
}

fn alive(name: PCWSTR) -> bool {
    unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name).map(|h| CloseHandle(h)).is_ok() }
}

/// 실행 중인 본체와 복구 프로세스를 정상으로 끝낸다. 설치 프로그램이 실행 파일을 바꾸기 전에 부른다.
pub fn stop() {
    unsafe {
        if let Ok(event) = OpenEventW(EVENT_MODIFY_STATE, false, QUIT_EVENT) {
            let _ = SetEvent(event);
            let _ = CloseHandle(event);
        }
    }
    let until = Instant::now() + Duration::from_secs(10);
    while (alive(MAIN_MUTEX) || alive(WATCHDOG_MUTEX)) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(100));
    }
    // 끝나지 않으면 설치 프로그램이 강제로 끝내므로 여기서 되돌려 둔다.
    taskbar::restore();
    notify::restore();
}

/// 프로그램을 지우기 전에 이 앱이 바꾼 것을 되돌린다. 자동 실행 등록은 제거 프로그램이 지운다.
pub fn uninstall() {
    stop();
    let _ = logon::set(false, std::path::Path::new(""));
    widgets::forget_claude();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_build_is_not_treated_as_installed() {
        assert!(!installed());
        assert!(ask(false).is_err());
    }

    #[test]
    fn progress_needs_a_known_size() {
        assert_eq!(percent(50, Some(200)), Some(25));
        assert_eq!(percent(199, Some(200)), Some(99));
        assert_eq!(percent(300, Some(200)), Some(100));
        assert_eq!((percent(5, None), percent(5, Some(0))), (None, None));
    }

    /// 배포한 파일을 실제로 받아 서명까지 확인한다. UPDATE_URL로 다른 latest.json을 볼 수 있다.
    #[test]
    #[ignore]
    fn real_release_downloads_with_a_valid_signature() {
        let app = tauri::test::mock_builder().plugin(tauri_plugin_updater::Builder::new().build()).build(tauri::generate_context!()).unwrap();
        let mut builder = app.handle().updater_builder().version_comparator(|_, _| true);
        if let Ok(url) = std::env::var("UPDATE_URL") {
            builder = builder.endpoints(vec![url.parse().unwrap()]).unwrap();
        }
        tauri::async_runtime::block_on(async {
            let update = builder.build().unwrap().check().await.unwrap().unwrap();
            let bytes = update.download(|_, _| {}, || {}).await.unwrap();
            println!("{} {}바이트", update.version, bytes.len());
        });
    }
}
