//! 치지직에서 팔로우한 스트리머의 방송 상태. 이용자가 로그인 창에서 직접 로그인하면, 그 창 안에서 목록을 받아 결과만 넘겨받는다.
//! 비밀번호와 쿠키는 읽지 않는다. 로그인은 WebView에만 남고, 연결을 해제하면 로그아웃한다.
use crate::settings;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const LABEL: &str = "chzzk";
/// 목록을 물을 때 띄워 두는 가벼운 페이지. 치지직 첫 화면은 영상을 틀어 무겁다.
const PAGE: &str = "https://chzzk.naver.com/robots.txt";
const LOGIN: &str = "https://nid.naver.com/nidlogin.login?url=https%3A%2F%2Fchzzk.naver.com%2Frobots.txt";
const LOGOUT: &str = "https://nid.naver.com/nidlogin.logout?returl=https%3A%2F%2Fchzzk.naver.com%2Frobots.txt";
const EVERY: Duration = Duration::from_secs(60);
const FULL: Duration = Duration::from_secs(10 * 60);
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

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Live {
    #[serde(flatten)]
    channel: Channel,
    title: String,
    /// "저스트 채팅"이나 게임 이름
    category: String,
    /// 방송을 켠 때(유닉스 밀리초). 모르면 0
    since: i64,
    /// 지금 보고 있는 사람 수
    #[serde(default)]
    viewers: u64,
}

/// step: off · login(로그인 창이 떠 있음) · wait · ok · expired(다시 로그인해야 함) · failed(응답 없음)
#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct State {
    step: &'static str,
    live: Vec<Live>,
    all: Vec<Channel>,
}

/// 페이지에서 돌려받는 결과
#[derive(Deserialize)]
struct Found {
    live: Vec<Live>,
    all: Option<Vec<Channel>>,
}

#[derive(PartialEq)]
enum Ask {
    Connect,
    Disconnect,
    Refresh,
    /// 치지직 페이지가 열렸다. 로그인이나 로그아웃을 마치고 돌아온 때이기도 하다.
    Loaded,
    Closed,
}

static STATE: Mutex<State> = Mutex::new(State { step: "off", live: Vec::new(), all: Vec::new() });
static ASK: Mutex<Option<Sender<Ask>>> = Mutex::new(None);

pub fn current() -> State {
    STATE.lock().unwrap().clone()
}

fn send(ask: Ask) {
    if let Some(tx) = ASK.lock().unwrap().as_ref() {
        let _ = tx.send(ask);
    }
}
pub fn connect() {
    send(Ask::Connect);
}
pub fn disconnect() {
    send(Ask::Disconnect);
}
pub fn refresh() {
    send(Ask::Refresh);
}

/// fresh는 방금 방송을 켠 채널의 번호
fn put(app: &AppHandle, next: State, fresh: Vec<String>) {
    let mut now = STATE.lock().unwrap();
    if *now != next || !fresh.is_empty() {
        *now = next.clone();
        let _ = app.emit("chzzk", serde_json::json!({ "state": next, "fresh": fresh }));
    }
}
fn step(app: &AppHandle, step: &'static str) {
    put(app, State { step, ..current() }, Vec::new());
}

/// 연결해 두었다는 표시만 적는다. 로그인 정보는 적지 않는다.
fn flag() -> PathBuf {
    settings::dir().join("chzzk.linked")
}

fn window(app: &AppHandle, url: &str) -> Option<WebviewWindow> {
    let url: Url = url.parse().ok()?;
    if let Some(w) = app.get_webview_window(LABEL) {
        w.navigate(url).ok()?;
        return Some(w);
    }
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title("치지직 연결 - ‘로그인 상태 유지’를 켜고 로그인해 주세요")
        .inner_size(520., 760.)
        .center()
        .visible(false)
        .on_navigation(|url| matches!(url.scheme(), "https" | "about"))
        .on_page_load(|_, page| {
            if page.event() == PageLoadEvent::Finished && page.url().host_str() == Some("chzzk.naver.com") {
                send(Ask::Loaded);
            }
        })
        .build()
        .inspect_err(|e| eprintln!("치지직 창을 만들지 못했습니다: {e}"))
        .ok()?;
    w.on_window_event(|e| {
        if let WindowEvent::Destroyed = e {
            send(Ask::Closed);
        }
    });
    Some(w)
}
fn drop_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
}

