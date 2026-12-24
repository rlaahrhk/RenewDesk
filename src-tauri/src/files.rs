//! 검색에서 찾을 파일 목록. 바탕 화면·문서·다운로드·사진·동영상·음악 폴더의 이름만 훑는다.
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;

const DEPTH: usize = 6;
const MAX: usize = 60_000;
const FRESH: Duration = Duration::from_secs(120);

struct Entry {
    path: PathBuf,
    name: String,
    folder: bool,
    time: SystemTime,
}

#[derive(Serialize, Debug)]
pub struct Found {
    name: String,
    path: String,
    /// 이름 앞쪽 폴더. 결과 아래 작은 글씨로 보인다.
    place: String,
    folder: bool,
}

static INDEX: Mutex<Option<(Instant, Vec<Entry>)>> = Mutex::new(None);

fn roots() -> Vec<PathBuf> {
    [FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Videos, FOLDERID_Music]
        .iter()
        .filter_map(|id| unsafe {
            let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let path = raw.to_string().ok();
            CoTaskMemFree(Some(raw.0 as *const _));
            path.map(PathBuf::from)
        })
        // 연결이 끊긴 네트워크 폴더는 오래 걸린다.
        .filter(|p| !p.to_string_lossy().starts_with(r"\\"))
        .collect()
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<Entry>) {
    use std::os::windows::fs::MetadataExt;
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if out.len() >= MAX {
            return;
        }
        let (Ok(meta), name) = (e.metadata(), e.file_name().to_string_lossy().into_owned()) else { continue };
        // 숨김(2)·시스템(4) 항목과 연결 폴더(0x400)는 건너뛴다. 클라우드 파일도 연결로 표시되므로 폴더만 가린다.
        let (bits, folder) = (meta.file_attributes(), meta.is_dir());
        if bits & 6 != 0 || (folder && bits & 0x400 != 0) || name.starts_with('.') || (folder && matches!(name.as_str(), "node_modules" | "target" | "__pycache__")) {
            continue;
        }
        let path = e.path();
        if folder && depth > 1 {
            walk(&path, depth - 1, out);
        }
        out.push(Entry { path, name, folder, time: meta.modified().unwrap_or(SystemTime::UNIX_EPOCH) });
    }
}

/// 낱말이 모두 들어 있으면 순위(작을수록 앞), 아니면 None.
fn rank(name: &str, words: &[String]) -> Option<usize> {
    let name = name.to_lowercase();
    let first = name.find(words.first()?.as_str())?;
    words.iter().all(|w| name.contains(w.as_str())).then_some(if first == 0 { 0 } else { 1 })
}

pub fn find(query: &str, limit: usize) -> Vec<Found> {
    let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_owned).collect();
    let mut guard = INDEX.lock().unwrap();
    if !guard.as_ref().is_some_and(|(at, _)| at.elapsed() < FRESH) {
        let mut all = Vec::new();
        for root in roots() {
            walk(&root, DEPTH, &mut all);
        }
        *guard = Some((Instant::now(), all));
    }
    let all = &guard.as_ref().unwrap().1;
    let mut hits: Vec<(usize, &Entry)> = all.iter().filter_map(|e| Some((rank(&e.name, &words)?, e))).collect();
    hits.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.time.cmp(&a.1.time)));
    hits.into_iter()
        .take(limit)
        .map(|(_, e)| Found {
            name: e.name.clone(),
            path: e.path.to_string_lossy().into_owned(),
            place: e.path.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().into_owned(),
            folder: e.folder,
        })
        .collect()
}

/// 휴지통 비우기. 되돌릴 수 없으므로 화면에서 한 번 더 확인한 뒤 부른다.
pub fn empty_trash() -> Result<(), String> {
    unsafe {
        let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        // 이미 비어 있으면 오류가 나므로 먼저 개수를 본다.
        if SHQueryRecycleBinW(None, &mut info).is_ok() && info.i64NumItems == 0 {
            return Ok(());
        }
        SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI).map_err(|e| e.message())
    }
}

/// 탐색기에서 그 파일을 고른 채로 폴더를 연다.
pub fn reveal(path: &str) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.replace('"', ""))).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_word_must_match_and_prefix_wins() {
        let words = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        assert_eq!(rank("보고서 최종.docx", &words("보고서")), Some(0));
        assert_eq!(rank("2026 Report.PDF", &words("report pdf")), Some(1));
        assert_eq!(rank("2026 Report.PDF", &words("report doc")), None);
        assert_eq!(rank("a", &[]), None);
    }
    /// 이 컴퓨터의 폴더를 훑는다. 이름은 찍지 않는다.
    #[test]
    #[ignore]
    fn reads_this_computer() {
        let t = Instant::now();
        let first = find("a", 5).len();
        let cold = t.elapsed();
        let t = Instant::now();
        find("mp4", 5);
        println!("항목 {}개, 결과 {first}개, 처음 {cold:?}, 다음 {:?}", INDEX.lock().unwrap().as_ref().unwrap().1.len(), t.elapsed());
    }
}
