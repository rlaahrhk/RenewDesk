//! 치지직에서 팔로우한 스트리머의 방송 상태. 팔로우 목록은 이용자가 이미 로그인한 브라우저에 치지직의 채널별 알림 설정 화면을 열고, 거기 나온 채널 번호를 읽는다.
//! 비밀번호와 쿠키는 읽지 않는다. 이름과 방송 상태는 로그인 없이 볼 수 있는 주소로 따로 묻는다.
use crate::{apps, browser, settings, system};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use windows::core::{h, HSTRING};
use windows::Foundation::Uri;
use windows::Web::Http::Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior};
use windows::Web::Http::HttpClient;

/// 브라우저에서 열 화면. 팔로우한 채널이 프로필 사진과 함께 500명까지 한 번에 나온다.
const LIST: &str = "https://chzzk.naver.com/settings/channel-notice";
const LOGIN: &str = "https://nid.naver.com/nidlogin.login?url=https%3A%2F%2Fchzzk.naver.com%2Fsettings%2Fchannel-notice";
const TITLE: &str = "CHZZK";
/// 채널마다 있는 알림 확인란의 번호는 이 뒤에 채널 번호가 붙는다.
const MARK: &str = "channel-notice-";
/// 로그인하지 않았으면 이 제목만 나오고 목록이 비어 있다.
const HEADING: &str = "채널별 알림 설정";
const EVERY: Duration = Duration::from_secs(60);
/// 로그인할 시간까지 넉넉히 기다린다.
const LINKING: Duration = Duration::from_secs(5 * 60);
const WORKERS: usize = 6;
/// 이보다 먼저 켜진 방송은 "방금 켰다"고 알리지 않는다(절전에서 깨어났을 때 등).
const RECENT_MS: i64 = 10 * 60 * 1000;
/// 방송이 끊겼다 다시 켜져도 이 동안에는 또 알리지 않는다.
const AGAIN_MS: i64 = 30 * 60 * 1000;

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Channel {
    id: String,
    name: String,
    image: Option<String>,
}

#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Live {
    #[serde(flatten)]
    channel: Channel,
    title: String,
    /// "저스트 채팅"이나 게임 이름
    category: String,
    /// 방송을 켠 때(유닉스 밀리초). 모르면 0
    since: i64,
    /// 지금 보고 있는 사람 수
    viewers: u64,
}

/// step: off · wait · ok · failed(응답 없음)
/// link: 브라우저에서 목록을 가져오는 중이면 open · login(로그인을 기다림), 끝내 못 가져왔으면 late, 아니면 빈칸
#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct State {
    step: &'static str,
    link: &'static str,
    live: Vec<Live>,
    all: Vec<Channel>,
}

enum Ask {
    Linked(Vec<Channel>),
    Disconnect,
    Refresh,
}

static STATE: Mutex<State> = Mutex::new(State { step: "off", link: "", live: Vec::new(), all: Vec::new() });
static ASK: Mutex<Option<Sender<Ask>>> = Mutex::new(None);
/// 마지막으로 누른 연결의 번호. 다시 누르거나 연결을 해제하면 앞의 것은 그만둔다.
static LINK: AtomicU32 = AtomicU32::new(0);

pub fn current() -> State {
    STATE.lock().unwrap().clone()
}

fn send(ask: Ask) {
    if let Some(tx) = ASK.lock().unwrap().as_ref() {
        let _ = tx.send(ask);
    }
}
pub fn disconnect() {
    LINK.fetch_add(1, Ordering::SeqCst);
    send(Ask::Disconnect);
}
pub fn refresh() {
    send(Ask::Refresh);
}

/// fresh는 방금 방송을 켠 채널의 번호
fn put(app: &AppHandle, fresh: Vec<String>, change: impl FnOnce(&mut State)) {
    let mut now = STATE.lock().unwrap();
    let mut next = now.clone();
    change(&mut next);
    if *now != next || !fresh.is_empty() {
        *now = next.clone();
        let _ = app.emit("chzzk", serde_json::json!({ "state": next, "fresh": fresh }));
    }
}

