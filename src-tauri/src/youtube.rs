//! 브라우저에서 재생 중인 YouTube 영상의 번호 찾기. 브라우저가 Windows에 앞 영상의 그림을 넘겨줄 때가 있어, 번호로 맞는 커버를 받는다.
//! 창 제목이 재생 중인 제목과 맞을 때만 그 창의 주소창을 읽고, 주소는 번호만 남기고 버린다.
use crate::{controls, system};
use std::collections::VecDeque;
use std::sync::Mutex;
use windows::core::{Interface, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowTextW;

const BROWSERS: [&str; 6] = ["msedge.exe", "chrome.exe", "whale.exe", "brave.exe", "opera.exe", "vivaldi.exe"];

/// 마지막으로 찾은 (제목, 영상 번호)
static FOUND: Mutex<Option<(String, String)>> = Mutex::new(None);

/// 주소창까지 읽어 본 (제목, 횟수). 제목이 맞아도 YouTube가 아니면 몇 번만 읽고 그만둔다.
static READ: Mutex<(String, u32)> = Mutex::new((String::new(), 0));
const MOST: u32 = 5;

pub fn video(title: &str) -> Option<String> {
    FOUND.lock().unwrap().as_ref().filter(|(t, _)| t == title).map(|(_, id)| id.clone())
}

/// 주소창을 읽는 데 1초쯤 걸리므로 따로 찾는다. 찾으면 `done`을 부른다.
pub fn look(exe: &str, title: &str, done: impl FnOnce() + Send + 'static) {
    let file = exe.rsplit('\\').next().unwrap_or(exe).to_lowercase();
    if title.is_empty() || !BROWSERS.contains(&file.as_str()) || video(title).is_some() {
        return;
    }
    let title = title.to_owned();
    std::thread::spawn(move || {
        system::com();
        let fits = |w: &HWND| {
            let mut text = [0u16; 1024];
            let n = unsafe { GetWindowTextW(*w, &mut text) } as usize;
            tidy(&String::from_utf16_lossy(&text[..n])).contains(&tidy(&title))
        };
        let windows: Vec<HWND> = controls::windows_of(&file).into_iter().filter(fits).collect();
        if windows.is_empty() {
            return;
        }
        {
            let mut read = READ.lock().unwrap();
            if read.0 != title {
                *read = (title.clone(), 0);
            }
            if read.1 >= MOST {
                return;
            }
            read.1 += 1;
        }
        let id = windows.into_iter().find_map(|w| address(w).ok().flatten().and_then(|a| video_id(&a)));
        if let Some(id) = id {
            *FOUND.lock().unwrap() = Some((title, id));
            done();
        }
    });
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
