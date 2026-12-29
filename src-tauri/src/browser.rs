//! 브라우저에서 재생 중인 것이 YouTube 영상인지(번호), SoundCloud 곡인지 알아내기.
//! 브라우저가 Windows에 앞 영상의 그림을 넘겨줄 때가 있어 번호로 맞는 커버를 받고, SoundCloud 곡은 제목 모양과 상관없이 가사를 찾는다.
//! 창 제목이 재생 중인 제목과 맞거나 SoundCloud 창일 때만 주소창을 읽고, 주소는 번호와 사이트만 가려내고 버린다.
use crate::{controls, system};
use std::collections::VecDeque;
use std::sync::Mutex;
use windows::core::{Interface, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowTextW;

const BROWSERS: [&str; 6] = ["msedge.exe", "chrome.exe", "whale.exe", "brave.exe", "opera.exe", "vivaldi.exe"];

#[derive(Clone, PartialEq, Debug)]
pub enum Site {
    /// 영상 번호
    YouTube(String),
    SoundCloud,
}

/// 마지막으로 알아낸 곳. sure가 아니면 보고 있지 않은 탭이라 짐작한 것이다.
struct Found {
    file: String,
    title: String,
    site: Site,
    sure: bool,
}
static FOUND: Mutex<Option<Found>> = Mutex::new(None);

/// 지금 제목으로 주소창을 읽은 횟수와, 제목이 맞는 창이 없던 횟수. 제목이 맞아도 아는 사이트가 아니면 몇 번만 읽고 그만둔다.
#[derive(Default)]
struct Tries {
    title: String,
    read: u32,
    missed: u32,
}
static TRIES: Mutex<Tries> = Mutex::new(Tries { title: String::new(), read: 0, missed: 0 });
const MOST: u32 = 5;

pub fn site(title: &str) -> Option<Site> {
    FOUND.lock().unwrap().as_ref().filter(|f| f.title == title).map(|f| f.site.clone())
}

/// 주소창을 읽는 데 1초쯤 걸리므로 따로 찾는다. 알아낸 것이 달라지면 `done`을 부른다.
pub fn look(exe: &str, title: &str, done: impl FnOnce() + Send + 'static) {
    let file = exe.rsplit('\\').next().unwrap_or(exe).to_lowercase();
    if title.is_empty() || !BROWSERS.contains(&file.as_str()) || FOUND.lock().unwrap().as_ref().is_some_and(|f| f.sure && f.title == title) {
        return;
    }
    let title = title.to_owned();
    std::thread::spawn(move || {
        system::com();
        let before = site(&title);
        search(&file, &title);
        if site(&title) != before {
            done();
        }
    });
}

fn search(file: &str, title: &str) {
    let windows: Vec<(HWND, String)> = controls::windows_of(file).into_iter().map(|w| (w, caption(w))).collect();
    let wanted = tidy(title);
    let front: Vec<_> = windows.iter().filter(|(_, text)| text.contains(&wanted)).collect();
    let missed = {
        let mut tries = TRIES.lock().unwrap();
        if tries.title != title {
            *tries = Tries { title: title.to_owned(), ..Default::default() };
        }
        if front.is_empty() {
            tries.missed += 1;
        } else {
            if tries.read >= MOST {
                return;
            }
            tries.read += 1;
        }
        tries.missed
    };
    let read = |(w, text): &(HWND, String)| site_of(address(*w).ok().flatten().as_deref(), text);
    let put = |site, sure| *FOUND.lock().unwrap() = Some(Found { file: file.to_owned(), title: title.to_owned(), site, sure });
    if !front.is_empty() {
        match front.into_iter().find_map(read) {
            Some(site) => put(site, true),
            // 다른 사이트의 영상이므로 앞 곡이 SoundCloud였어도 이어 보지 않는다.
            None => *FOUND.lock().unwrap() = None,
        }
        return;
    }
    // 창 제목은 늦게 바뀌므로 한 번 더 보고도 맞는 창이 없을 때만 짐작한다.
    // 앞 곡이 SoundCloud였으면 뒤에서 다음 곡으로 넘어간 것으로, 아니면 다른 곡을 둘러보는 SoundCloud 창이 있는지 본다.
    if missed < 2 {
        return;
    }
    let after = FOUND.lock().unwrap().as_ref().is_some_and(|f| f.file == file && f.site == Site::SoundCloud);
    if after || missed == 2 && windows.iter().filter(|(_, text)| text.contains("SoundCloud")).any(|w| read(w) == Some(Site::SoundCloud)) {
        put(Site::SoundCloud, false);
    }
}

fn caption(window: HWND) -> String {
    let mut text = [0u16; 1024];
    let n = unsafe { GetWindowTextW(window, &mut text) } as usize;
    tidy(&String::from_utf16_lossy(&text[..n]))
}

/// 앱으로 설치한 SoundCloud 창에는 주소창이 없어 창 제목으로 본다.
fn site_of(address: Option<&str>, caption: &str) -> Option<Site> {
    let Some(address) = address else { return caption.contains("SoundCloud").then_some(Site::SoundCloud) };
    let host = address.trim_start_matches("https://").split(['/', '?', '#']).next()?;
    if ["soundcloud.com", "www.soundcloud.com", "m.soundcloud.com"].contains(&host) {
        return Some(Site::SoundCloud);
    }
    video_id(address).map(Site::YouTube)
}

fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 웹 페이지 안은 들여다보지 않고 브라우저 자체의 입력 칸만 찾는다.
fn address(window: HWND) -> Result<Option<String>> {
    unsafe {
        let ui = controls::client()?;
        let walker = ui.RawViewWalker()?;
        let mut queue = VecDeque::from([ui.ElementFromHandle(window)?]);
        for _ in 0..800 {
            let Some(e) = queue.pop_front() else { break };
            let kind = e.CurrentControlType().unwrap_or_default();
            if kind == UIA_DocumentControlTypeId {
                continue;
            }
            if kind == UIA_EditControlTypeId {
                let value = e.GetCurrentPattern(UIA_ValuePatternId).and_then(|p| p.cast::<IUIAutomationValuePattern>()).and_then(|p| p.CurrentValue());
                if let Ok(value) = value {
                    return Ok(Some(value.to_string()));
                }
            }
            let mut next = walker.GetFirstChildElement(&e).ok();
            while let Some(child) = next {
                next = walker.GetNextSiblingElement(&child).ok();
                queue.push_back(child);
            }
        }
        Ok(None)
    }
}

/// 제목에 `title`이 든 브라우저 창마다, 웹 페이지의 글자와 번호가 `prefix`로 시작하는 확인란의 나머지 번호를 읽는다.
/// 이용자가 연결을 눌러 연 페이지를 읽을 때만 쓴다.
pub fn marks(title: &str, prefix: &str) -> Vec<(String, Vec<String>)> {
    let Ok(ui) = controls::client() else { return Vec::new() };
    let windows = BROWSERS.iter().chain(&["firefox.exe"]).flat_map(|b| controls::windows_of(b));
    windows.filter(|w| caption(*w).contains(title)).filter_map(|w| read_marks(&ui, w, prefix).ok()).collect()
}
fn read_marks(ui: &IUIAutomation, window: HWND, prefix: &str) -> Result<(String, Vec<String>)> {
    unsafe {
        let kind = |k: UIA_CONTROLTYPE_ID| ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(k.0));
        let window = ui.ElementFromHandle(window)?;
        let pages = window.FindAll(TreeScope_Descendants, &kind(UIA_DocumentControlTypeId)?)?;
        let text = |i| pages.GetElement(i)?.GetCurrentPattern(UIA_TextPatternId)?.cast::<IUIAutomationTextPattern>()?.DocumentRange()?.GetText(4000);
        let texts: Vec<String> = (0..pages.Length()?).filter_map(|i| text(i).ok()).map(|t| t.to_string()).collect();
        let cache = ui.CreateCacheRequest()?;
        cache.AddProperty(UIA_AutomationIdPropertyId)?;
        let boxes = window.FindAllBuildCache(TreeScope_Descendants, &kind(UIA_CheckBoxControlTypeId)?, &cache)?;
        let id = |i| boxes.GetElement(i)?.CachedAutomationId();
        let ids = (0..boxes.Length()?).filter_map(|i| id(i).ok()).filter_map(|t| t.to_string().strip_prefix(prefix).map(str::to_owned)).collect();
        Ok((texts.join("\n"), ids))
    }
}

