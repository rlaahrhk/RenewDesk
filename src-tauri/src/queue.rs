//! Spotify에서 다음에 나올 곡 읽기. Windows의 재생 정보에는 다음 곡이 없어, Spotify 창의 재생목록 화면을 접근성 기능으로 읽는다.
//! 순서 바꾸기는 넣지 않는다. Spotify가 밖에 열어 두지 않아 메뉴를 대신 눌러야 하는데, 느리고 곡이 겹치거나 빠진다.
use crate::{controls, system};
use serde::Serialize;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{Interface, Result, BSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

/// 보여 줄 곡 수
const SHOWN: usize = 20;

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Track {
    title: String,
    artist: String,
}

struct Part {
    kind: UIA_CONTROLTYPE_ID,
    name: String,
    id: String,
    /// 메뉴를 펼치는 단추
    menu: bool,
}
impl Part {
    fn button(&self, names: &[&str]) -> bool {
        self.kind == UIA_ButtonControlTypeId && names.contains(&self.name.as_str())
    }
}

/// 재생 막대에 있는 단추들. Spotify를 한국어나 영어로 쓸 때의 이름이다.
const QUEUE: [&str; 3] = ["재생목록", "대기열", "Queue"];
const PLAYING: [&str; 2] = ["지금 재생 중 보기", "Now playing view"];
/// "지금 재생 중" 화면이 열려 있을 때만 그 안에 있는 단추
fn playing_open(p: &Part) -> bool {
    p.button(&["지금 재생 중 화면 숨기기", "Hide Now Playing view"])
}

/// 재생목록 화면이 열려 있지 않으면 None. 첫 표는 지금 곡이고, 그 뒤로 직접 넣은 곡과 듣던 플레이리스트의 곡이 나올 차례대로 있다.
fn read_queue(parts: &[Part]) -> Option<Vec<Track>> {
    let start = parts.iter().position(|p| p.id == "queue-panel")?;
    let (mut tracks, mut tables): (Vec<(String, Vec<&str>)>, _) = (Vec::new(), 0);
    let mut inside = false;
    for p in &parts[start..] {
        if p.kind == UIA_DataGridControlTypeId {
            tables += 1;
            inside = false;
        } else if p.kind == UIA_TreeItemControlTypeId && tables > 1 {
            if tracks.len() == SHOWN {
                break;
            }
            tracks.push((p.name.clone(), Vec::new()));
            inside = true;
        } else if p.menu {
            // 줄의 마지막 단추. 그 뒤의 링크는 다음 표의 제목이다.
            inside = false;
        } else if inside && p.kind == UIA_HyperlinkControlTypeId && !p.name.is_empty() {
            tracks.last_mut()?.1.push(&p.name);
        }
    }
    Some(tracks.into_iter().map(|(title, artists)| Track { title, artist: artists.join(", ") }).collect())
}

/// "지금 재생 중" 화면 아래쪽의 다음 곡 한 개. "재생목록 열기" 바로 뒤에 있다.
fn read_next(parts: &[Part]) -> Option<Track> {
    let open = parts.iter().position(|p| p.button(&["재생목록 열기", "대기열 열기", "Open queue"]))?;
    let near = &parts[open + 1..parts.len().min(open + 12)];
    let title = near.iter().position(|p| p.kind == UIA_GroupControlTypeId && !p.name.is_empty())?;
    let artist: Vec<_> = near[title..].iter().take_while(|p| !p.menu).filter(|p| p.kind == UIA_HyperlinkControlTypeId).map(|p| p.name.as_str()).collect();
    Some(Track { title: near[title].name.clone(), artist: artist.join(", ") })
}

struct Spotify {
    ui: IUIAutomation,
    root: IUIAutomationElement,
    window: HWND,
}

impl Spotify {
    /// 최소화한 창도 읽을 수 있다. 창이 여럿이면 재생목록 단추가 있는 것을 쓴다.
    fn find() -> Option<Spotify> {
        system::com();
        let ui = controls::client().ok()?;
        let all: Vec<Spotify> = controls::windows_of("Spotify.exe").into_iter().filter_map(|window| Some(Spotify { ui: ui.clone(), root: unsafe { ui.ElementFromHandle(window) }.ok()?, window })).collect();
        // 접근성 정보는 처음 물을 때부터 만들기 시작해 조금 늦게 채워진다.
        for wait in [0, 400, 800] {
            std::thread::sleep(Duration::from_millis(wait));
            if let Some(i) = all.iter().position(|s| s.panel().is_some() || s.button(&QUEUE).is_some()) {
                return all.into_iter().nth(i);
            }
        }
        None
    }

    /// 오른쪽 칸. 창 전체보다 훨씬 빨리 읽힌다.
    fn panel(&self) -> Option<IUIAutomationElement> {
        self.with_id("Desktop_PanelContainer_Id")
    }
    fn with_id(&self, id: &str) -> Option<IUIAutomationElement> {
        unsafe { self.ui.CreatePropertyCondition(UIA_AutomationIdPropertyId, &VARIANT::from(id)).and_then(|c| self.root.FindFirst(TreeScope_Descendants, &c)) }.ok()
    }
    /// 창 전체를 읽으면 오래 걸리므로 이름이 맞는 단추 하나만 찾는다.
    fn button(&self, names: &[&str]) -> Option<IUIAutomationElement> {
        names.iter().find_map(|name| unsafe {
            let named = self.ui.CreatePropertyCondition(UIA_NamePropertyId, &VARIANT::from(*name)).ok()?;
            let button = self.ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ButtonControlTypeId.0)).ok()?;
            self.root.FindFirst(TreeScope_Descendants, &self.ui.CreateAndCondition(&named, &button).ok()?).ok()
        })
    }
    fn panel_parts(&self) -> Vec<Part> {
        self.panel().and_then(|p| self.parts(&p).ok()).unwrap_or_default()
    }

    fn parts(&self, root: &IUIAutomationElement) -> Result<Vec<Part>> {
        unsafe {
            let of = |t: UIA_CONTROLTYPE_ID| self.ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(t.0));
            let mut wanted = of(UIA_ButtonControlTypeId)?;
            for t in [UIA_HyperlinkControlTypeId, UIA_GroupControlTypeId, UIA_DataGridControlTypeId, UIA_TreeItemControlTypeId, UIA_PaneControlTypeId] {
                wanted = self.ui.CreateOrCondition(&wanted, &of(t)?)?.cast()?;
            }
            let cache = self.ui.CreateCacheRequest()?;
            for p in [UIA_NamePropertyId, UIA_AutomationIdPropertyId, UIA_ControlTypePropertyId, UIA_IsExpandCollapsePatternAvailablePropertyId] {
                cache.AddProperty(p)?;
            }
            let list = root.FindAllBuildCache(TreeScope_Descendants, &wanted, &cache)?;
            let text = |s: Result<BSTR>| s.map(|s| s.to_string().trim().to_owned()).unwrap_or_default();
            let has = |e: &IUIAutomationElement, p| e.GetCachedPropertyValue(p).and_then(|v| bool::try_from(&v)).unwrap_or(false);
            Ok((0..list.Length()?)
                .filter_map(|i| list.GetElement(i).ok())
                .map(|e| Part {
                    kind: e.CachedControlType().unwrap_or_default(),
                    name: text(e.CachedName()),
                    id: text(e.CachedAutomationId()),
                    menu: has(&e, UIA_IsExpandCollapsePatternAvailablePropertyId) && e.CachedControlType().is_ok_and(|k| k == UIA_ButtonControlTypeId),
                })
                .collect())
        }
    }

    fn press(&self, names: &[&str]) -> bool {
        self.button(names).is_some_and(|e| controls::press(&e).is_ok())
    }

    /// 재생목록 화면을 읽는다. 닫혀 있으면 열고, 원래 무엇이 있었는지 적어 둔다.
    fn queue(&self) -> Option<Vec<Track>> {
        let parts = self.panel_parts();
        if let Some(q) = read_queue(&parts) {
            return Some(q);
        }
        if !self.press(&QUEUE) {
            return None;
        }
        *BEFORE.lock().unwrap() = Some(if parts.iter().any(playing_open) { Before::Playing } else { Before::Closed });
        let (since, mut again) = (Instant::now(), true);
        // 최소화한 Spotify는 화면을 드물게 그려 몇 초 걸리기도 한다.
        while since.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(150));
            // 화면이 먼저 뜨고 곡은 조금 뒤에 채워진다.
            if let Some(q) = read_queue(&self.panel_parts()).filter(|q| !q.is_empty() || since.elapsed() > Duration::from_secs(3)) {
                return Some(q);
            }
            // 화면이 바뀌는 중에 눌리면 놓치기도 한다. 단추가 꺼져 있을 때만 한 번 더 누른다.
            if again && since.elapsed() > Duration::from_secs(3) {
                again = false;
                if self.is_off(&QUEUE) {
                    self.press(&QUEUE);
                }
            }
        }
        None
    }
    fn is_off(&self, names: &[&str]) -> bool {
        self.button(names).is_some_and(|e| unsafe { e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId).and_then(|t| t.CurrentToggleState()) }.is_ok_and(|s| s == ToggleState_Off))
    }

    /// 우리가 연 재생목록 화면을 원래대로 돌린다. 그 사이 사용자가 다른 화면으로 바꿨으면 그대로 둔다.
    fn restore(&self) {
        let Some(before) = BEFORE.lock().unwrap().take() else { return };
        if self.with_id("queue-panel").is_some() {
            self.press(if before == Before::Playing { &PLAYING } else { &QUEUE });
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Before {
    Playing,
    Closed,
}
/// 재생목록 화면을 우리가 열었으면 그 전에 있던 화면
static BEFORE: Mutex<Option<Before>> = Mutex::new(None);
/// 여러 요청이 한 창을 동시에 만지지 않게 한다.
static TURN: Mutex<()> = Mutex::new(());

/// 다음에 나올 곡들. 읽은 뒤 Spotify 화면은 원래대로 돌린다.
pub fn list() -> std::result::Result<Vec<Track>, String> {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    const LOST: &str = "Spotify 창에서 재생목록을 찾지 못했습니다.";
    let spotify = Spotify::find().ok_or(LOST)?;
    let found = spotify.queue();
    // 화면을 되돌리는 동안 기다리게 하지 않는다.
    std::thread::spawn(restore);
    found.ok_or_else(|| LOST.into())
}

fn restore() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let opened = BEFORE.lock().unwrap().is_some();
    if let Some(s) = opened.then(Spotify::find).flatten() {
        s.restore();
    }
}

/// 바로 다음 곡. 재생목록 화면을 여는 것은 다른 방법이 없고 Spotify를 쓰는 중이 아닐 때만 한다.
pub fn next() -> Option<Track> {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let spotify = Spotify::find()?;
    let parts = spotify.panel_parts();
    if let Some(t) = read_queue(&parts).map_or_else(|| read_next(&parts), |q| q.into_iter().next()) {
        return Some(t);
    }
    if unsafe { GetForegroundWindow() } == spotify.window {
        return None;
    }
    let found = spotify.queue().and_then(|q| q.into_iter().next());
    spotify.restore();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(kind: UIA_CONTROLTYPE_ID, name: &str) -> Part {
        Part { kind, name: name.into(), id: String::new(), menu: false }
    }
    fn row(title: &str, artists: &[&str]) -> Vec<Part> {
        let b = UIA_ButtonControlTypeId;
        let mut p = vec![part(UIA_TreeItemControlTypeId, title), part(UIA_GroupControlTypeId, title), part(b, "재생하기")];
        p.extend(artists.iter().map(|a| part(UIA_HyperlinkControlTypeId, a)));
        p.push(Part { menu: true, ..part(b, "추가 옵션") });
        p
    }
    fn track(title: &str, artist: &str) -> Track {
        Track { title: title.into(), artist: artist.into() }
    }

    #[test]
    fn upcoming_songs_are_listed_in_play_order() {
        let grid = UIA_DataGridControlTypeId;
        let mut p = vec![part(UIA_TreeItemControlTypeId, "내 라이브러리"), Part { id: "queue-panel".into(), ..part(UIA_PaneControlTypeId, "재생목록") }, part(grid, "지금 재생 중")];
        p.extend(row("지금 곡", &["가수"]));
        p.extend([part(UIA_ButtonControlTypeId, "재생목록 지우기"), part(grid, "다음 재생 항목")]);
        p.extend(row("넣은 곡", &["가", "나"]));
        p.extend([part(UIA_HyperlinkControlTypeId, "좋아요 표시한 곡"), part(grid, "다음")]);
        p.extend(row("다음 곡", &["다"]));
        assert_eq!(read_queue(&p).unwrap(), [track("넣은 곡", "가, 나"), track("다음 곡", "다")]);
        assert!(read_queue(&p[2..]).is_none());
    }

    #[test]
    fn next_song_is_read_without_opening_the_queue() {
        let mut p = vec![part(UIA_GroupControlTypeId, "딴것"), part(UIA_ButtonControlTypeId, "재생목록 열기"), part(UIA_GroupControlTypeId, "다음 곡"), part(UIA_GroupControlTypeId, "")];
        p.extend(row("x", &["가수"]).split_off(2));
        assert_eq!(read_next(&p), Some(track("다음 곡", "가수")));
        assert_eq!(read_next(&p[..1]), None);
    }

    /// 제목은 적지 않고 개수만 적는다. 연 화면은 되돌린다.
    #[test]
    #[ignore = "켜져 있는 Spotify 창을 읽는다"]
    fn real_queue() {
        let view = || Spotify::find().map(|s| s.panel_parts()).map(|p| (read_queue(&p).is_some(), p.iter().any(playing_open)));
        println!("처음 화면(재생목록, 지금 재생 중) {:?}", view());
        let at = Instant::now();
        println!("다음 곡 {:?} {:?}", next().map(|t| (t.title.chars().count(), t.artist.chars().count())), at.elapsed());
        for _ in 0..3 {
        let at = Instant::now();
        println!("목록 {:?} {:?}", list().map(|t| (t.len(), t.iter().filter(|t| t.artist.is_empty()).count())), at.elapsed());
        std::thread::sleep(Duration::from_millis(2500));
        println!("끝난 화면 {:?}", view());
        }
    }
}
