//! 파일 설치, 고른 설정 저장, 바로 가기 정리.
use crate::logon;
use crate::settings::{self, Settings};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath, KF_FLAG_DEFAULT};
use windows_registry::CURRENT_USER;

pub const VERSION: &str = env!("APP_VERSION");
/// 이 버전의 NSIS 설치 파일. 디버그 빌드에서는 비어 있고, 그때는 설치하는 시늉만 한다.
pub const PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.exe"));

pub struct Installed {
    pub version: String,
    pub exe: PathBuf,
}

/// 설치된 RenewDesk. 등록 정보만 남고 파일이 없으면 None.
pub fn installed() -> Option<Installed> {
    let key = CURRENT_USER.open(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RenewDesk").ok()?;
    let exe = Path::new(key.get_string("InstallLocation").ok()?.trim_matches('"')).join("renewdesk.exe");
    exe.exists().then(|| Installed { version: key.get_string("DisplayVersion").unwrap_or_default(), exe })
}

/// a가 b보다 새 버전인지.
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| v.split(['-', '+']).next().unwrap_or("").split('.').map(|n| n.parse().unwrap_or(0)).collect::<Vec<u32>>();
    parts(a) > parts(b)
}

/// 내려받은 파일이 섞이지 않는 새 폴더에 설치 파일을 꺼내 실행하고 지운다.
fn run(payload: &[u8], arguments: &[&str]) -> Result<(), String> {
    if payload.is_empty() {
        return Err("시험용 빌드에는 설치 파일이 없습니다.".into());
    }
    let dir = env::temp_dir().join(format!("renewdesk-setup-{}", std::process::id()));
    fs::create_dir(&dir).map_err(|e| format!("임시 폴더를 만들지 못했습니다. ({e})"))?;
    let file = dir.join("RenewDesk_setup.exe");
    let done = fs::write(&file, payload)
        .map_err(|e| format!("설치 파일을 꺼내지 못했습니다. 디스크 공간을 확인해 주세요. ({e})"))
        .and_then(|_| Command::new(&file).args(arguments).status().map_err(|e| format!("설치 파일을 실행하지 못했습니다. ({e})")))
        .and_then(|status| status.success().then_some(()).ok_or_else(|| format!("파일을 설치하지 못했습니다. (코드 {})", status.code().unwrap_or(-1))));
    let _ = fs::remove_dir_all(&dir);
    done
}

/// 묻지 않고 설치한 뒤 실행 파일 위치를 돌려준다. 실행 중인 RenewDesk는 NSIS가 먼저 정상 종료한다.
pub fn files(payload: &[u8], version: &str) -> Result<PathBuf, String> {
    run(payload, &["/S"])?;
    let found = installed().ok_or("설치한 파일을 찾지 못했습니다.")?;
    (found.version == version).then_some(found.exe).ok_or("새 버전으로 바뀌지 않았습니다. 더 새로운 버전이 설치돼 있는지 확인해 주세요.".into())
}

/// NSIS의 원래 설치 화면을 연다.
pub fn plain() -> Result<(), String> {
    run(PAYLOAD, &[])
}

pub fn desktop_link() -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.as_ptr() as *const _));
        Some(PathBuf::from(text?).join("RenewDesk.lnk"))
    }
}

/// 고른 값만 덮어쓴다. 하나라도 형식이 맞지 않으면 원래 설정을 그대로 둔다.
fn merge(base: Settings, values: Map<String, Value>) -> Result<Settings, String> {
    let mut all = serde_json::to_value(base).map_err(|e| e.to_string())?;
    all.as_object_mut().ok_or("설정 형식이 올바르지 않습니다.")?.extend(values);
    serde_json::from_value(all).map_err(|e| e.to_string())
}

pub fn apply(exe: &Path, values: Map<String, Value>, autostart: bool, desktop: bool) -> Result<(), String> {
    let saved = |e: String| format!("RenewDesk는 설치했지만 설정을 저장하지 못했습니다. ({e})");
    if !values.is_empty() {
        settings::set(merge(settings::saved().unwrap_or_default(), values).map_err(saved)?).map_err(saved)?;
    }
    logon::set(autostart, exe).map_err(saved)?;
    // 조용한 설치는 바로 가기를 늘 만든다.
    if let Some(link) = desktop_link().filter(|l| !desktop && l.exists()) {
        fs::remove_file(link).map_err(|e| saved(e.to_string()))?;
    }
    Ok(())
}

pub fn launch() -> Result<(), String> {
    let exe = installed().ok_or("설치한 RenewDesk를 찾지 못했습니다.")?.exe;
    let dir = exe.parent().unwrap_or(Path::new("."));
    Command::new(&exe).current_dir(dir).spawn().map(drop).map_err(|e| format!("RenewDesk를 실행하지 못했습니다. ({e})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("0.1.10", "0.1.9"));
        assert!(!newer("0.1.4", "0.1.4"));
        assert!(!newer("0.1.4", "0.2.0"));
        assert!(!newer("", "0.1.0"));
    }
    #[test]
    fn merging_keeps_everything_else() {
        let base: Settings = serde_json::from_str(r#"{"position":"top","city":"부산","clock_24":true,"start_pins":["a"]}"#).unwrap();
        let values = json!({ "position": "bottom", "glass": 80 }).as_object().unwrap().clone();
        let next = merge(base, values).unwrap();
        assert_eq!((next.position.as_str(), next.city.as_str()), ("bottom", "부산"));
        assert_eq!((&next.ui["clock_24"], &next.ui["start_pins"], &next.ui["glass"]), (&json!(true), &json!(["a"]), &json!(80)));
    }
    #[test]
    fn wrong_types_are_refused() {
        let values = json!({ "latitude": "서울" }).as_object().unwrap().clone();
        assert!(merge(Settings::default(), values).is_err());
    }
}
