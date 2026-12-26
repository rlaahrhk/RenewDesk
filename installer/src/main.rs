//! 설치 창. 기본 설정을 고르게 한 뒤, 안에 넣어 둔 NSIS 설치 파일을 조용히 실행한다.
#![windows_subsystem = "windows"]
#[path = "../../src-tauri/src/accent.rs"]
mod accent;
#[allow(dead_code)]
#[path = "../../src-tauri/src/image.rs"]
mod image;
mod install;
mod latest;

#[path = "../../src-tauri/src/logon.rs"]
mod logon;
#[allow(dead_code)]
#[path = "../../src-tauri/src/settings.rs"]
mod settings;

use serde_json::{json, Map, Value};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use tauri::{AppHandle, Emitter, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use windows::core::w;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::SIIGBF_BIGGERSIZEOK;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE};

/// 설치하는 동안에는 창을 닫지 않는다.
static BUSY: AtomicBool = AtomicBool::new(false);

#[tauri::command(async)]
fn start_info() -> Value {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let found = install::installed();
    let path = image::wallpaper_path();
    let edge = |top| image::load(&path, 256, SIIGBF_BIGGERSIZEOK).ok().map(|p| image::edge_colors(&p, 1, top)[0]);
    json!({
        "version": install::VERSION, "test": install::PAYLOAD.is_empty(),
        "installed": found.as_ref().map(|f| &f.version), "newer": found.as_ref().is_some_and(|f| install::newer(&f.version, install::VERSION)),
        "saved": settings::saved(), "defaults": settings::Settings::default(), "autostart": logon::enabled(),
        "desktop": found.is_none() || install::desktop_link().is_some_and(|l| l.exists()),
        "accent": accent::accent(), "tint": { "bottom": edge(false), "top": edge(true) },
        "wallpaper": image::thumbnail_png(&path, 1280).map(|p| image::data_url(&p)),
    })
}

/// 이 파일보다 새 버전이 있는지. 확인하지 못하면 오류.
#[tauri::command]
async fn check_latest(app: AppHandle) -> Result<Value, String> {
    let latest = latest::check(&app).await.map_err(|e| e.to_string())?;
    let version = latest.as_deref().unwrap_or(install::VERSION);
    Ok(json!({ "latest": latest, "newer": install::installed().is_some_and(|f| install::newer(&f.version, version)) }))
}

/// values에는 바꾼 설정만 온다. 나머지는 파일에 있던 값을 그대로 둔다. 설치한 버전과, 최신 버전을 받지 못해 안에 든 것을 썼는지를 돌려준다.
#[tauri::command]
async fn run_install(app: AppHandle, values: Map<String, Value>, autostart: bool, desktop: bool) -> Result<Value, String> {
    if BUSY.swap(true, SeqCst) {
        return Err("이미 설치하고 있습니다.".into());
    }
    let done = install_all(app, values, autostart, desktop).await;
    BUSY.store(false, SeqCst);
    done
}

async fn install_all(app: AppHandle, values: Map<String, Value>, autostart: bool, desktop: bool) -> Result<Value, String> {
    let (mut fresh, mut missed) = (None, false);
    if let Some(update) = latest::found() {
        let _ = app.emit("step", "download");
        let version = update.version.clone();
        match latest::download(update, |percent| drop(app.emit("progress", percent))).await {
            Ok(bytes) => fresh = Some((bytes, version)),
            Err(e) => {
                eprintln!("최신 버전을 받지 못했습니다: {e}");
                missed = true;
            }
        }
    }
    if missed && install::installed().is_some_and(|f| install::newer(&f.version, install::VERSION)) {
        return Err("최신 버전을 받지 못했습니다. 인터넷 연결을 확인하고 다시 시도해 주세요.".into());
    }
    let work = move || {
        let step = |name: &str| drop(app.emit("step", name));
        let (bytes, version) = fresh.as_ref().map_or((install::PAYLOAD, install::VERSION), |(b, v)| (b, v));
        step("files");
        if install::PAYLOAD.is_empty() {
            std::thread::sleep(Duration::from_millis(1500));
            step("settings");
            std::thread::sleep(Duration::from_millis(1500));
        } else {
            let exe = install::files(bytes, version)?;
            step("settings");
            install::apply(&exe, values, autostart, desktop)?;
        }
        Ok(json!({ "version": version, "missed": missed }))
    };
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

#[tauri::command(async)]
fn launch() -> Result<(), String> {
    if install::PAYLOAD.is_empty() {
        return Ok(());
    }
    install::launch()
}

fn main() {
    // 배포 확인과 자동 설치용. 설정을 묻지 않고 안에 든 버전만 설치한다.
    if std::env::args().any(|a| a.eq_ignore_ascii_case("/S")) {
        std::process::exit(install::files(install::PAYLOAD, install::VERSION).is_err() as i32);
    }
    // 설치 창을 그릴 WebView2가 없으면 원래 설치 화면을 연다. 그쪽이 WebView2까지 받아 준다.
    if tauri::webview_version().is_err() {
        std::process::exit(install::plain().is_err() as i32);
    }
    unsafe {
        let _mutex = CreateMutexW(None, false, w!("Local\\RenewDesk.Setup"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(window) = FindWindowW(w!("Tauri Window"), w!("RenewDesk 설치")) {
                let _ = ShowWindow(window, SW_RESTORE);
                let _ = SetForegroundWindow(window);
            }
            return;
        }
    }
    // 화면 자료를 임시 폴더에 두어, 설치가 끝나면 흔적을 남기지 않는다.
    let data = std::env::temp_dir().join(format!("renewdesk-setup-view-{}", std::process::id()));
    let folder = data.clone();
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![start_info, check_latest, run_install, launch])
        .setup(move |app| {
            WebviewWindowBuilder::new(app, "setup", WebviewUrl::App("setup.html".into()))
                .title("RenewDesk 설치")
                .inner_size(960., 700.)
                .resizable(false)
                .maximizable(false)
                .decorations(false)
                .center()
                .background_color(tauri::window::Color(16, 16, 14, 255))
                .data_directory(folder)
                .build()?;
            Ok(())
        })
        .on_window_event(|_, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if BUSY.load(SeqCst) {
                    api.prevent_close();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("설치 창을 열지 못했습니다.");
    app.run_return(|_, _| {});
    // WebView2가 파일을 놓을 때까지 잠깐 기다린다.
    for _ in 0..20 {
        if std::fs::remove_dir_all(&data).is_ok() || !data.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}
