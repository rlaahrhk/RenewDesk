//! 바 위젯 자료: 메모리·CPU, Claude·Codex 사용률, GitHub 기여·PR·저장소.
use crate::settings;
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, process::Command};
use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetSystemTimes, CREATE_NO_WINDOW};

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Limit {
    percent: f64,
    /// 한도의 기간(분). 5시간은 300, 주간은 10080
    minutes: u64,
    /// 다시 채워지는 때(초 단위 UNIX 시각)
    resets_at: u64,
}

#[derive(Clone, Serialize, PartialEq, Default, Debug)]
pub struct Ai {
    plan: Option<String>,
    /// 기간이 짧은 한도부터
    limits: Vec<Limit>,
}

#[derive(Clone, Serialize, PartialEq, Default)]
pub struct Widgets {
    claude: Ai,
    codex: Ai,
    github: Option<Github>,
}

static CURRENT: Mutex<Option<Widgets>> = Mutex::new(None);

pub fn current() -> Widgets {
    CURRENT.lock().unwrap().clone().unwrap_or_default()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn home(path: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(path)
}

/* ---------- 메모리·CPU ---------- */

fn times() -> (u64, u64) {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    let _ = unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) };
    let n = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    // 커널 시간에는 유휴 시간이 들어 있다.
    (n(idle), n(kernel) + n(user))
}

fn cpu_percent(before: (u64, u64), after: (u64, u64)) -> u32 {
    let (idle, total) = (after.0.saturating_sub(before.0), after.1.saturating_sub(before.1));
    if total == 0 { 0 } else { (100 * total.saturating_sub(idle) / total) as u32 }
}

fn memory() -> (u32, f64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut m) };
    (m.dwMemoryLoad, (m.ullTotalPhys - m.ullAvailPhys) as f64 / (1u64 << 30) as f64)
}

/* ---------- Claude·Codex ---------- */

/// 이미 다시 채워진 기록은 지금 값이 아니므로 버린다.
fn limit(v: &Value, percent: &str, minutes: u64, now: u64) -> Option<Limit> {
    let l = Limit { percent: v.get(percent)?.as_f64()?, minutes, resets_at: v.get("resets_at")?.as_f64()? as u64 };
    (l.resets_at > now).then_some(l)
}

fn last_rate_limits(text: &str) -> Option<Value> {
    text.lines().rev().filter(|l| l.contains("\"rate_limits\":{")).find_map(|line| {
        let v: Value = serde_json::from_str(line).ok()?;
        v.pointer("/payload/rate_limits").filter(|r| r.is_object()).cloned()
    })
}

fn read_tail(path: &Path, max: u64) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    f.seek(SeekFrom::Start(len.saturating_sub(max))).ok()?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn codex_limits(found: &Value, now: u64) -> Ai {
    let one = |name: &str, usual: u64| {
        let v = found.get(name)?;
        limit(v, "used_percent", v.get("window_minutes").and_then(Value::as_u64).unwrap_or(usual), now)
    };
    let mut limits: Vec<Limit> = [one("primary", 300), one("secondary", 10080)].into_iter().flatten().collect();
    limits.sort_by_key(|l| l.minutes);
    Ai { plan: found.get("plan_type").and_then(Value::as_str).map(str::to_string), limits }
}

/// 최근 Codex 세션 기록에서 마지막 사용률을 찾는다. 대화 내용은 쓰지 않는다.
fn codex(now: u64) -> Ai {
    let mut files = Vec::new();
    let mut folders = vec![home(r".codex\sessions")];
    while let Some(dir) = folders.pop() {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(meta) = e.metadata() else { continue };
            if meta.is_dir() {
                folders.push(e.path());
            } else if e.path().extension().is_some_and(|x| x == "jsonl") {
                files.push((meta.modified().unwrap_or(UNIX_EPOCH), e.path()));
            }
        }
    }
    files.sort();
    let found = files.iter().rev().take(5).find_map(|(_, p)| last_rate_limits(&read_tail(p, 1 << 20)?));
    found.map(|f| codex_limits(&f, now)).unwrap_or_default()
}

fn claude_file() -> PathBuf {
    settings::dir().join("claude.json")
}