/// 페이지 안에서 목록을 받는다. 방송을 켠 때는 목록에 없어 채널마다 한 번씩만 따로 묻는다.
const JOB: &str = r#"window.__rd = null; (async (full) => {
  if (location.host !== 'chzzk.naver.com') throw 'page';
  const get = async (path, credentials) => {
    const r = await fetch('https://api.chzzk.naver.com/' + path, { credentials, signal: AbortSignal.timeout(12000) });
    if (r.status === 401 || r.status === 403) throw 'login';
    if (!r.ok) throw 'http';
    return (await r.json()).content ?? {};
  };
  const list = (c) => c.followingList ?? c.data ?? [];
  const about = (f) => ({ id: f.channel?.channelId ?? f.channelId, name: f.channel?.channelName ?? '', image: f.channel?.channelImageUrl || null });
  const seen = window.__seen ??= new Map();
  if (full) seen.clear();
  const live = [];
  const items = list(await get('service/v1/channels/followings/live', 'include')).filter((f) => about(f).id);
  const one = async (f) => {
    const c = about(f), info = f.liveInfo ?? {};
    let d = seen.get(c.id);
    if (!d) {
      try { d = await get(`polling/v2/channels/${c.id}/live-status`, 'omit'); seen.set(c.id, d); } catch { d = {}; }
    }
    live.push({ ...c, title: info.liveTitle ?? d.liveTitle ?? '', category: info.liveCategoryValue ?? d.liveCategoryValue ?? '', since: d.openDate ? Date.parse(d.openDate.replace(' ', 'T') + '+09:00') || 0 : 0, viewers: Number(info.concurrentUserCount ?? d.concurrentUserCount) || 0 });
  };
  for (let i = 0; i < items.length; i += 8) await Promise.all(items.slice(i, i + 8).map(one));
  for (const id of [...seen.keys()]) if (!live.some((l) => l.id === id)) seen.delete(id);
  let all = null;
  if (full) {
    all = new Map();
    for (let page = 0; page < 20; page++) {
      const c = await get(`service/v1/channels/followings?page=${page}&size=505&sortType=FOLLOW`, 'include'), before = all.size;
      for (const f of list(c)) { const a = about(f); if (a.id) all.set(a.id, a); }
      if (all.size === before || page + 1 >= (c.totalPage ?? 99)) break;
    }
    all = [...all.values()];
  }
  return { live, all };
})(FULL).then((v) => { window.__rd = v; }, (e) => { window.__rd = { error: String(e) }; });"#;

