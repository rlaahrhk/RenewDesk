//! 음악·영상 재생 정보: Windows 미디어 세션(볼륨 조절 창에 나오는 것과 같은 자료)을 읽고 재생을 조절한다.
use crate::{apps, browser, call, image, system};
use serde::Serialize;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use windows::core::Result;
use windows::Media::Control::*;
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Media::Audio::eRender;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;

/// 멈춘 지 이만큼 지나면 다 들은 것으로 보고 치운다.
const KEEP_PAUSED: Duration = Duration::from_secs(300);

#[derive(Clone, Serialize, Debug)]
pub struct Media {
    #[serde(skip)]
    id: String,
    app: String,
    icon: Option<String>,
    title: String,
    artist: String,
    album: String,
    /// 앨범 사진(data URL)
    art: Option<String>,
    playing: bool,
    /// `at`(유닉스 밀리초)일 때의 재생 위치(밀리초)
    position: i64,
    /// 흐르는 빠르기. 배속이면 1보다 크고, 불러오느라 멈춰 있으면 0이다.
    rate: f64,
    /// YouTube 영상 번호
    video: Option<String>,
    /// SoundCloud에서 튼 곡인지
    soundcloud: bool,
    at: i64,
    /// 길이를 모르는 생방송은 0
    duration: i64,
    prev: bool,
    next: bool,
    seek: bool,
    /// 한 곡 반복. 다음 곡으로 넘어가지 않는다.
    looping: bool,
}

impl Media {
    /// 시간이 흘러 위치만 달라진 것은 같은 것으로 본다. 화면이 스스로 이어서 센다. 버퍼링 등으로 조금만 어긋나도 가사가 밀리므로 바로 알린다.
    fn same(&self, o: &Media) -> bool {
        let rate = if self.playing { self.rate } else { 0. };
        let moved = (self.position - o.position) as f64 - (self.at - o.at) as f64 * rate;
        (&self.id, &self.app, &self.title, &self.artist, &self.album, &self.art) == (&o.id, &o.app, &o.title, &o.artist, &o.album, &o.art)
            && (self.rate, &self.video, self.soundcloud, self.playing, self.duration, self.prev, self.next, self.seek, self.looping) == (o.rate, &o.video, o.soundcloud, o.playing, o.duration, o.prev, o.next, o.seek, o.looping)
            && moved.abs() < 120.
    }
}

static CURRENT: Mutex<Option<Media>> = Mutex::new(None);
/// 단추를 누른 뒤 곧바로 다시 읽게 한다.
static POKE: OnceLock<Sender<()>> = OnceLock::new();

pub fn current() -> Option<Media> {
    CURRENT.lock().unwrap().clone()
}

