// 콘솔 창에 딸려 실행되면 그 창을 닫을 때 복구 프로세스까지 함께 끝난다.
#![windows_subsystem = "windows"]
mod accent;
mod apps;
mod avatar;
mod bluetooth;
mod browser;
mod buds;
mod call;
mod center;
mod chzzk;
mod cli;
mod controls;
mod files;
mod glass;
mod image;
mod jump;
mod location;
mod logon;
mod media;
mod network;
mod notify;
mod overlay;
mod preview;
mod queue;
mod settings;
mod sound;
mod start;
mod switcher;
mod system;
mod taskbar;
mod timer;
mod tray;
mod update;
mod usage;
mod widgets;

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, WebviewWindow};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// 화면이 준비되면 현재 상태를 한 번 받아 간다.
#[tauri::command(async)]
fn ready(app: AppHandle) -> Value {
    system::com();
    overlay::send_tint(&app);
    json!({ "settings": settings::get(), "defaults": settings::Settings::default(), "version": env!("CARGO_PKG_VERSION"), "autostart": logon::enabled(), "apps": apps::refresh(), "accent": accent::accent(), "glass": glass::enabled(),
        "tray": tray::list(), "timer": timer::get(), "buds": buds::current(), "widgets": widgets::current(), "notices": notify::list(), "call": call::current(), "media": media::current(), "chzzk": chzzk::current(), "claudeLinked": widgets::claude_linked(), "update": update::current() })
}

#[tauri::command(async)]
fn save_settings(app: AppHandle, window: WebviewWindow, value: settings::Settings, autostart: bool) -> Result<(), String> {
    system::com();
    let before = settings::get();
    let (alt_tab, alt_space, win_key) = (value.replace_alt_tab, value.alt_space, value.own_start && value.win_key);
    let moved = before.position != value.position;
    // 자리를 다시 잡으면 다른 창까지 움직이므로 필요할 때만 한다.
    let relayout = moved || before.replace_taskbar != value.replace_taskbar;
    settings::set(value)?;
    // 다른 모니터의 바도 같은 설정으로 맞춘다.
    let _ = app.emit("settings", json!({ "value": settings::get(), "autostart": autostart, "from": window.label() }));
    switcher::set_enabled(alt_tab, alt_space, win_key);
    if autostart != logon::enabled() {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        logon::set(autostart, &exe)?;
    }
    if relayout {
        overlay::relayout();
    }
    if moved {
        overlay::send_tint(&app);
    }
    Ok(())
}

#[tauri::command]
fn set_hits(window: WebviewWindow, rects: Vec<overlay::Rect>) {
    overlay::set_hits(&window, rects);
}

#[tauri::command(async)]
fn set_glass(app: AppHandle, window: WebviewWindow, shapes: Vec<glass::Shape>, liquid: bool) {
    let Ok(hwnd) = window.hwnd().map(|h| h.0 as isize) else { return };
    let _ = app.run_on_main_thread(move || glass::show(hwnd, &shapes, liquid));
}

#[tauri::command(async)]
fn app_action(id: String, action: String) {
    system::com();
    match action.as_str() {
        "activate" => apps::activate(&id),
        "new" => apps::open_new(&id),
        "close" => apps::close_all(&id),
        _ => {}
    }
}

/// 앱 아이콘의 우클릭 메뉴에 보일 것.
#[tauri::command(async)]
fn app_menu(id: String) -> Option<jump::Menu> {
    system::com();
    jump::menu(&id)
}

/// key가 있으면 점프 목록의 항목을, 없으면 앱이나 창을 다룬다.
#[tauri::command(async)]
fn app_menu_act(id: String, action: String, key: Option<String>) -> Result<(), String> {
    system::com();
    match key {
        Some(key) => jump::item(&id, key, action),
        None => jump::act(&id, action),
    }
}

/// 고정하거나 뺀 뒤의 설정값.
#[tauri::command(async)]
fn toggle_pin(id: String) -> Option<Value> {
    system::com();
    apps::toggle_pin(&id).map(|(pins, unpins)| json!({ "bar_pins": pins, "bar_unpins": unpins }))
}

