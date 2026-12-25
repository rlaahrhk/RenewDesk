//! Releases에 이 파일에 든 것보다 새 버전이 있으면 받아 온다. 앱의 자동 업데이트와 같은 주소와 서명 키를 쓴다.
use crate::install::{newer, VERSION};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

static FOUND: Mutex<Option<Update>> = Mutex::new(None);

pub fn found() -> Option<Update> {
    FOUND.lock().unwrap().clone()
}

async fn look<R: Runtime>(app: &AppHandle<R>, than: &'static str) -> Result<Option<Update>, Error> {
    app.updater_builder()
        .target("windows-x86_64")
        .version_comparator(move |_, remote| newer(&remote.version.to_string(), than))
        .timeout(Duration::from_secs(8))
        // 받다가 끊기면 이만큼 기다린 뒤 그만둔다.
        .configure_client(|client| client.read_timeout(Duration::from_secs(20)))
        .build()?
        .check()
        .await
}

/// 받을 새 버전. 이 파일이 최신이면 None.
pub async fn check(app: &AppHandle) -> Result<Option<String>, Error> {
    let update = look(app, VERSION).await?;
    let version = update.as_ref().map(|u| u.version.clone());
    *FOUND.lock().unwrap() = update;
    Ok(version)
}

/// 서명까지 확인한 설치 파일. progress에는 받은 비율(%)을 바뀔 때마다 알린다.
pub async fn download(mut update: Update, progress: impl Fn(u64)) -> Result<Vec<u8>, Error> {
    // 느린 인터넷에서도 받을 수 있게 확인할 때보다 넉넉히 둔다.
    update.timeout = Some(Duration::from_secs(15 * 60));
    let (mut got, mut last) = (0, 0);
    update
        .download(
            |size, total| {
                got += size as u64;
                let percent = total.filter(|t| *t > 0).map_or(0, |t| (got * 100 / t).min(100));
                if percent != last {
                    last = percent;
                    progress(percent);
                }
            },
            || {},
        )
        .await
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 실제 배포 파일을 받아 서명을 확인한다. 설치하지는 않는다.
    #[test]
    #[ignore = "인터넷에서 배포 파일을 받는다"]
    fn real_release_is_verified() {
        let app = tauri::test::mock_builder().plugin(tauri_plugin_updater::Builder::new().build()).build(tauri::generate_context!()).unwrap();
        tauri::async_runtime::block_on(async {
            assert!(look(app.handle(), "999.0.0").await.unwrap().is_none());
            let update = look(app.handle(), "0.0.1").await.unwrap().unwrap();
            let seen = Mutex::new(Vec::new());
            let bytes = download(update.clone(), |p| seen.lock().unwrap().push(p)).await.unwrap();
            assert!(bytes.starts_with(b"MZ"));
            assert_eq!(seen.lock().unwrap().last(), Some(&100));
            // 한 바이트라도 바뀌면 거절한다.
            let mut broken = bytes;
            broken[1000] ^= 1;
            assert!(update.verify(&broken).is_err());
        });
    }
}