/// 브라우저에서 팔로우 목록을 열고, 화면에 나온 목록을 읽는다.
pub fn connect(app: AppHandle) {
    let turn = LINK.fetch_add(1, Ordering::SeqCst) + 1;
    let mine = move || LINK.load(Ordering::SeqCst) == turn;
    put(&app, Vec::new(), |s| s.link = "open");
    apps::open_url(LIST);
    std::thread::spawn(move || {
        system::com();
        let until = Instant::now() + LINKING;
        let (mut before, mut bare, mut asked) = (Vec::new(), 0, false);
        while mine() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(700));
            let pages = browser::marks(TITLE, MARK);
            let ids = channel_ids(pages.iter().flat_map(|(_, ids)| ids));
            // 목록을 그리는 중일 수 있으므로 두 번 이어서 같을 때 받아들인다.
            if !ids.is_empty() && ids == before {
                let all = named(&ids);
                if !all.is_empty() {
                    if mine() {
                        send(Ask::Linked(all));
                    }
                    return;
                }
            }
            before = ids;
            // 불러오는 동안에도 비어 있으므로 한동안 그대로일 때만 로그인하지 않은 것으로 본다.
            bare = if before.is_empty() && pages.iter().any(|(text, _)| signed_out(text)) { bare + 1 } else { 0 };
            if bare >= 7 && !asked && mine() {
                asked = true;
                put(&app, Vec::new(), |s| s.link = "login");
                apps::open_url(LOGIN);
            }
        }
        if mine() {
            put(&app, Vec::new(), |s| s.link = "late");
        }
    });
}

fn signed_out(text: &str) -> bool {
    // 그림이 있던 자리는 U+FFFC로 나온다.
    text.trim_end_matches(['\u{fffc}', '\n', '\r', ' ']).ends_with(HEADING)
}
fn channel_ids<'a>(ids: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut seen = HashSet::new();
    ids.filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) && seen.insert(*id)).cloned().collect()
}
/// 채널 번호로 이름과 프로필 사진을 묻는다. 답이 없으면 한 번 더 묻고, 그래도 없는 채널은 뺀다.
fn named(ids: &[String]) -> Vec<Channel> {
    let one = |client: &HttpClient, id: &String| {
        let answer = get(client, &format!("service/v1/channels/{id}"))?;
        let c = &answer["content"];
        let name = c["channelName"].as_str().filter(|n| !n.is_empty())?.to_owned();
        Some(Channel { id: id.clone(), name, image: c["channelImageUrl"].as_str().filter(|u| u.starts_with("https://")).map(str::to_owned) })
    };
    let first = each(ids, one);
    let missed: Vec<String> = first.iter().filter(|(_, c)| c.is_none()).map(|(id, _)| (*id).clone()).collect();
    let again: Vec<Channel> = each(&missed, one).into_iter().filter_map(|(_, c)| c).collect();
    first.into_iter().filter_map(|(id, c)| c.or_else(|| again.iter().find(|a| a.id == *id).cloned())).collect()
}

/// 연결한 팔로우 목록. 로그인 정보는 받지도 적지도 않는다.
fn file() -> PathBuf {
    settings::dir().join("chzzk.json")
}

/// 로그인 없이 볼 수 있는 것만 물으므로 쿠키도 쓰지 않는다.
fn client() -> windows::core::Result<HttpClient> {
    let filter = HttpBaseProtocolFilter::new()?;
    filter.SetAllowUI(false)?;
    filter.CacheControl()?.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
    filter.CacheControl()?.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
    filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
    let client = HttpClient::Create(&filter)?;
    client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(h!("Mozilla/5.0"))?;
    Ok(client)
}