/// "2026-12-24T13:30:00.000Z"를 초 단위 UNIX 시각으로 바꾼다.
fn utc_seconds(s: &str) -> Option<u64> {
    let n: Vec<i64> = s.strip_suffix('Z')?.split(['-', 'T', ':', '.']).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let &[year, month, day, h, m, sec, ..] = n.as_slice() else { return None };
    // 3월을 한 해의 시작으로 보면 윤일이 맨 끝에 온다.
    let (y, mon) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * mon + 2) / 5 + day - 1 - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + m * 60 + sec).ok()
}

/// Clau 앱이 남기는 사용률 기록에서 한도 하나를 찾는다.
fn clau_limit(saved: &Value, kind: &str, minutes: u64, now: u64) -> Option<Limit> {
    let l = saved.get("limits")?.as_array()?.iter().find(|l| l.get("kind").is_some_and(|k| k == kind))?;
    let found = Limit { percent: l.get("percentUsed")?.as_f64()?, minutes, resets_at: utc_seconds(l.get("resetsAt")?.as_str()?)? };
    (found.resets_at > now).then_some(found)
}

/// Clau 기록을 먼저 쓰고, 없으면 상태 표시줄에서 받은 값을 쓴다.
fn claude(now: u64) -> Ai {
    const KINDS: [(&str, u64); 2] = [("five_hour", 300), ("seven_day", 10080)];
    let clau = fs::read_to_string(home(r".claude\clau\usage.json")).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
    if let Some(v) = clau {
        let limits: Vec<Limit> = KINDS.iter().filter_map(|(kind, minutes)| clau_limit(&v, kind, *minutes, now)).collect();
        if !limits.is_empty() {
            return Ai { plan: None, limits };
        }
    }
    let saved = fs::read_to_string(claude_file()).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let limits = KINDS.iter().filter_map(|(kind, minutes)| limit(saved.as_ref()?.get(kind)?, "used_percentage", *minutes, now)).collect();
    Ai { plan: None, limits }
}

/// Claude Code가 상태 표시줄 명령으로 부를 때 실행된다. 사용률만 저장하고 나머지는 버린다.
pub fn receive_claude_status(pass: bool) {
    let mut bytes = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut bytes);
    if pass {
        let _ = std::io::stdout().write_all(&bytes);
    }
    let limits = serde_json::from_slice::<Value>(&bytes).ok().and_then(|v| v.get("rate_limits").cloned());
    if let Some(limits) = limits.filter(Value::is_object) {
        let _ = fs::write(claude_file(), limits.to_string());
    }
}

const STATUS_ARG: &str = "--claude-status";
/// 받은 내용을 그대로 내보내, 원래 쓰던 상태 표시줄 명령으로 이어 준다.
const PASS_ARG: &str = "--claude-status-pass";

/// Claude Code 설정에서 상태 표시줄 명령만 고친다. 이미 있던 명령은 우리 것 뒤에 이어 붙이고, 끄면 원래대로 되돌린다.
fn edit_claude_settings(config: &mut Value, on: bool, exe: &str) -> Result<(), String> {
    let map = config.as_object_mut().ok_or("Claude Code 설정 파일의 형식을 알 수 없습니다.")?;
    let exe = exe.replace('\\', "/");
    let Some(line) = map.get_mut("statusLine") else {
        if on {
            let command = format!("\"{exe}\" {STATUS_ARG}");
            map.insert("statusLine".into(), json!({ "type": "command", "command": command }));
        }
        return Ok(());
    };
    let command = line.get("command").and_then(Value::as_str).map(str::to_string);
    let joint = format!(" {PASS_ARG} | ");
    match command {
        Some(c) if c.contains(&joint) => {
            if !on {
                line["command"] = c.split_once(&joint).map(|(_, original)| original).unwrap_or_default().into();
            }
        }
        Some(c) if c.contains(STATUS_ARG) => {
            if !on {
                map.shift_remove("statusLine");
            }
        }
        Some(c) if on => line["command"] = format!("\"{exe}\"{joint}{c}").into(),
        None if on => return Err("지금 쓰는 상태 표시줄의 형식을 알 수 없어 바꾸지 않았습니다.".into()),
        _ => {}
    }
    Ok(())
}