fn ask_page(window: &WebviewWindow, full: bool) -> Option<Value> {
    window.eval(JOB.replace("(FULL)", if full { "(true)" } else { "(false)" })).ok()?;
    let until = Instant::now() + Duration::from_secs(45);
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(400));
        let (tx, rx) = channel();
        window.eval_with_callback("window.__rd ?? null", move |text| drop(tx.send(text))).ok()?;
        let value: Value = serde_json::from_str(&rx.recv_timeout(Duration::from_secs(5)).ok()?).ok()?;
        if !value.is_null() {
            return Some(value);
        }
    }
    None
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
        let mut linked = flag().exists();
        let (mut login, mut leaving, mut loaded) = (false, false, false);
        let mut seen = Seen::default();
        let mut full_at: Option<Instant> = None;
        let mut wait = Duration::from_secs(5);
        if linked {
            step(&app, "wait");
        }
        loop {
            let ask = rx.recv_timeout(wait).ok();
            wait = EVERY;
            match ask {
                Some(Ask::Connect) => {
                    if let Some(w) = if login { app.get_webview_window(LABEL) } else { window(&app, LOGIN) } {
                        (login, leaving, loaded) = (true, false, false);
                        let _ = w.show();
                        let _ = w.unminimize();
                        let _ = w.set_focus();
                        step(&app, "login");
                    }
                    continue;
                }
                Some(Ask::Disconnect) => {
                    let _ = std::fs::remove_file(flag());
                    (linked, login, loaded, seen, full_at) = (false, false, false, Seen::default(), None);
                    put(&app, State { step: "off", live: Vec::new(), all: Vec::new() }, Vec::new());
                    leaving = window(&app, LOGOUT).is_some();
                    continue;
                }
                Some(Ask::Loaded) if leaving => {
                    leaving = false;
                    drop_window(&app);
                    continue;
                }
                Some(Ask::Loaded) => {
                    loaded = true;
                    if login {
                        if let Some(w) = app.get_webview_window(LABEL) {
                            let _ = w.hide();
                        }
                        let _ = std::fs::write(flag(), "");
                        (login, linked, seen, full_at) = (false, true, Seen::default(), None);
                        step(&app, "wait");
                    }
                }
                Some(Ask::Closed) => {
                    if app.get_webview_window(LABEL).is_none() {
                        loaded = false;
                        if login {
                            login = false;
                            step(&app, if linked { "expired" } else { "off" });
                        }
                    }
                    continue;
                }
                Some(Ask::Refresh) | None => {}
            }
            if login || leaving || !linked || (current().step == "expired" && ask.is_none()) {
                continue;
            }
            // 위젯을 바에서 뺐으면 창도 닫아 메모리를 돌려준다.
            if !settings::uses_widget(LABEL) {
                drop_window(&app);
                loaded = false;
                continue;
            }
            let Some(w) = app.get_webview_window(LABEL).filter(|_| loaded) else {
                // 지난번에 연 페이지가 아직도 안 열렸으면(인터넷 끊김 등) 처음부터 다시 연다.
                if app.get_webview_window(LABEL).is_some() {
                    if ask.is_some() {
                        continue;
                    }
                    drop_window(&app);
                    if current().live.is_empty() && current().all.is_empty() {
                        step(&app, "failed");
                    }
                }
                window(&app, PAGE);
                continue;
            };
            let full = full_at.is_none_or(|t| t.elapsed() >= FULL);
            let answer = ask_page(&w, full);
            if answer.is_none() {
                drop_window(&app);
                loaded = false;
            }
            if answer.as_ref().is_some_and(|v| v["error"] == "login") {
                put(&app, State { step: "expired", live: Vec::new(), all: Vec::new() }, Vec::new());
                (seen, full_at) = (Seen::default(), None);
                continue;
            }
            match answer.and_then(|v| serde_json::from_value::<Found>(v).ok()) {
                Some(found) => {
                    if full {
                        full_at = Some(Instant::now());
                    }
                    let fresh = seen.fresh(&found.live, now());
                    put(&app, State { step: "ok", live: found.live, all: found.all.unwrap_or_else(|| current().all) }, fresh);
                }
                // 한 번쯤 답하지 않아도 보던 목록은 그대로 둔다.
                None if current().step != "ok" => step(&app, "failed"),
                None => {}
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
    fn page_answer_is_read() {
        let found: Found = serde_json::from_str(r#"{"live":[{"id":"a","name":"가","image":null,"title":"t","category":"저스트 채팅","since":5,"viewers":1234}],"all":null}"#).unwrap();
        assert_eq!((found.live[0].channel.name.as_str(), found.live[0].since, found.live[0].viewers, found.all.is_none()), ("가", 5, 1234, true));
        assert!(serde_json::from_str::<Found>(r#"{"error":"http"}"#).is_err());
    }
}