pub fn playing() -> bool {
    CURRENT.lock().unwrap().as_ref().is_some_and(|m| m.playing)
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

/// "앱묶음!Spotify", "Spotify.exe", "MSEdge"를 실행 파일 이름과 견줄 수 있게 줄인다.
fn short(id: &str) -> &str {
    let tail = id.rsplit(['!', '\\']).next().unwrap_or(id);
    tail.strip_suffix(".exe").or(tail.strip_suffix(".EXE")).unwrap_or(tail)
}
fn plays(id: &str, exe: &str) -> bool {
    short(exe).eq_ignore_ascii_case(short(id))
}

fn read_art(source: &IRandomAccessStreamReference) -> Result<Option<String>> {
    let stream = source.OpenReadAsync()?.get()?;
    let size = stream.Size()? as u32;
    if size == 0 || size > 3_000_000 {
        return Ok(None);
    }
    let reader = DataReader::CreateDataReader(&stream)?;
    reader.LoadAsync(size)?.get()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(Some(image::data_url(&bytes)))
}

/// 재생 중인 것을 먼저, 없으면 보여 주던 것을 고른다.
fn choose(manager: &GlobalSystemMediaTransportControlsSessionManager, before: Option<&str>) -> Option<GlobalSystemMediaTransportControlsSession> {
    let id = |s: &GlobalSystemMediaTransportControlsSession| s.SourceAppUserModelId().map(|i| i.to_string()).unwrap_or_default();
    let playing = |s: &GlobalSystemMediaTransportControlsSession| {
        s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
    };
    let all: Vec<_> = manager.GetSessions().ok()?.into_iter().collect();
    let shown = all.iter().find(|s| Some(id(s).as_str()) == before);
    shown.filter(|s| playing(s)).cloned().or_else(|| manager.GetCurrentSession().ok().filter(playing)).or_else(|| all.iter().find(|s| playing(s)).cloned()).or_else(|| shown.cloned())
}

/// 앨범 사진은 곡이 바뀌고 한참 뒤에 오거나 앞 곡의 것이 잠시 남아 있기도 한다.
/// 그래서 처음 30초는 1초마다 다시 읽고, 그 뒤에도 사진이 없으면 올 때까지 읽는다.
#[derive(Default)]
struct Art {
    song: [String; 4],
    tries: u32,
    data: Option<String>,
    /// 어느 사이트인지 찾아본 때
    looked: Option<Instant>,
}
impl Art {
    fn unsure(&self) -> bool {
        self.tries < 30 || self.data.is_none()
    }
}

fn read(s: &GlobalSystemMediaTransportControlsSession, art: &mut Art) -> Result<Media> {
    let (id, info, time, about) = (s.SourceAppUserModelId()?.to_string(), s.GetPlaybackInfo()?, s.GetTimelineProperties()?, s.TryGetMediaPropertiesAsync()?.get()?);
    let (title, artist, album) = (about.Title()?.to_string(), about.Artist()?.to_string(), about.AlbumTitle()?.to_string());
    let song = [id.clone(), title.clone(), artist.clone(), album.clone()];
    if art.song != song {
        *art = Art { song, ..Default::default() };
    }
    if art.unsure() {
        art.tries = art.tries.saturating_add(1);
        if let Some(data) = about.Thumbnail().ok().and_then(|t| read_art(&t).ok().flatten()) {
            art.data = Some(data);
        }
    }
    let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    // 100나노초 단위를 밀리초로 바꾼다. Windows 시각은 1601년부터 센다.
    let (start, end) = (time.StartTime()?.Duration / 10_000, time.EndTime()?.Duration / 10_000);
    let (at, updated) = (now(), time.LastUpdatedTime()?.UniversalTime / 10_000 - 11_644_473_600_000);
    let duration = (end - start).max(0);
    let mut position = time.Position()?.Duration / 10_000 - start;
    let rate = info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0);
    if playing && updated > 0 {
        position += ((at - updated).max(0) as f64 * rate) as i64;
    }
    let position = if duration > 0 { position.clamp(0, duration) } else { 0 };
    let (video, soundcloud) = match browser::site(&title) {
        Some(browser::Site::YouTube(id)) => (Some(id), false),
        site => (None, site.is_some()),
    };
    let controls = info.Controls()?;
    let window = apps::window_of(|w, exe| w == id || plays(&id, exe));
    // 창 제목은 재생 정보보다 늦게 바뀌고 다른 탭을 보고 있을 수도 있어, 찾을 때까지 3초마다 본다.
    if let Some((_, exe)) = window.as_ref().filter(|_| art.looked.is_none_or(|t| t.elapsed() >= Duration::from_secs(3))) {
        art.looked = Some(Instant::now());
        browser::look(exe, &title, || { POKE.get().map(|p| p.send(())); });
    }
    let (app, icon) = window.map(|(_, exe)| apps::describe_exe(&exe)).unwrap_or_else(|| (short(&id).to_owned(), None));
    Ok(Media {
        app,
        icon,
        title: if title.trim().is_empty() { "제목 없음".into() } else { title },
        artist,
        album,
        art: art.data.clone(),
        playing,
        position,
        rate,
        video,
        soundcloud,
        at,
        duration,
        prev: controls.IsPreviousEnabled()?,
        next: controls.IsNextEnabled()?,
        seek: duration > 0 && controls.IsPlaybackPositionEnabled()?,
        looping: info.AutoRepeatMode().and_then(|m| m.Value()).is_ok_and(|m| m == windows::Media::MediaPlaybackAutoRepeatMode::Track),
        id,
    })
}

