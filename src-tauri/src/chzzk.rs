//! 치지직에서 팔로우한 스트리머의 방송 상태. 팔로우 목록은 이용자가 이미 로그인한 브라우저에서 열고, 화면에 나온 글자를 읽는다.
//! 비밀번호와 쿠키는 읽지 않는다. 방송 상태는 로그인 없이 볼 수 있는 주소로 따로 묻는다.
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

/// 브라우저에서 열 팔로우 목록. 이미 로그인한 브라우저라면 목록이 글자로 나온다.
const LIST: &str = "https://api.chzzk.naver.com/service/v1/channels/followings?page=0&size=505&sortType=FOLLOW";
const LOGIN: &str = "https://nid.naver.com/nidlogin.login?url=https%3A%2F%2Fapi.chzzk.naver.com%2Fservice%2Fv1%2Fchannels%2Ffollowings%3Fpage%3D0%26size%3D505%26sortType%3DFOLLOW";
/// 목록이 열린 창은 제목에 주소가 나온다.
const HOST: &str = "api.chzzk.naver.com";
const LIST_TITLE: &str = "api.chzzk.naver.com/service/v1/channels/followings";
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
        let (until, mut asked) = (Instant::now() + LINKING, false);
        while mine() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(700));
            match browser::page(HOST, look) {
                Some(Page::List(all)) => {
                    if mine() {
                        send(Ask::Linked(all));
                    }
                    return;
                }
                Some(Page::SignedOut) if !asked && mine() => {
                    asked = true;
                    put(&app, Vec::new(), |s| s.link = "login");
                    apps::open_url(LOGIN);
                }
                _ => {}
            }
        }
        if mine() {
            put(&app, Vec::new(), |s| s.link = "late");
        }
    });
}