/// 전환기에서 창을 고르거나(`switch`) 닫거나(`close`) 그만둘 때(`end`) 부른다.
#[tauri::command(async)]
fn window_action(app: AppHandle, hwnd: isize, action: String, round: Option<usize>) {
    match action.as_str() {
        "switch" => switcher::finish(&app, round.unwrap_or(0), Some(hwnd)),
        "close" => apps::close(hwnd),
        _ => switcher::finish(&app, round.unwrap_or(0), None),
    }
}

#[tauri::command(async)]
fn tray_click(id: String, button: String) {
    system::com();
    tray::click(&id, &button);
}

#[tauri::command(async)]
fn typing(window: WebviewWindow, on: bool, restore: bool) {
    if on {
        overlay::start_typing(&window);
    } else {
        overlay::stop_typing(&window, restore);
    }
}

#[tauri::command(async)]
fn installed_apps() -> Vec<apps::Installed> {
    system::com();
    apps::installed()
}

/// CPU·메모리·GPU·디스크를 많이 쓰는 프로그램
#[tauri::command(async)]
fn programs() -> Value {
    system::com();
    usage::programs()
}

#[tauri::command(async)]
fn app_icon(id: String) -> Option<String> {
    system::com();
    apps::app_icon(&id)
}

#[tauri::command(async)]
fn open_result(kind: String, value: String) {
    system::com();
    match kind.as_str() {
        "app" => apps::launch_installed(&value),
        "file" => apps::open_file(&value),
        "folder" => files::reveal(&value),
        "url" => apps::open_url(&value),
        "window" => apps::switch_to(value.parse().unwrap_or(0)),
        _ => apps::search_web(&value),
    }
}

#[tauri::command(async)]
fn locate() -> Result<location::Spot, &'static str> {
    system::com();
    location::find()
}

#[tauri::command(async)]
fn notice_action(name: String, id: u32, button: Option<usize>) -> Result<(), String> {
    system::com();
    match name.as_str() {
        "open" => notify::open(id, button)?,
        "clear" => notify::clear(),
        _ => notify::remove(id),
    }
    Ok(())
}

#[tauri::command(async)]
fn find_files(query: String, limit: usize) -> Vec<files::Found> {
    files::find(&query, limit)
}

#[tauri::command(async)]
fn open_windows() -> Vec<apps::OpenWindow> {
    system::com();
    apps::open_windows()
}

#[tauri::command(async)]
fn app_windows(id: String) -> Vec<apps::OpenWindow> {
    system::com();
    apps::windows_of(&id)
}

#[tauri::command(async)]
fn window_shot(hwnd: isize) -> Option<String> {
    preview::shot(hwnd)
}

/// 0이면 비추기를 끝낸다.
#[tauri::command(async)]
fn peek_window(window: WebviewWindow, hwnd: isize) {
    if let Ok(bar) = window.hwnd() {
        preview::peek(hwnd, windows::Win32::Foundation::HWND(bar.0));
    }
}

#[tauri::command(async)]
fn start_pins() -> Result<Vec<String>, String> {
    system::com();
    start::pins()
}

#[tauri::command(async)]
fn recent_files() -> Vec<start::Recent> {
    system::com();
    start::recent()
}

#[tauri::command(async)]
fn timer_action(app: AppHandle, action: String, ms: u64) {
    timer::act(&app, &action, ms);
}

#[tauri::command(async)]
fn link_claude(on: bool) -> Result<(), String> {
    widgets::link_claude(on)
}

#[tauri::command(async)]
fn status() -> system::Status {
    system::status()
}

#[tauri::command(async)]
fn panel() -> system::Panel {
    system::panel()
}

#[tauri::command(async)]
fn set_volume(percent: u32) -> Result<(), String> {
    system::set_volume(percent)
}

#[tauri::command(async)]
fn set_brightness(percent: u32) -> Option<u32> {
    system::brightness(Some(percent))
}

