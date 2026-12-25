//! 다른 회사의 명령줄 프로그램(gh, claude, codex)을 PC마다 다른 설치 자리에서 찾아 창 없이 부른다.
use std::collections::HashSet;
use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::{env, fs, process::Command};
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::Packaging::Appx::{GetPackagePathByFullName, GetPackagesByPackageFamily};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_registry::{CURRENT_USER, LOCAL_MACHINE};

/// "%APPDATA%\npm"처럼 적힌 환경 변수를 푼다. 없는 변수가 있으면 None.
fn expand(path: &str) -> Option<PathBuf> {
    let mut out = String::new();
    for (i, part) in path.split('%').enumerate() {
        if i % 2 == 0 {
            out.push_str(part);
        } else {
            out.push_str(&env::var(part).ok()?);
        }
    }
    (!out.trim().is_empty()).then(|| PathBuf::from(out.trim()))
}

/// 설치 프로그램과 패키지 관리자가 실행 파일을 두는 곳. PATH에 없어도 찾는다.
const PLACES: [&str; 18] = [
    r"%ProgramFiles%\GitHub CLI",
    r"%LOCALAPPDATA%\Programs\GitHub CLI",
    r"%LOCALAPPDATA%\Programs\OpenAI\Codex\bin",
    r"%LOCALAPPDATA%\Microsoft\WinGet\Links",
    r"%ProgramFiles%\WinGet\Links",
    r"%LOCALAPPDATA%\Microsoft\WindowsApps",
    r"%USERPROFILE%\.local\bin",
    r"%APPDATA%\npm",
    r"%ProgramFiles%\nodejs",
    r"%LOCALAPPDATA%\pnpm",
    r"%LOCALAPPDATA%\Yarn\bin",
    r"%USERPROFILE%\.bun\bin",
    r"%USERPROFILE%\.volta\bin",
    r"%LOCALAPPDATA%\Volta\bin",
    r"%APPDATA%\fnm\aliases\default",
    r"%USERPROFILE%\scoop\shims",
    r"%ProgramData%\scoop\shims",
    r"%ProgramData%\chocolatey\bin",
];

/// 이 앱이 켜진 뒤에 설치한 프로그램도 찾도록 PATH는 레지스트리에서 새로 읽는다.
fn folders() -> Vec<PathBuf> {
    let machine = LOCAL_MACHINE.open(r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment").and_then(|k| k.get_string("Path"));
    let user = CURRENT_USER.open("Environment").and_then(|k| k.get_string("Path"));
    let saved = [machine, user].into_iter().flatten().collect::<Vec<_>>().join(";");
    let mut seen = HashSet::new();
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .chain(saved.split(';').filter_map(expand))
        .chain(PLACES.iter().filter_map(|p| expand(p)))
        // 상대 경로는 지금 폴더에 따라 엉뚱한 파일을 가리킬 수 있다.
        .filter(|p| p.is_absolute() && seen.insert(p.to_string_lossy().trim_end_matches('\\').to_lowercase()))
        .collect()
}

/// 한 칸이 `*`인 경로에 맞는 파일. 버전이 이름에 든 폴더에서는 가장 최근 것부터.
fn matching(pattern: &str) -> Vec<PathBuf> {
    let Some((before, after)) = pattern.split_once('*') else { return Vec::new() };
    let (Some((dir, start)), Some((end, rest))) = (before.rsplit_once('\\'), after.split_once('\\')) else { return Vec::new() };
    let Some(dir) = expand(dir) else { return Vec::new() };
    let mut found: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            name.len() >= start.len() + end.len() && name.starts_with(&start.to_lowercase()) && name.ends_with(&end.to_lowercase())
        })
        .map(|e| (e.metadata().and_then(|m| m.modified()).ok(), e.path().join(rest)))
        .filter(|(_, p)| p.is_file())
        .collect();
    found.sort();
    found.into_iter().rev().map(|(_, p)| p).collect()
}

/// 스토어 앱이 설치된 폴더. WindowsApps 폴더는 훑어볼 수 없어 Windows에 묻는다.
fn package_folder(family: &str) -> Option<PathBuf> {
    let family = HSTRING::from(family);
    unsafe {
        let (mut count, mut len) = (0, 0);
        let _ = GetPackagesByPackageFamily(&family, &mut count, None, &mut len, None);
        if count == 0 {
            return None;
        }
        let (mut names, mut buf) = (vec![PWSTR::null(); count as usize], vec![0u16; len as usize]);
        if GetPackagesByPackageFamily(&family, &mut count, Some(names.as_mut_ptr()), &mut len, Some(PWSTR(buf.as_mut_ptr()))) != ERROR_SUCCESS {
            return None;
        }
        let name = HSTRING::from_wide(names.first()?.as_wide());
        let (mut path, mut len) = ([0u16; 1024], 1024);
        if GetPackagePathByFullName(&name, &mut len, Some(PWSTR(path.as_mut_ptr()))) != ERROR_SUCCESS {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&path[..(len as usize).saturating_sub(1)])))
    }
}

