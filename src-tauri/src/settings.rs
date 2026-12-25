//! 설정 파일(%APPDATA%\RenewDesk\settings.json)과 자동 실행 등록.
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::{fs, sync::Mutex};
use windows_registry::CURRENT_USER;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Settings {
    /// true면 Windows 작업 표시줄을 숨기고 이 바로 대체한다.
    pub replace_taskbar: bool,
    /// Alt+Tab을 창 미리보기 전환기로 바꾼다.
    pub replace_alt_tab: bool,
    /// Alt+Space로 검색을 연다.
    pub alt_space: bool,
    /// 시작 단추로 Windows 시작 메뉴 대신 자체 시작 화면을 연다.
    pub own_start: bool,
    /// Windows 키로도 자체 시작 화면을 연다.
    pub win_key: bool,
    /// Windows 알림 배너 대신 자체 카드로 띄운다.
    pub own_toast: bool,
    /// "bottom" 또는 "top"
    pub position: String,
    /// 밝기·소리 막대 색. "white", "accent" 또는 "#rrggbb"
    pub slider_color: String,
    /// 세계 시각 위젯의 시간대(IANA 이름)
    pub world_zone: String,
    pub city: String,
    pub latitude: f64,
    pub longitude: f64,
    /// 웹 검색에 쓸 곳. apps::search_url 참고
    pub search_engine: String,
    /// 서브모니터에도 바를 띄운다.
    pub all_monitors: bool,
    /// 전체 화면 앱을 쓰는 동안 바를 숨긴다.
    pub hide_on_fullscreen: bool,
    /// Windows Media 폴더의 소리 이름. "none"이면 무음
    pub timer_sound: String,
    pub timer_ring_seconds: u64,
    /// 새 버전을 스스로 받아 설치한다.
    pub auto_update: bool,
    /// 바에서 직접 고정한 앱(실행 파일 경로나 `shell:AppsFolder\앱 ID`)
    pub bar_pins: Vec<String>,
    /// Windows에는 고정돼 있지만 바에서 뺀 앱의 바로 가기
    pub bar_unpins: Vec<String>,
    /// 화면에서만 쓰는 나머지 설정. 이름과 기본값은 ui/defaults.js에 있다.
    #[serde(flatten)]
    pub ui: serde_json::Map<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            replace_taskbar: true,
            replace_alt_tab: true,
            alt_space: true,
            own_start: true,
            win_key: true,
            own_toast: true,
            position: "bottom".into(),
            slider_color: "white".into(),
            world_zone: "Asia/Seoul".into(),
            city: "서울".into(),
            latitude: 37.5665,
            longitude: 126.978,
            search_engine: "google".into(),
            all_monitors: true,
            hide_on_fullscreen: true,
            timer_sound: "Alarm01".into(),
            timer_ring_seconds: 60,
            auto_update: true,
            bar_pins: Vec::new(),
            bar_unpins: Vec::new(),
            ui: Default::default(),
        }
    }
}

static CURRENT: Mutex<Option<Settings>> = Mutex::new(None);

pub fn dir() -> PathBuf {
    let dir = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("RenewDesk");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// 쓰다가 전원이 꺼지거나 디스크가 차도 원래 파일이 남도록, 옆에 다 쓴 뒤 이름을 바꾼다.
pub fn write(file: &Path, text: &str) -> std::io::Result<()> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut name = file.as_os_str().to_owned();
    name.push(format!(".{}.tmp", std::process::id()));
    let part = PathBuf::from(name);
    let done = fs::File::create(&part).and_then(|mut f| {
        f.write_all(text.as_bytes())?;
        f.sync_all()
    });
    done.and_then(|_| fs::rename(&part, file)).inspect_err(|_| drop(fs::remove_file(&part)))
}

/// 저장된 설정. 파일이 없거나 읽을 수 없으면 None.
pub fn saved() -> Option<Settings> {
    serde_json::from_str(&fs::read_to_string(dir().join("settings.json")).ok()?).ok()
}

pub fn get() -> Settings {
    CURRENT.lock().unwrap().get_or_insert_with(|| saved().unwrap_or_default()).clone()
}

/// 바에 놓은 위젯인지. 배치를 바꾼 적이 없으면 기본 배치로 보고 true.
pub fn uses_widget(id: &str) -> bool {
    match get().ui.get("widget_layout") {
        Some(layout) if layout.is_object() => ["left", "right"].iter().any(|side| layout[*side].as_array().is_some_and(|list| list.iter().any(|w| w == id))),
        _ => true,
    }
}

pub fn set(value: Settings) -> Result<(), String> {
    let json = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    write(&dir().join("settings.json"), &json).map_err(|e| e.to_string())?;
    *CURRENT.lock().unwrap() = Some(value);
    Ok(())
}

pub fn autostart() -> bool {
    CURRENT_USER.open(RUN_KEY).and_then(|k| k.get_string("RenewDesk")).is_ok()
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    register(on, &exe)
}

/// 설치 창은 자기가 아니라 설치한 앱을 등록한다.
pub fn register(on: bool, exe: &std::path::Path) -> Result<(), String> {
    let key = CURRENT_USER.create(RUN_KEY).map_err(|e| e.to_string())?;
    if on {
        key.set_string("RenewDesk", format!("\"{}\"", exe.display())).map_err(|e| e.to_string())
    } else if autostart() {
        key.remove_value("RenewDesk").map_err(|e| e.to_string())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writing_replaces_the_whole_file() {
        let folder = std::env::temp_dir().join(format!("renewdesk-write-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.json");
        write(&file, "길고 긴 처음 내용").unwrap();
        write(&file, "짧게").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "짧게");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        // 쓸 수 없는 자리면 오류를 알리고 찌꺼기를 남기지 않는다.
        assert!(write(&folder.join("없음").join("a.json"), "x").is_err());
        assert!(write(&folder, "x").is_err());
        fs::remove_dir_all(&folder).unwrap();
        assert!(!folder.with_extension(format!("{}.tmp", std::process::id())).exists());
    }
    #[test]
    fn missing_fields_use_defaults() {
        let s: Settings = serde_json::from_str(r#"{"position":"top"}"#).unwrap();
        assert_eq!(s.position, "top");
        assert!(s.replace_taskbar);
        assert_eq!(s.slider_color, "white");
        assert_eq!(s.city, "서울");
    }
    #[test]
    fn ui_only_fields_survive_a_round_trip() {
        let s: Settings = serde_json::from_str(r#"{"clock_24":true,"position":"top"}"#).unwrap();
        assert_eq!(s.ui.len(), 1);
        let again: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(again, s);
    }
}
