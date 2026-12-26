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

const EVERY: Duration = Duration::from_secs(6 * 3600);
const RETRY: Duration = Duration::from_secs(30 * 60);
const DOWNLOAD: Duration = Duration::from_secs(30 * 60);
const IDLE_MS: u32 = 5 * 60 * 1000;

pub const MAIN_MUTEX: PCWSTR = w!("Local\\RenewDesk");
pub const WATCHDOG_MUTEX: PCWSTR = w!("Local\\RenewDesk.Watchdog");
const QUIT_EVENT: PCWSTR = w!("Local\\RenewDesk.Quit");

/// step: off(설치하지 않고 실행) · idle · checking · latest · downloading · ready · installing · failed
#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct State {
    step: &'static str,
    version: Option<String>,
    error: Option<&'static str>,
}

#[derive(PartialEq)]
enum Ask {
    Check,
    Install,
}

static STATE: Mutex<State> = Mutex::new(State { step: "off", version: None, error: None });
static ASK: Mutex<Option<Sender<Ask>>> = Mutex::new(None);

pub fn current() -> State {
    STATE.lock().unwrap().clone()
}

fn show(app: &AppHandle, step: &'static str, version: Option<&str>, error: Option<&'static str>) {
    let next = State { step, version: version.map(Into::into), error };
    let mut now = STATE.lock().unwrap();
    if *now != next {
        *now = next.clone();
        let _ = app.emit("update", next);
    }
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

async fn check(app: &AppHandle, left: &'static AtomicBool) -> Result<Option<Update>, tauri_plugin_updater::Error> {
    app.updater_builder()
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
    if !installed() {
        return;
    }
    // 다른 폴더에 다시 설치했거나 개발용 실행 파일을 쓰던 경우에 자동 실행 경로를 맞춘다. 예전 Run 키 등록도 옮긴다.
    std::thread::spawn(|| {
        if let (true, Ok(exe)) = (logon::enabled(), std::env::current_exe()) {
            let _ = logon::set(true, &exe);
        }
    });
    show(&app, "idle", None, None);
    let (tx, rx) = channel();
    *ASK.lock().unwrap() = Some(tx);
    std::thread::spawn(move || {
        /// 설치 프로그램을 부르기 직전의 정리가 끝났는지
        static LEFT: AtomicBool = AtomicBool::new(false);
        let mut ready: Option<(Update, Vec<u8>)> = None;
        let mut next = Instant::now() + Duration::from_secs(60);
        loop {
            let asked = rx.recv_timeout(Duration::from_secs(30)).ok();
            let auto = settings::get().auto_update;
            if let Some((update, bytes)) = &ready {
                if asked == Some(Ask::Install) || auto && free() {
                    show(&app, "installing", Some(&update.version), None);
                    // 성공하면 돌아오지 않는다. 설치 프로그램이 새 버전을 다시 실행한다.
                    let _ = update.install(bytes);
                    if LEFT.load(SeqCst) {
                        // 이미 작업 표시줄을 되돌렸으므로 그대로 끝낸다.
                        return app.exit(0);
                    }
                    ready = None;
                    next = Instant::now() + EVERY;
                    show(&app, "failed", None, Some("업데이트를 설치하지 못했습니다."));
                    continue;
                }
            }
            let manual = asked == Some(Ask::Check);
            if !manual && !(auto && Instant::now() >= next) {
                continue;
            }
            let version = |r: &Option<(Update, Vec<u8>)>| r.as_ref().map(|(u, _)| u.version.clone());
            if manual && ready.is_none() {
                show(&app, "checking", None, None);
            }
            let error = match tauri::async_runtime::block_on(check(&app, &LEFT)) {
                Ok(Some(mut update)) if version(&ready).as_ref() != Some(&update.version) => {
                    show(&app, "downloading", Some(&update.version), None);
                    // 확인할 때의 제한 시간이 받을 때도 쓰여, 느린 인터넷에서는 늘 중간에 끊긴다.
                    update.timeout = Some(DOWNLOAD);
                    match tauri::async_runtime::block_on(update.download(|_, _| {}, || {})) {
                        Ok(bytes) => {
                            ready = Some((update, bytes));
                            None
                        }
                        Err(_) => Some("업데이트 파일을 받지 못했습니다. 잠시 뒤 다시 시도해 주세요."),
                    }
                }
                Ok(_) => None,
                Err(_) => Some("새 버전을 확인하지 못했습니다. 인터넷 연결을 확인해 주세요."),
            };
            next = Instant::now() + if error.is_some() { RETRY } else { EVERY };
            match (version(&ready), error) {
                (Some(v), _) => show(&app, "ready", Some(&v), None),
                (None, Some(e)) if manual => show(&app, "failed", None, Some(e)),
                (None, Some(_)) => show(&app, "idle", None, None),
                (None, None) => show(&app, "latest", None, None),
            }
        }
    });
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