fn get(client: &HttpClient, path: &str) -> Option<Value> {
    let url = Uri::CreateUri(&HSTRING::from(format!("https://api.chzzk.naver.com/{path}"))).ok()?;
    let ask = client.GetStringAsync(&url).ok()?;
    let until = Instant::now() + Duration::from_secs(10);
    // 0은 아직 받는 중
    while ask.Status().ok()?.0 == 0 {
        if Instant::now() > until {
            let _ = ask.Cancel();
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    serde_json::from_str(&ask.GetResults().ok()?.to_string()).ok()
}
/// 여럿을 나누어 한꺼번에 묻는다. 순서는 그대로다.
fn each<T: Sync, R: Send>(items: &[T], ask: impl Fn(&HttpClient, &T) -> Option<R> + Sync) -> Vec<(&T, Option<R>)> {
    let ask = &ask;
    std::thread::scope(|s| {
        let jobs: Vec<_> = items
            .chunks(items.len().div_ceil(WORKERS).max(1))
            .map(|part| {
                s.spawn(move || {
                    system::com();
                    let client = client().ok();
                    let mut missed = 0;
                    part.iter()
                        .map(|item| {
                            // 인터넷이 끊겼으면 남은 것까지 하나씩 기다리지 않는다.
                            let answer = client.as_ref().filter(|_| missed < 3).and_then(|client| ask(client, item));
                            missed = if answer.is_none() { missed + 1 } else { 0 };
                            (item, answer)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    })
}

/// 바깥 None은 답을 받지 못한 것, 안쪽 None은 방송 중이 아닌 것
fn live_of(channel: &Channel, answer: &Value) -> Option<Option<Live>> {
    if answer["code"] != 200 {
        return None;
    }
    let c = &answer["content"];
    let text = |key: &str| c[key].as_str().unwrap_or_default().to_owned();
    Some((c["status"] == "OPEN").then(|| Live {
        channel: channel.clone(),
        title: text("liveTitle"),
        category: text("liveCategoryValue"),
        since: korean_ms(&text("openDate")).unwrap_or(0),
        viewers: c["concurrentUserCount"].as_u64().unwrap_or(0),
    }))
}

/// "2026-12-28 19:03:42"(한국 시각)를 유닉스 밀리초로 바꾼다.
fn korean_ms(text: &str) -> Option<i64> {
    let n: Vec<i64> = text.split(['-', ' ', ':']).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d, hour, minute, second] = n[..] else { return None };
    // 3월을 첫 달로 세면 윤일이 해의 끝에 온다.
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d - 1 - 719_468;
    Some((((days * 24 + hour - 9) * 60 + minute) * 60 + second) * 1000)
}

/// 답이 없는 채널은 앞서 본 상태를 그대로 둔다. 하나도 답이 없으면 None
fn lives(all: &[Channel], before: &[Live]) -> Option<Vec<Live>> {
    let answers = each(all, |client, c| live_of(c, &get(client, &format!("polling/v2/channels/{}/live-status", c.id))?));
    if !all.is_empty() && answers.iter().all(|(_, a)| a.is_none()) {
        return None;
    }
    Some(answers.into_iter().filter_map(|(c, a)| a.unwrap_or_else(|| before.iter().find(|l| l.channel.id == c.id).cloned())).collect())
}

/// 채널마다 마지막으로 본 방송을 켠 때와 알린 때
#[derive(Default)]
struct Seen {
    started: bool,
    since: HashMap<String, i64>,
    told: HashMap<String, i64>,
}
impl Seen {
    /// 새로 켜진 방송만 고른다. 앱을 켜고 처음 볼 때 이미 하고 있던 방송은 알리지 않는다.
    fn fresh(&mut self, live: &[Live], now: i64) -> Vec<String> {
        let mut fresh = Vec::new();
        for l in live {
            let id = &l.channel.id;
            let new = self.since.get(id) != Some(&l.since);
            let recent = l.since == 0 || now - l.since < RECENT_MS;
            let told = self.told.get(id).is_some_and(|t| now - t < AGAIN_MS);
            if self.started && new && recent && !told {
                self.told.insert(id.clone(), now);
                fresh.push(id.clone());
            }
        }
        self.since.retain(|id, _| live.iter().any(|l| l.channel.id == *id));
        self.since.extend(live.iter().map(|l| (l.channel.id.clone(), l.since)));
        self.started = true;
        fresh
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

pub fn watch(app: AppHandle) {
    let (tx, rx) = channel();
    *ASK.lock().unwrap() = Some(tx);
    std::thread::spawn(move || {
        let saved: Option<Vec<Channel>> = std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok());
        let mut linked = saved.is_some();
        if let Some(all) = saved {
            put(&app, Vec::new(), |s| (s.step, s.all) = ("wait", all));
        }
        let mut seen = Seen::default();
        let mut wait = Duration::from_secs(5);
        loop {
            let ask = rx.recv_timeout(wait).ok();
            match ask {
                Some(Ask::Linked(all)) => {
                    let _ = serde_json::to_string(&all).map(|t| settings::write(&file(), &t));
                    (linked, seen) = (true, Seen::default());
                    put(&app, Vec::new(), |s| {
                        s.live.retain(|l| all.contains(&l.channel));
                        (s.step, s.link, s.all) = (if s.step == "ok" { "ok" } else { "wait" }, "", all);
                    });
                }
                Some(Ask::Disconnect) => {
                    let _ = std::fs::remove_file(file());
                    (linked, seen) = (false, Seen::default());
                    put(&app, Vec::new(), |s| *s = State { step: "off", link: "", live: Vec::new(), all: Vec::new() });
                }
                Some(Ask::Refresh) | None => {}
            }
            let State { live: before, all, .. } = current();
            // 팔로우가 아주 많으면 덜 자주 묻는다.
            wait = EVERY.max(Duration::from_millis(600) * all.len() as u32);
            if !linked || !settings::uses_widget("chzzk") {
                continue;
            }
            match lives(&all, &before) {
                Some(live) => {
                    let fresh = seen.fresh(&live, now());
                    put(&app, fresh, |s| (s.step, s.live) = ("ok", live));
                }
                // 한 번쯤 답하지 않아도 보던 목록은 그대로 둔다.
                None => put(&app, Vec::new(), |s| {
                    if s.step != "ok" {
                        s.step = "failed";
                    }
                }),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn live(id: &str, since: i64) -> Live {
        Live { channel: Channel { id: id.into(), name: id.into(), image: None }, title: String::new(), category: String::new(), since, viewers: 0 }
    }

    #[test]
    fn only_newly_started_streams_are_told() {
        let (mut seen, minute) = (Seen::default(), 60_000);
        let now = 1_000 * minute;
        assert!(seen.fresh(&[live("a", now - minute)], now).is_empty(), "앱을 켜기 전부터 하던 방송");
        assert_eq!(seen.fresh(&[live("a", now - minute), live("b", now)], now), ["b"]);
        assert!(seen.fresh(&[live("a", now - minute), live("b", now)], now + minute).is_empty());
        assert!(seen.fresh(&[], now + 2 * minute).is_empty());
        assert!(seen.fresh(&[live("b", now + 3 * minute)], now + 3 * minute).is_empty(), "끊겼다 다시 켠 방송");
        assert_eq!(seen.fresh(&[live("b", now + 60 * minute)], now + 60 * minute), ["b"]);
        assert!(seen.fresh(&[live("c", now)], now + 90 * minute).is_empty(), "한참 전에 켠 방송");
    }

    #[test]
    fn only_channel_numbers_are_taken() {
        let ids = ["a".repeat(32), "../x".into(), "b".repeat(32), "a".repeat(32), "g".repeat(32)];
        assert_eq!(channel_ids(ids.iter()), ["a".repeat(32), "b".repeat(32)]);
        assert!(signed_out("\u{fffc}\n이전 페이지로 이동\n채널별 알림 설정\n\u{fffc}\n\u{fffc}"));
        assert!(!signed_out("채널별 알림 설정\n알림을 끄면 치지직 앱에서도 해당 채널의 알림을 받지 않습니다."));
        assert!(!signed_out(""));
    }

    #[test]
    fn status_is_read() {
        let ch = Channel { id: "a".into(), name: "가".into(), image: None };
        let on = serde_json::json!({ "code": 200, "content": { "status": "OPEN", "liveTitle": "t", "liveCategoryValue": "저스트 채팅", "openDate": "2024-02-29 09:00:00", "concurrentUserCount": 12 } });
        let l = live_of(&ch, &on).unwrap().unwrap();
        assert_eq!((l.category.as_str(), l.since, l.viewers), ("저스트 채팅", 1_709_164_800_000, 12));
        assert_eq!(live_of(&ch, &serde_json::json!({ "code": 200, "content": { "status": "CLOSE" } })), Some(None));
        assert_eq!(live_of(&ch, &serde_json::json!({ "code": 500 })), None);
        assert_eq!((korean_ms("1970-01-01 09:00:00"), korean_ms("")), (Some(0), None));
    }

    #[test]
    #[ignore = "브라우저에 열린 채널별 알림 설정 화면에서 채널을 읽고, 이름과 방송 상태를 실제로 묻는다"]
    fn real_page() {
        system::com();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            let pages = browser::marks(TITLE, MARK);
            let ids = channel_ids(pages.iter().flat_map(|(_, ids)| ids));
            println!("창 {} 채널 {} 로그아웃 {} {:?}", pages.len(), ids.len(), pages.iter().any(|(t, _)| signed_out(t)), start.elapsed());
            if ids.is_empty() {
                println!("글자 {:?}", pages.iter().map(|(t, _)| t.chars().take(120).collect::<String>()).collect::<Vec<_>>());
            }
            if !ids.is_empty() {
                let asked = Instant::now();
                let all = named(&ids);
                println!("이름 {} 그림 {} {:?}", all.len(), all.iter().filter(|c| c.image.is_some()).count(), asked.elapsed());
                println!("방송 중 {} {:?}", lives(&all, &[]).unwrap().len(), asked.elapsed());
                return;
            }
            std::thread::sleep(Duration::from_millis(700));
        }
    }
}