/// "https://www.youtube.com/watch?v=번호&t=3s", "youtube.com/shorts/번호"에서 번호만 꺼낸다.
fn video_id(address: &str) -> Option<String> {
    let rest = address.trim_start_matches("https://").trim_start_matches("www.").trim_start_matches("m.").strip_prefix("youtube.com/")?;
    let id = match rest.strip_prefix("watch?") {
        Some(query) => query.split(['&', '#']).find_map(|q| q.strip_prefix("v="))?,
        None => rest.strip_prefix("shorts/").or(rest.strip_prefix("live/"))?.split(['?', '/', '&', '#']).next()?,
    };
    (id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then(|| id.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "TITLE이 제목에 든 브라우저 창의 주소창을 읽는다"]
    fn real_window() {
        system::com();
        let title = std::env::var("TITLE").unwrap();
        let start = std::time::Instant::now();
        search("msedge.exe", &title);
        println!("{:?} {:?}", site(&title), start.elapsed());
    }
    #[test]
    fn soundcloud_is_known_by_its_address() {
        for a in ["soundcloud.com/a/b", "https://soundcloud.com/a/b?in=c", "m.soundcloud.com", "https://www.soundcloud.com/discover"] {
            assert_eq!(site_of(Some(a), ""), Some(Site::SoundCloud), "{a}");
        }
        for a in ["example.com/soundcloud.com/a", "soundcloud.com.example.com/a", "notsoundcloud.com/a", ""] {
            assert_eq!(site_of(Some(a), "Stream a by b | SoundCloud"), None, "{a}");
        }
        assert_eq!(site_of(None, "SoundCloud - Stream a by b"), Some(Site::SoundCloud));
        assert_eq!(site_of(None, "a - YouTube"), None);
        assert_eq!(site_of(Some("youtube.com/watch?v=dQw4w9WgXcQ"), "SoundCloud"), Some(Site::YouTube("dQw4w9WgXcQ".into())));
    }
    #[test]
    fn only_youtube_videos_have_a_number() {
        let id = Some("dQw4w9WgXcQ".to_owned());
        for a in ["youtube.com/watch?v=dQw4w9WgXcQ", "https://www.youtube.com/watch?list=PL1&v=dQw4w9WgXcQ&t=3s", "youtube.com/shorts/dQw4w9WgXcQ?feature=share", "m.youtube.com/live/dQw4w9WgXcQ"] {
            assert_eq!(video_id(a), id, "{a}");
        }
        for a in ["youtube.com", "youtube.com/watch?v=../../x", "example.com/youtube.com/watch?v=dQw4w9WgXcQ", "music.youtube.com/watch?v=dQw4w9WgXcQ", ""] {
            assert_eq!(video_id(a), None, "{a}");
        }
    }
}