/// 퀵패널 안쪽 화면에 보일 장치 목록.
#[tauri::command(async)]
fn devices(kind: String, scan: bool) -> Result<Value, String> {
    system::com();
    Ok(match kind.as_str() {
        "bt" => json!(bluetooth::paired()),
        "sound" => json!(sound::get()),
        "net" => json!(network::get()),
        "wifi" => json!(network::wifi(scan)?),
        "power" => json!(system::power_mode()),
        _ => return Err(format!("알 수 없는 장치 종류: {kind}")),
    })
}

#[tauri::command(async)]
fn device_action(app: AppHandle, name: String, id: String, value: String) -> Result<(), String> {
    system::com();
    match name.as_str() {
        "bt-connect" => bluetooth::connect(&id, true),
        "bt-disconnect" => bluetooth::connect(&id, false),
        "bt-scan" => {
            bluetooth::scan(app);
            Ok(())
        }
        "bt-stop" => {
            bluetooth::stop_scan();
            Ok(())
        }
        "bt-pair" => bluetooth::pair(app, &id),
        "bt-answer" => {
            bluetooth::answer(value == "yes");
            Ok(())
        }
        "bt-remove" => bluetooth::unpair(&id),
        "sound-default" => sound::set_default(&id).map_err(|e| e.message()),
        "level" => sound::set_level(&id, value.parse().unwrap_or(0)).map_err(|e| e.message()),
        "app-mute" => sound::toggle_app_mute(&id).map_err(|e| e.message()),
        "wifi-connect" => network::connect(&id, &value),
        "wifi-disconnect" => network::disconnect(),
        "power" => system::set_power_mode(&id),
        _ => Err(format!("알 수 없는 동작: {name}")),
    }
}

#[tauri::command(async)]
fn call_details() -> Option<call::Details> {
    system::com();
    call::details()
}

/// Spotify에서 다음에 나올 곡들. `one`이면 바로 다음 곡만 빠르게 읽는다.
#[tauri::command(async)]
fn track_queue(one: bool) -> Result<Vec<queue::Track>, String> {
    if one { Ok(queue::next().into_iter().collect()) } else { queue::list() }
}

#[tauri::command(async)]
fn act(app: AppHandle, name: String) -> Result<(), String> {
    system::com();
    match name.as_str() {
        "start" => apps::press(&[VK_LWIN]),
        "voice" => apps::press(&[VK_LWIN, VK_H]),
        "open-quick" => apps::press(&[VK_LWIN, VK_A]),
        "notifications" => apps::press(&[VK_LWIN, VK_N]),
        "wifi" | "bluetooth" => system::toggle_radio(&name)?,
        "mute" => system::toggle_mute(false)?,
        "mic" => system::toggle_mute(true)?,
        "dark" => system::toggle_dark()?,
        "night" => {
            system::toggle_night()?;
        }
        "lock" => unsafe { LockWorkStation() }.map_err(|e| e.message())?,
        "sleep" | "signout" | "restart" | "shutdown" => start::power(&name)?,
        "trash" => files::empty_trash()?,
        "github" => widgets::refresh_github(&app, 60),
        "chzzk" => chzzk::refresh(),
        "chzzk-connect" => chzzk::connect(app),
        "chzzk-disconnect" => chzzk::disconnect(),
        "github-connect" => widgets::connect_github(app)?,
        _ if name.starts_with("media-") => media::control(&name[6..])?,
        "call-mic" => controls::click(controls::Button::Mic)?,
        "call-deaf" => controls::click(controls::Button::Deaf)?,
        "call-leave" => call::leave()?,
        "call-open" => call::show(),
        "snip" => apps::launch("ms-screenclip:"),
        "open-network" => apps::launch("ms-settings:network"),
        "open-bluetooth" => apps::launch("ms-settings:bluetooth"),
        "open-sound" => apps::launch("ms-settings:sound"),
        "open-power" => apps::launch("ms-settings:powersleep"),
        "open-notifications" => apps::launch("ms-settings:notifications"),
        "open-location" => apps::launch("ms-settings:privacy-location"),
        "open-background" => apps::launch("ms-settings:personalization-background"),
        "open-settings" => apps::launch("ms-settings:"),
        _ if name.starts_with("ms-settings:") => apps::launch(&name),
        "avatar-pick" => avatar::pick()?,
        "avatar-reset" => avatar::reset()?,
        "peek" => overlay::peek(),
        "update-check" => update::ask(false)?,
        "update-install" => update::ask(true)?,
        "quit" => app.exit(0),
        _ => return Err(format!("알 수 없는 동작: {name}")),
    }
    Ok(())
}