fn read_claude_settings() -> Result<Value, String> {
    match fs::read_to_string(home(r".claude\settings.json")) {
        Ok(text) => serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("Claude Code 설정 파일을 읽지 못해 바꾸지 않았습니다: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.to_string()),
    }
}

pub fn claude_linked() -> bool {
    read_claude_settings().is_ok_and(|c| c.pointer("/statusLine/command").and_then(Value::as_str).is_some_and(|s| s.contains(STATUS_ARG)))
}

pub fn link_claude(on: bool) -> Result<(), String> {
    let path = home(r".claude\settings.json");
    let mut config = read_claude_settings()?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    edit_claude_settings(&mut config, on, &exe.to_string_lossy())?;
    if path.exists() {
        fs::copy(&path, settings::dir().join("claude-settings.backup.json")).map_err(|e| e.to_string())?;
    } else if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let text = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
    fs::write(&path, text + "\n").map_err(|e| e.to_string())?;
    if !on {
        let _ = fs::remove_file(claude_file());
    }
    Ok(())
}

/// 프로그램을 지울 때 부른다. 다른 폴더의 RenewDesk가 연결한 것은 건드리지 않는다.
pub fn forget_claude() {
    let Ok(exe) = std::env::current_exe() else { return };
    let exe = exe.to_string_lossy().replace('\\', "/");
    let ours = read_claude_settings().is_ok_and(|c| c.pointer("/statusLine/command").and_then(Value::as_str).is_some_and(|s| s.contains(&exe)));
    if ours {
        let _ = link_claude(false);
    }
}

/* ---------- GitHub ---------- */

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Github {
    login: String,
    url: String,
    total: u32,
    /// 첫 날짜(YYYY-MM-DD). 뒤로 하루씩 오늘까지 이어진다.
    first: String,
    days: Vec<u32>,
    /// 날마다의 색 진하기 0~4
    levels: Vec<u8>,
    stars: u64,
    repos: Vec<Repo>,
    review: Pulls,
    mine: Pulls,
    /// 받은 때(초 단위 UNIX 시각)
    at: u64,
}

#[derive(Clone, Serialize, PartialEq, Debug)]
struct Repo {
    name: String,
    url: String,
    stars: u64,
    pulls: u64,
    pushed: Option<u64>,
    /// "pass", "run", "fail" 또는 검사가 없으면 "none"
    state: &'static str,
    /// 실패했거나 진행 중인 검사 이름
    check: Option<String>,
}

#[derive(Clone, Serialize, PartialEq, Debug)]
struct Pulls {
    count: u64,
    items: Vec<Pull>,
}

#[derive(Clone, Serialize, PartialEq, Debug)]
struct Pull {
    title: String,
    repo: String,
    number: u64,
    url: String,
    draft: bool,
    updated: Option<u64>,
}

const GITHUB_QUERY: &str = r#"query={
  viewer{login url
    contributionsCollection{contributionCalendar{totalContributions weeks{contributionDays{date contributionCount contributionLevel}}}}
    recent:repositories(first:3,ownerAffiliations:OWNER,orderBy:{field:PUSHED_AT,direction:DESC}){nodes{nameWithOwner url stargazerCount pushedAt pullRequests(states:OPEN){totalCount}
      defaultBranchRef{target{...on Commit{statusCheckRollup{state contexts(first:50){nodes{...on CheckRun{name status conclusion}...on StatusContext{context state}}}}}}}}}
    top:repositories(first:100,ownerAffiliations:OWNER,orderBy:{field:STARGAZERS,direction:DESC}){nodes{stargazerCount}}}
  review:search(type:ISSUE,first:3,query:"is:open is:pr review-requested:@me archived:false sort:updated-desc"){...found}
  mine:search(type:ISSUE,first:3,query:"is:open is:pr author:@me archived:false sort:updated-desc"){...found}
}
fragment found on SearchResultItemConnection{issueCount nodes{...on PullRequest{title number url isDraft updatedAt repository{nameWithOwner}}}}"#;

