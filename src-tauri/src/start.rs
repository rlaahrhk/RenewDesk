//! 시작 화면 자료: Windows 시작 메뉴의 고정 앱, 최근에 연 파일, 전원.
use crate::{apps, settings};
use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const RECENT_MAX: usize = 6;

#[derive(Debug, PartialEq)]
enum Pinned {
    Id(String),
    Link(String),
}

fn parse_layout(text: &str) -> Vec<Pinned> {
    let json: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    let text = |v: &serde_json::Value, key: &str| v[key].as_str().map(str::to_owned);
    json["pinnedList"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            text(p, "packagedAppId").or_else(|| text(p, "desktopAppId")).map(Pinned::Id).or_else(|| text(p, "desktopAppLink").map(Pinned::Link))
        })
        .collect()
}

/// `%APPDATA%\...`처럼 맨 앞에 환경 변수가 오는 경로를 푼다.
fn expand(path: &str) -> PathBuf {
    let parts = path.strip_prefix('%').and_then(|p| p.split_once('%'));
    match parts.and_then(|(name, rest)| Some((std::env::var(name).ok()?, rest))) {
        Some((dir, rest)) => PathBuf::from(dir + rest),
        None => path.into(),
    }
}

/// Windows 시작 메뉴에 고정된 앱의 ID. 고정 목록 파일은 암호화되어 있어 Windows가 제공하는 내보내기 명령을 쓴다.
pub fn pins() -> Result<Vec<String>, String> {
    let file = settings::dir().join("start-layout.json");
    let done = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", "Export-StartLayout -Path $env:RENEWDESK_LAYOUT"])
        .env("RENEWDESK_LAYOUT", &file)
        .creation_flags(CREATE_NO_WINDOW.0)
        .status();
    let text = std::fs::read_to_string(&file);
    let _ = std::fs::remove_file(&file);
    let text = match (done, text) {
        (Ok(status), Ok(text)) if status.success() => text,
        _ => return Err("Windows 시작 메뉴의 고정 앱을 읽지 못했습니다.".into()),
    };
    let installed = apps::installed();
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let mut ids: Vec<String> = Vec::new();
    for pin in parse_layout(&text) {
        let found = match &pin {
            Pinned::Id(id) => installed.iter().find(|a| same(&a.id, id)),
            Pinned::Link(link) => {
                let (name, id) = apps::link_app(&expand(link)).unwrap_or_default();
                installed.iter().find(|a| !id.is_empty() && same(&a.id, &id)).or_else(|| installed.iter().find(|a| same(&a.name, &name)))
            }
        };
        if let Some(app) = found.filter(|a| !ids.contains(&a.id)) {
            ids.push(app.id.clone());
        }
    }
    Ok(ids)
}

#[derive(Serialize)]
pub struct Recent {
    name: String,
    path: String,
    /// 마지막으로 연 시각(유닉스 밀리초)
    at: u64,
    icon: Option<String>,
}

/// 최근에 연 파일. Windows가 남긴 바로 가기를 새것부터 읽고, 지워진 파일과 폴더는 뺀다.
pub fn recent() -> Vec<Recent> {
    let dir = Path::new(&std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Recent");
    let mut links: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    links.sort_by(|a, b| b.cmp(a));
    let mut list: Vec<Recent> = Vec::new();
    for (time, link) in links {
        let Some(path) = apps::link_target(&link) else { continue };
        // 연결이 끊긴 네트워크 경로는 확인하는 데 오래 걸려 건너뛴다.
        if path.starts_with(r"\\") || !Path::new(&path).is_file() || list.iter().any(|r| r.path == path) {
            continue;
        }
        let name = Path::new(&path).file_name().unwrap_or_default().to_string_lossy().into_owned();
        let at = time.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let icon = apps::file_icon(&path);
        list.push(Recent { name, path, at, icon });
        if list.len() == RECENT_MAX {
            break;
        }
    }
    list
}

/// 저장하지 않은 문서가 있으면 앱이 막을 수 있도록 강제 종료 옵션은 쓰지 않는다.
pub fn power(name: &str) -> Result<(), String> {
    let args: &[&str] = match name {
        "sleep" => {
            return if unsafe { SetSuspendState(false, false, false) } { Ok(()) } else { Err("절전 모드로 들어가지 못했습니다.".into()) };
        }
        "signout" => &["/l"],
        "restart" => &["/r", "/t", "0"],
        _ => &["/s", "/hybrid", "/t", "0"],
    };
    Command::new("shutdown.exe").args(args).creation_flags(CREATE_NO_WINDOW.0).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_keeps_order_and_skips_unknown_entries() {
        let text = "\u{feff}{\"pinnedList\":[{\"desktopAppLink\":\"%APPDATA%\\\\a.lnk\"},{\"other\":1},{\"packagedAppId\":\"B!App\"}]}";
        assert_eq!(parse_layout(text), [Pinned::Link(r"%APPDATA%\a.lnk".into()), Pinned::Id("B!App".into())]);
        assert!(parse_layout("깨진 파일").is_empty());
    }
    #[test]
    fn expand_replaces_leading_variable() {
        assert_eq!(expand(r"%APPDATA%\a.lnk"), PathBuf::from(std::env::var("APPDATA").unwrap() + r"\a.lnk"));
        assert_eq!(expand(r"C:\a.lnk"), PathBuf::from(r"C:\a.lnk"));
    }
    /// 이 컴퓨터의 시작 메뉴와 최근 항목을 실제로 읽는다.
    #[test]
    #[ignore]
    fn reads_this_computer() {
        crate::system::com();
        let pins = pins().unwrap();
        println!("고정 {}개: {pins:#?}", pins.len());
        let t = std::time::Instant::now();
        let recent = recent();
        println!("최근 {}개, 아이콘 {}개, {:?}", recent.len(), recent.iter().filter(|r| r.icon.is_some()).count(), t.elapsed());
        assert!(!pins.is_empty());
    }
}