#[derive(PartialEq, Debug)]
enum Page {
    List(Vec<Channel>),
    SignedOut,
}
fn look(title: &str, text: &str) -> Option<Page> {
    if title.contains(LIST_TITLE) && text.contains("followingList") {
        return Some(Page::List(channels(text)));
    }
    // 치지직의 답이 글자로 나오거나, 브라우저의 오류 화면이 나온다.
    (text.contains("HTTP ERROR 401") || text.trim_start().starts_with(r#"{"code":401"#)).then_some(Page::SignedOut)
}

/// 화면 글자에서 채널만 골라낸다. 브라우저가 줄 번호나 여백을 넣어 보여도 읽을 수 있게 항목 이름으로 찾는다.
fn channels(text: &str) -> Vec<Channel> {
    let mut all: Vec<Channel> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("channel") {
        rest = &rest[at + "channel".len()..];
        let Some((key, value)) = ["Id", "Name", "ImageUrl"].into_iter().find_map(|k| Some((k, text_value(rest.strip_prefix(k)?)?))) else { continue };
        match (key, all.last_mut()) {
            ("Id", last) => {
                if last.is_none_or(|c| c.id != value) && value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit()) {
                    all.push(Channel { id: value, name: String::new(), image: None });
                }
            }
            ("Name", Some(c)) if c.name.is_empty() => c.name = value,
            ("ImageUrl", Some(c)) if c.image.is_none() && value.starts_with("https://") => c.image = Some(value),
            _ => {}
        }
    }
    let mut seen = HashSet::new();
    all.retain(|c| !c.name.is_empty() && seen.insert(c.id.clone()));
    all
}
/// 항목 이름 뒤의 `": "값"`에서 값을 꺼낸다. 글자가 아니면(null 등) None
fn text_value(rest: &str) -> Option<String> {
    let rest = rest.trim_start_matches('"').trim_start().strip_prefix(':')?;
    serde_json::Deserializer::from_str(rest).into_iter::<String>().next()?.ok()
}

/// 연결한 팔로우 목록. 로그인 정보는 받지도 적지도 않는다.
fn file() -> PathBuf {
    settings::dir().join("chzzk.json")
}

/// 로그인 없이 볼 수 있는 방송 상태만 물으므로 쿠키도 쓰지 않는다.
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

/// 바깥 None은 답을 받지 못한 것, 안쪽 None은 방송 중이 아닌 것
fn status(client: &HttpClient, channel: &Channel) -> Option<Option<Live>> {
    let url = Uri::CreateUri(&HSTRING::from(format!("https://api.chzzk.naver.com/polling/v2/channels/{}/live-status", channel.id))).ok()?;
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
    live_of(channel, &serde_json::from_str(&ask.GetResults().ok()?.to_string()).ok()?)
}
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

/// 여러 채널을 나누어 묻는다. 답이 없는 채널은 앞서 본 상태를 그대로 둔다. 하나도 답이 없으면 None
fn lives(all: &[Channel], before: &[Live]) -> Option<Vec<Live>> {
    if all.is_empty() {
        return Some(Vec::new());
    }
    let answers: Vec<_> = std::thread::scope(|s| {
        let jobs: Vec<_> = all
            .chunks(all.len().div_ceil(WORKERS))
            .map(|part| {
                s.spawn(move || {
                    system::com();
                    let client = client().ok();
                    let mut missed = 0;
                    part.iter()
                        .map(|c| {
                            // 인터넷이 끊겼으면 남은 채널까지 하나씩 기다리지 않는다.
                            let answer = client.as_ref().filter(|_| missed < 3).and_then(|client| status(client, c));
                            missed = if answer.is_none() { missed + 1 } else { 0 };
                            (c, answer)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    });
    if answers.iter().all(|(_, a)| a.is_none()) {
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
                    let _ = serde_json::to_string(&all).map(|t| std::fs::write(file(), t));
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
    fn channels_are_read_from_the_page() {
        let (a, b, c) = ("a".repeat(32), "b".repeat(32), "c".repeat(32));
        let raw = format!(r#"{{"code":200,"content":{{"totalPage":1,"followingList":[{{"channelId":"{a}","channel":{{"channelId":"{a}","channelName":"가\"나","channelImageUrl":"https://x.pstatic.net/1.png"}},"streamer":{{"openLive":true}}}},{{"channelId":"{b}","channel":{{"channelId":"{b}","channelName":"channelId","channelImageUrl":null}}}}]}}}}"#);
        let want = vec![Channel { id: a, name: "가\"나".into(), image: Some("https://x.pstatic.net/1.png".into()) }, Channel { id: b, name: "channelId".into(), image: None }];
        assert_eq!(look(&format!("{LIST_TITLE}?page=0 - Edge"), &raw), Some(Page::List(want)));
        let spaced = format!("1\n followingList\n2   \"channelId\" : \"{c}\",\n3   \"channelName\" : \"다\"\n");
        assert_eq!(channels(&spaced), [Channel { id: c, name: "다".into(), image: None }]);
        assert_eq!(look("api.chzzk.naver.com - Edge", "HTTP ERROR 401"), Some(Page::SignedOut));
        assert_eq!(look(LIST_TITLE, r#"{"code":401,"message":"권한이 없습니다."} 예쁜 인쇄"#), Some(Page::SignedOut));
        assert_eq!(look("api.chzzk.naver.com - Edge", "불러오는 중"), None);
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
    #[ignore = "TITLE이 제목에 든 브라우저 창에서 채널을 읽고, 그 채널들의 방송 상태를 실제로 묻는다"]
    fn real_page() {
        system::com();
        let title = std::env::var("TITLE").unwrap();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            let all = browser::page(&title, |_, text| {
                println!("글자 {} 채널 {} 로그아웃 {}", text.len(), channels(text).len(), look("", text) == Some(Page::SignedOut));
                Some(channels(text)).filter(|c| !c.is_empty())
            });
            println!("{:?}", start.elapsed());
            let Some(all) = all else {
                std::thread::sleep(Duration::from_millis(700));
                continue;
            };
            let asked = Instant::now();
            let live = lives(&all, &[]).unwrap();
            println!("채널 {} 그림 {} 방송 중 {} 시각 {} 시청자 {} {:?}", all.len(), all.iter().filter(|c| c.image.is_some()).count(), live.len(), live.iter().filter(|l| l.since > 0 && l.since <= now()).count(), live.iter().filter(|l| l.viewers > 0).count(), asked.elapsed());
            return;
        }
    }
}