/// 끝내기 전에 Windows를 원래대로 되돌린다.
fn cleanup() {
    preview::end();
    overlay::stop();
    std::thread::sleep(std::time::Duration::from_millis(50));
    overlay::release();
    taskbar::leave();
    notify::restore();
    system::night_off();
}

/// 본체가 어떤 이유로 끝나든 작업 표시줄과 화면 색을 되돌리는 보조 프로세스.
fn watchdog(pid: u32) {
    // 설치 프로그램이 이 프로세스까지 끝났는지 알 수 있게 한다.
    let _mutex = unsafe { CreateMutexW(None, true, update::WATCHDOG_MUTEX) };
    let original = system::gamma();
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(process, INFINITE);
        }
    }
    taskbar::leave();
    notify::restore();
    if let Some(ramp) = original {
        system::set_gamma(&ramp);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--claude-status") => return widgets::receive_claude_status(false),
        Some("--claude-status-pass") => return widgets::receive_claude_status(true),
        Some("--restore") => {
            taskbar::restore();
            return notify::restore();
        }
        Some("--stop") => return update::stop(),
        Some("--uninstall") => return update::uninstall(),
        Some("--watchdog") => return watchdog(args.get(2).and_then(|p| p.parse().ok()).unwrap_or(0)),
        _ => {}
    }
    unsafe {
        // 핸들은 프로세스가 끝날 때까지 유지해야 한다.
        let _mutex = CreateMutexW(None, true, update::MAIN_MUTEX);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
    }
    // 로그인 직후에는 탐색기보다 먼저 켜질 수 있다. 작업 표시줄이 생긴 뒤라야 원래 상태를 읽고 숨길 수 있다.
    taskbar::wait(std::time::Duration::from_secs(30));
    let watchdog = std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).args(["--watchdog", &std::process::id().to_string()]).spawn());
    if let Err(e) = watchdog {
        eprintln!("복구 프로세스를 시작하지 못해 종료합니다: {e}");
        return;
    }
    // 작업 스케줄러가 켜면 System32에서 시작하는데, 여는 앱들이 이 폴더를 물려받는다.
    if let Some(home) = std::env::var_os("USERPROFILE") {
        let _ = std::env::set_current_dir(home);
    }
    tray::listen();
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        // 기본값이면 이 창이 앞에 있는 동안 원시 입력을 받느라 키보드 후크가 불리지 않는다.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .invoke_handler(tauri::generate_handler![
            ready, save_settings, set_hits, set_glass, app_action, window_action, tray_click, typing, installed_apps, app_icon, programs,
            open_result, timer_action, link_claude, status, panel, set_volume, set_brightness, act, devices, device_action, start_pins, recent_files, notice_action, find_files, open_windows, call_details, track_queue, app_windows, window_shot, peek_window, app_menu, app_menu_act, toggle_pin, locate
        ])
        .setup(|app| {
            let window = overlay::main_bar(app.handle()).ok_or("바 창이 없습니다.")?;
            glass::start(windows::Win32::Foundation::HWND(window.hwnd()?.0));
            overlay::start(app.handle().clone(), window);
            overlay::watch_apps(app.handle().clone());
            let s = settings::get();
            switcher::set_enabled(s.replace_alt_tab, s.alt_space, s.own_start && s.win_key);
            timer::load();
            apps::watch_recent();
            switcher::start(app.handle().clone());
            tray::start(app.handle().clone());
            buds::watch(app.handle().clone());
            usage::watch(app.handle().clone());
            widgets::watch(app.handle().clone());
            notify::watch(app.handle().clone());
            call::watch(app.handle().clone());
            controls::watch();
            media::watch(app.handle().clone());
            chzzk::watch(app.handle().clone());
            update::watch(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("RenewDesk를 시작하지 못했습니다.")
        .run(|_, event| {
            if let tauri::RunEvent::Exit = event {
                cleanup();
            }
        });
}