fn text(v: &Value, path: &str) -> String {
    v.pointer(path).and_then(Value::as_str).unwrap_or_default().to_owned()
}
fn number(v: &Value, path: &str) -> u64 {
    v.pointer(path).and_then(Value::as_u64).unwrap_or(0)
}
fn nodes<'a>(v: &'a Value, path: &str) -> impl Iterator<Item = &'a Value> {
    v.pointer(path).and_then(Value::as_array).into_iter().flatten().filter(|n| !n.is_null())
}

fn read_repo(v: &Value) -> Repo {
    const ROLLUP: &str = "/defaultBranchRef/target/statusCheckRollup";
    let state = match text(v, &format!("{ROLLUP}/state")).as_str() {
        "SUCCESS" => "pass",
        "PENDING" | "EXPECTED" => "run",
        "FAILURE" | "ERROR" => "fail",
        _ => "none",
    };
    let checks = format!("{ROLLUP}/contexts/nodes");
    let check = nodes(v, &checks)
        .find(|c| {
            let (status, result) = (text(c, "/status"), text(c, "/conclusion") + &text(c, "/state"));
            match state {
                "fail" => ["FAILURE", "ERROR", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE"].contains(&result.as_str()),
                "run" => (!status.is_empty() && status != "COMPLETED") || ["PENDING", "EXPECTED"].contains(&result.as_str()),
                _ => false,
            }
        })
        .map(|c| text(c, "/name") + &text(c, "/context"));
    Repo {
        name: text(v, "/nameWithOwner"),
        url: text(v, "/url"),
        stars: number(v, "/stargazerCount"),
        pulls: number(v, "/pullRequests/totalCount"),
        pushed: utc_seconds(&text(v, "/pushedAt")),
        state,
        check,
    }
}

fn read_pulls(reply: &Value, name: &str) -> Pulls {
    let items = nodes(reply, &format!("/data/{name}/nodes")).map(|p| Pull {
        title: text(p, "/title"),
        repo: text(p, "/repository/nameWithOwner"),
        number: number(p, "/number"),
        url: text(p, "/url"),
        draft: p.get("isDraft").and_then(Value::as_bool).unwrap_or(false),
        updated: utc_seconds(&text(p, "/updatedAt")),
    });
    Pulls { items: items.collect(), count: number(reply, &format!("/data/{name}/issueCount")) }
}

fn read_github(reply: &Value, at: u64) -> Option<Github> {
    let viewer = reply.pointer("/data/viewer")?;
    let calendar = viewer.pointer("/contributionsCollection/contributionCalendar")?;
    let days: Vec<&Value> = nodes(calendar, "/weeks").flat_map(|w| nodes(w, "/contributionDays")).collect();
    let level = |d: &&Value| match text(d, "/contributionLevel").as_str() {
        "FIRST_QUARTILE" => 1,
        "SECOND_QUARTILE" => 2,
        "THIRD_QUARTILE" => 3,
        "FOURTH_QUARTILE" => 4,
        _ => 0,
    };
    Some(Github {
        login: text(viewer, "/login"),
        url: text(viewer, "/url"),
        total: number(calendar, "/totalContributions") as u32,
        first: text(days.first()?, "/date"),
        levels: days.iter().map(level).collect(),
        days: days.iter().map(|d| number(d, "/contributionCount") as u32).collect(),
        stars: nodes(viewer, "/top/nodes").map(|r| number(r, "/stargazerCount")).sum(),
        repos: nodes(viewer, "/recent/nodes").map(read_repo).collect(),
        review: read_pulls(reply, "review"),
        mine: read_pulls(reply, "mine"),
        at,
    })
}

/// GitHub CLI의 로그인을 빌려 묻는다. CLI가 없거나 로그인하지 않았으면 None.
fn github() -> Option<Github> {
    let out = Command::new("gh").args(["api", "graphql", "-f", GITHUB_QUERY]).creation_flags(CREATE_NO_WINDOW.0).output().ok()?;
    read_github(&serde_json::from_slice(&out.stdout).ok()?, now())
}

/// 마지막으로 물은 지 `after`초가 지났을 때만 다시 묻는다.
pub fn refresh_github(app: &AppHandle, after: u64) {
    static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut asked = ASKED.lock().unwrap();
        if asked.is_some_and(|t| t.elapsed() < Duration::from_secs(after)) {
            return;
        }
        *asked = Some(Instant::now());
    }
    // 잠깐 끊긴 경우에는 마지막 값을 유지한다.
    if let Some(found) = github() {
        update(app, |w| w.github = Some(found));
    }
}