/// 음악은 줄곧 커서 크기를 그대로 쓰면 막대가 거의 서 있다. 요즘 범위 안에서의 높낮이로 바꾼다.
#[derive(Default)]
struct Beat {
    low: f32,
    high: f32,
}
impl Beat {
    fn next(&mut self, peak: f32) -> f32 {
        if peak < 0.002 {
            return 0.0;
        }
        self.high = peak.max(self.high * 0.99);
        self.low = peak.min(self.low + (self.high - self.low) * 0.02);
        let v = (peak - self.low) / (self.high - self.low).max(self.high * 0.15);
        (v.clamp(0.0, 1.0) * 50.0).round() / 50.0
    }
}

/// 재생하는 앱의 소리만 잰다. 앱을 짝짓지 못하면 통화 앱을 뺀 나머지를 잰다.
fn meters(id: &str) -> Vec<IAudioMeterInformation> {
    let all = call::active(eRender).unwrap_or_default();
    let matched = all.iter().any(|(exe, _)| plays(id, exe));
    all.into_iter().filter(|(exe, _)| if matched { plays(id, exe) } else { !call::is_call_app(exe) }).map(|(_, m)| m).collect()
}

fn publish(app: &AppHandle, next: Option<Media>) {
    let mut slot = CURRENT.lock().unwrap();
    let same = match (&*slot, &next) {
        (Some(a), Some(b)) => a.same(b),
        (None, None) => true,
        _ => false,
    };
    if !same {
        let _ = app.emit("media", &next);
        *slot = next;
    }
}

pub fn watch(app: AppHandle) {
    let (tx, rx) = channel();
    let _ = POKE.set(tx);
    std::thread::spawn(move || {
        system::com();
        let Ok(manager) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|m| m.get()) else { return };
        let long_ago = Instant::now() - Duration::from_secs(60);
        let (mut art, mut beat, mut sound): (Art, Beat, Vec<IAudioMeterInformation>) = Default::default();
        let (mut checked, mut listened) = (long_ago, long_ago);
        // 마지막으로 재생하던 때. 한 번도 재생하지 않았으면 멈춘 채 남은 기록이므로 보여 주지 않는다.
        let mut played: Option<Instant> = None;
        let mut before: Option<String> = None;
        loop {
            if checked.elapsed() >= Duration::from_secs(1) {
                checked = Instant::now();
                let found = choose(&manager, before.as_deref()).and_then(|s| read(&s, &mut art).ok());
                if found.as_ref().is_some_and(|m| m.playing) {
                    played = Some(Instant::now());
                }
                let shown = found.filter(|_| played.is_some_and(|t| t.elapsed() < KEEP_PAUSED));
                let id = shown.as_ref().map(|m| m.id.clone());
                if id != before {
                    (before, listened) = (id, long_ago);
                }
                publish(&app, shown);
            }
            let playing = CURRENT.lock().unwrap().as_ref().filter(|m| m.playing).map(|m| m.id.clone());
            if let Some(id) = &playing {
                if listened.elapsed() >= Duration::from_secs(2) {
                    (sound, listened) = (meters(id), Instant::now());
                }
                let peak = sound.iter().filter_map(|m| unsafe { m.GetPeakValue() }.ok()).fold(0.0, f32::max);
                let _ = app.emit("media-level", beat.next(peak));
            }
            match rx.recv_timeout(Duration::from_millis(if playing.is_some() { 50 } else { 1000 })) {
                Ok(()) => checked = long_ago,
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
        }
    });
}