/// 편집기 확장이나 데스크톱 앱 안에 함께 들어 있는 것. 따로 설치한 것이 없을 때만 쓴다.
fn bundled(name: &str) -> Vec<PathBuf> {
    let patterns: Vec<String> = match name {
        "claude" => [".vscode", ".vscode-insiders", ".cursor", ".windsurf"]
            .iter()
            .map(|e| format!(r"%USERPROFILE%\{e}\extensions\anthropic.claude-code-*\resources\native-binary\claude.exe"))
            .chain([r"%LOCALAPPDATA%\Microsoft\WinGet\Packages\Anthropic.ClaudeCode_*\claude.exe".into(), r"%APPDATA%\Claude\claude-code\*\claude.exe".into()])
            .collect(),
        "codex" => [".vscode", ".vscode-insiders", ".cursor", ".windsurf"]
            .iter()
            .flat_map(|e| ["windows-x86_64", "windows-aarch64"].map(|cpu| format!(r"%USERPROFILE%\{e}\extensions\openai.chatgpt-*\bin\{cpu}\codex.exe")))
            .collect(),
        _ => Vec::new(),
    };
    let app = (name == "codex").then(|| package_folder("OpenAI.Codex_2p2nqsd0c76g0")).flatten().map(|p| p.join(r"app\resources\codex.exe"));
    app.into_iter().filter(|p| p.is_file()).chain(patterns.iter().flat_map(|p| matching(p))).collect()
}

fn find_in(name: &str, folders: &[PathBuf]) -> Option<PathBuf> {
    folders.iter().flat_map(|d| ["exe", "cmd"].map(|x| d.join(format!("{name}.{x}")))).find(|p| runnable(p))
}
/// 스토어 앱의 실행 별칭(winget 등)은 따라갈 수 없는 링크라 is_file로는 보이지 않는다.
fn runnable(p: &Path) -> bool {
    p.is_file() || fs::symlink_metadata(p).is_ok_and(|m| !m.is_dir())
}

pub fn find(name: &str) -> Option<PathBuf> {
    find_in(name, &folders()).or_else(|| bundled(name).into_iter().next())
}

/// npm으로 설치한 것은 node를 다시 찾으므로 새로 읽은 PATH를 함께 넘긴다.
pub fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    c.env("PATH", env::join_paths(folders()).unwrap_or_else(|_| env::var_os("PATH").unwrap_or_else(OsString::new)));
    c.current_dir(crate::settings::dir()).creation_flags(CREATE_NO_WINDOW.0);
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_programs_outside_path() {
        let root = env::temp_dir().join(format!("renewdesk-cli-{}", std::process::id()));
        let place = |p: &str| {
            let file = root.join(p);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, "").unwrap();
            file
        };
        let (cmd, exe) = (place(r"a\tool.cmd"), place(r"b\tool.exe"));
        place(r"a\tool"); // npm이 함께 만드는 셸 스크립트는 실행할 수 없다.
        assert_eq!(find_in("tool", &[root.join("없음"), root.join("a"), root.join("b")]), Some(cmd));
        assert_eq!(find_in("tool", &[root.join("b")]), Some(exe));
        assert_eq!(find_in("other", &[root.join("a")]), None);
        let inside = place(r"ext\maker.tool-1.2\bin\tool.exe");
        place(r"ext\maker.toolbox\readme.txt");
        assert_eq!(matching(&format!(r"{}\ext\maker.tool-*\bin\tool.exe", root.display())), [inside]);
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(expand("%없는_변수%\\x"), None);
        assert_eq!(expand(r"C:\a"), Some(r"C:\a".into()));
        assert!(folders().iter().all(|p| p.is_absolute()));
    }
    #[test]
    #[ignore = "이 컴퓨터에 설치된 것을 찾는다"]
    fn real_programs() {
        for name in ["gh", "winget", "claude", "codex"] {
            println!("{name}: {:?} / 함께 든 것 {:?}", find(name), bundled(name));
        }
    }
}