/* ---------- 감시 ---------- */

fn update(app: &AppHandle, change: impl FnOnce(&mut Widgets)) {
    let mut slot = CURRENT.lock().unwrap();
    let mut next = slot.clone().unwrap_or_default();
    change(&mut next);
    if slot.as_ref() != Some(&next) {
        let _ = app.emit("widgets", &next);
        *slot = Some(next);
    }
}

pub fn watch(app: AppHandle) {
    let fast = app.clone();
    std::thread::spawn(move || {
        let mut before = times();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let after = times();
            let (percent, gb) = memory();
            let _ = fast.emit("usage", json!({ "memory": percent, "gb": gb, "cpu": cpu_percent(before, after) }));
            before = after;
        }
    });
    std::thread::spawn(move || {
        loop {
            let (claude, codex) = (claude(now()), codex(now()));
            update(&app, |w| (w.claude, w.codex) = (claude, codex));
            refresh_github(&app, 300);
            std::thread::sleep(Duration::from_secs(20));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_uses_difference_only() {
        assert_eq!(cpu_percent((100, 200), (150, 300)), 50);
        assert_eq!(cpu_percent((1, 1), (1, 1)), 0);
    }
    #[test]
    fn codex_takes_last_record_and_drops_expired() {
        let line = |p: u32| format!(r#"{{"payload":{{"rate_limits":{{"primary":{{"used_percent":{p}.0,"resets_at":500}}}}}}}}"#);
        let text = format!("잘린 앞부분\n{}\n{}\n{{\"payload\":{{}}}}", line(3), line(7));
        let found = last_rate_limits(&text).unwrap();
        assert_eq!(limit(&found["primary"], "used_percent", 300, 499), Some(Limit { percent: 7.0, minutes: 300, resets_at: 500 }));
        assert_eq!(limit(&found["primary"], "used_percent", 300, 500), None);
    }
    #[test]
    fn codex_limits_follow_the_plan() {
        let free = json!({ "primary": { "used_percent": 3.0, "window_minutes": 43200, "resets_at": 500 }, "secondary": null, "plan_type": "free" });
        let found = codex_limits(&free, 0);
        assert_eq!((found.plan.as_deref(), found.limits.len(), found.limits[0].minutes), (Some("free"), 1, 43200));
        let plus = json!({ "primary": { "used_percent": 1, "window_minutes": 10080, "resets_at": 500 }, "secondary": { "used_percent": 2, "window_minutes": 300, "resets_at": 500 } });
        assert_eq!(codex_limits(&plus, 0).limits.iter().map(|l| l.minutes).collect::<Vec<_>>(), [300, 10080]);
    }
    #[test]
    fn clau_record_is_read_until_reset() {
        assert_eq!(utc_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(utc_seconds("2024-02-29T12:00:00.000Z"), Some(1_709_208_000));
        assert_eq!(utc_seconds("내일"), None);
        let v = json!({ "at": 1, "limits": [{ "kind": "five_hour", "percentUsed": 44, "resetsAt": "2026-12-24T13:30:00.000Z" }] });
        let reset = 1_798_119_000;
        assert_eq!(clau_limit(&v, "five_hour", 300, reset - 1), Some(Limit { percent: 44.0, minutes: 300, resets_at: reset }));
        assert_eq!(clau_limit(&v, "five_hour", 300, reset), None);
        assert_eq!(clau_limit(&v, "seven_day", 10080, 0), None);
    }
    #[test]
    #[ignore = "이 컴퓨터의 실제 기록을 읽는다"]
    fn real_claude_usage() {
        println!("{:?} {:?}", claude(now()), codex(now()));
    }
    #[test]
    fn claude_settings_keep_everything_else() {
        let original = json!({ "zeta": 1, "hooks": { "a": [] }, "alpha": 2 });
        let mut c = original.clone();
        edit_claude_settings(&mut c, true, r"C:\a b\r.exe").unwrap();
        assert_eq!(c["statusLine"]["command"], "\"C:/a b/r.exe\" --claude-status");
        assert_eq!(c.as_object().unwrap().keys().take(3).collect::<Vec<_>>(), ["zeta", "hooks", "alpha"]);
        edit_claude_settings(&mut c, false, "").unwrap();
        assert_eq!(c, original);
    }
    #[test]
    fn existing_status_line_is_chained_and_restored() {
        let original = json!({ "statusLine": { "type": "command", "command": "C:/orca/line.cmd | cat", "padding": 1 } });
        let mut c = original.clone();
        edit_claude_settings(&mut c, false, "x").unwrap();
        assert_eq!(c, original);
        for _ in 0..2 {
            edit_claude_settings(&mut c, true, r"C:\r.exe").unwrap();
            assert_eq!(c["statusLine"]["command"], "\"C:/r.exe\" --claude-status-pass | C:/orca/line.cmd | cat");
        }
        edit_claude_settings(&mut c, false, "").unwrap();
        assert_eq!(c, original);
        assert!(edit_claude_settings(&mut json!({ "statusLine": { "type": "new" } }), true, "x").is_err());
    }
    #[test]
    fn github_reply_becomes_cards() {
        let day = |n: u32| json!({ "date": format!("2026-12-{:02}", n + 20), "contributionCount": n, "contributionLevel": if n > 0 { "SECOND_QUARTILE" } else { "NONE" } });
        let repo = |state: &str, checks: Value| json!({ "nameWithOwner": "a/b", "url": "u", "stargazerCount": 5, "pushedAt": "1970-01-01T00:01:00Z", "pullRequests": { "totalCount": 2 },
            "defaultBranchRef": { "target": { "statusCheckRollup": { "state": state, "contexts": { "nodes": checks } } } } });
        let reply = json!({ "data": {
            "viewer": { "login": "me", "url": "https://github.com/me",
                "contributionsCollection": { "contributionCalendar": { "totalContributions": 3, "weeks": [{ "contributionDays": [day(0), day(1)] }, { "contributionDays": [day(2)] }] } },
                "recent": { "nodes": [
                    repo("FAILURE", json!([{ "name": "빌드", "status": "COMPLETED", "conclusion": "SUCCESS" }, { "name": "테스트", "status": "COMPLETED", "conclusion": "FAILURE" }])),
                    repo("PENDING", json!([{ "name": "빌드", "status": "IN_PROGRESS", "conclusion": null }])),
                    repo("ERROR", json!([{ "context": "ci/x", "state": "ERROR" }])),
                    { "nameWithOwner": "a/empty", "defaultBranchRef": null }] },
                "top": { "nodes": [{ "stargazerCount": 5 }, { "stargazerCount": 7 }] } },
            "review": { "issueCount": 9, "nodes": [{ "title": "t", "number": 4, "url": "u", "isDraft": true, "updatedAt": "1970-01-01T00:00:05Z", "repository": { "nameWithOwner": "a/b" } }] },
            "mine": { "issueCount": 0, "nodes": [] } } });
        let g = read_github(&reply, 7).unwrap();
        assert_eq!((g.first.as_str(), g.days, g.levels, g.stars, g.total), ("2026-12-20", vec![0, 1, 2], vec![0, 2, 2], 12, 3));
        assert_eq!(g.repos.iter().map(|r| (r.state, r.check.as_deref())).collect::<Vec<_>>(), [("fail", Some("테스트")), ("run", Some("빌드")), ("fail", Some("ci/x")), ("none", None)]);
        assert_eq!((g.repos[0].pushed, g.repos[0].pulls, g.repos[3].pushed), (Some(60), 2, None));
        assert_eq!((g.review.count, g.review.items[0].draft, g.review.items[0].updated, g.mine.items.len()), (9, true, Some(5), 0));
        assert_eq!(read_github(&json!({ "message": "Bad credentials" }), 0), None);
    }
    #[test]
    #[ignore = "GitHub CLI 로그인을 쓴다"]
    fn real_github() {
        let g = github().expect("GitHub 응답 없음");
        println!("날 {} 첫날 {} 합계 {} 저장소 {} 리뷰 {} 내 PR {}", g.days.len(), g.first, g.total, g.repos.len(), g.review.count, g.mine.count);
    }
}