/// "toggle", "next", "prev", "open" 또는 "seek:밀리초"
pub fn control(name: &str) -> std::result::Result<(), String> {
    let id = current().ok_or("재생 중인 음악이 없습니다.")?.id;
    if name == "open" {
        if let Some((window, _)) = apps::window_of(|w, exe| w == id || plays(&id, exe)) {
            apps::switch_to(window);
        }
        return Ok(());
    }
    let run = || -> Result<bool> {
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?;
        let Some(s) = manager.GetSessions()?.into_iter().find(|s| s.SourceAppUserModelId().is_ok_and(|i| i == id.as_str())) else { return Ok(false) };
        match name {
            "toggle" => s.TryTogglePlayPauseAsync()?.get(),
            "next" => s.TrySkipNextAsync()?.get(),
            "prev" => s.TrySkipPreviousAsync()?.get(),
            _ => match name.strip_prefix("seek:").and_then(|v| v.parse::<i64>().ok()) {
                Some(ms) => s.TryChangePlaybackPositionAsync(s.GetTimelineProperties()?.StartTime()?.Duration + ms.max(0) * 10_000)?.get(),
                None => Ok(false),
            },
        }
    };
    let done = run().map_err(|e| e.message())?;
    // 앱이 상태를 바꿀 틈을 준다.
    std::thread::sleep(Duration::from_millis(120));
    if let Some(poke) = POKE.get() {
        let _ = poke.send(());
    }
    done.then_some(()).ok_or_else(|| "재생 앱이 요청을 받아들이지 않았습니다.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_ids_match_their_programs() {
        assert!(plays("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", r"C:\x\Spotify.exe"));
        assert!(plays("MSEdge", r"C:\x\msedge.exe") && plays("clau.exe", r"C:\x\Clau.exe"));
        assert!(!plays("MSEdge", r"C:\x\Discord.exe"));
    }
    #[test]
    fn only_jumps_count_as_changes() {
        let m = Media { id: "a".into(), app: "a".into(), icon: None, title: "t".into(), artist: String::new(), album: String::new(), art: None, playing: true, position: 1000, rate: 1., video: None, soundcloud: false, at: 50_000, duration: 9000, prev: true, next: true, seek: true, looping: false };
        assert!(m.same(&Media { position: 3000, at: 52_000, ..m.clone() }));
        assert!(!m.same(&Media { position: 2700, at: 52_000, ..m.clone() }), "0.3초만 밀려도 가사가 늦는다");
        assert!(!m.same(&Media { position: 6000, at: 52_000, ..m.clone() }));
        assert!(!m.same(&Media { playing: false, ..m.clone() }));
        let stuck = Media { rate: 0., ..m.clone() };
        assert!(stuck.same(&Media { at: 90_000, ..stuck.clone() }), "불러오느라 멈춘 영상은 흐르지 않는다");
        let paused = Media { playing: false, ..m };
        assert!(paused.same(&Media { at: 90_000, ..paused.clone() }));
    }
    #[test]
    fn late_covers_are_still_read() {
        assert!(Art { tries: 500, ..Default::default() }.unsure());
        assert!(Art { tries: 5, data: Some("앞 곡의 사진".into()), ..Default::default() }.unsure());
        assert!(!Art { tries: 30, data: Some(String::new()), ..Default::default() }.unsure());
    }
    #[test]
    fn beat_moves_even_when_music_is_loud() {
        let mut b = Beat::default();
        let v: Vec<f32> = (0..200).map(|i| b.next(if i % 4 == 0 { 0.95 } else { 0.7 })).collect();
        assert!(v[196] > 0.9 && v[197] < 0.2, "{} {}", v[196], v[197]);
        assert_eq!(b.next(0.0), 0.0);
    }
    /// 읽기만 하고 재생은 건드리지 않는다. 제목은 길이만 적는다.
    #[test]
    #[ignore = "이 컴퓨터의 재생 정보를 읽는다"]
    fn real_media() {
        system::com();
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().unwrap().get().unwrap();
        for s in manager.GetSessions().unwrap() {
            let started = Instant::now();
            let m = read(&s, &mut Art::default()).unwrap();
            println!("앱 {} 아이콘 {} 제목 {}자 그림 {:?} 재생 {} {}/{} 이동 {} 걸린 시간 {:?}", m.app, m.icon.is_some(), m.title.chars().count(), m.art.map(|a| a.len()), m.playing, m.position, m.duration, m.seek, started.elapsed());
        }
    }
}
