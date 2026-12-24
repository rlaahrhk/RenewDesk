//! 프로필 사진: 직접 고른 사진이 있으면 그것을, 없으면 Windows 계정 사진을 쓴다.
use crate::{apps, image, settings};
use std::{fs, path::PathBuf};
use windows::core::{w, Result, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, ERROR_CANCELLED, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows_registry::LOCAL_MACHINE;

const SIZE: i32 = 128;

fn custom_file() -> PathBuf {
    settings::dir().join("avatar.png")
}

fn user_sid() -> Result<String> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        // TOKEN_USER 뒤에 SID가 붙으므로 정렬을 맞춘 넉넉한 버퍼를 쓴다.
        let mut buf = [0u64; 32];
        let mut len = 0;
        let read =
            GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr() as *mut _), size_of_val(&buf) as u32, &mut len);
        let _ = CloseHandle(token);
        read?;
        let mut text = PWSTR::null();
        ConvertSidToStringSidW((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid, &mut text)?;
        let sid = text.to_string().unwrap_or_default();
        LocalFree(Some(HLOCAL(text.0 as *mut _)));
        Ok(sid)
    }
}

fn windows_picture() -> Option<String> {
    let sid = user_sid().ok()?;
    let key = LOCAL_MACHINE
        .open(format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AccountPicture\Users\{sid}"))
        .ok()?;
    ["Image192", "Image208", "Image240", "Image448", "Image96"]
        .iter()
        .filter_map(|name| key.get_string(name).ok())
        .find(|path| fs::metadata(path).is_ok())
}

pub fn is_custom() -> bool {
    custom_file().exists()
}

/// 보여줄 사진. 둘 다 없으면 None이고 화면이 기본 캐릭터를 그린다.
pub fn current() -> Option<String> {
    let custom = fs::read(custom_file()).ok().map(|png| image::data_url(&png));
    custom.or_else(|| Some(image::data_url(&image::thumbnail_png(&windows_picture()?, SIZE)?)))
}

pub fn reset() -> std::result::Result<(), String> {
    match fs::remove_file(custom_file()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

fn choose_file() -> Result<String> {
    unsafe {
        // 파일 선택 창은 STA 스레드에서만 안정적으로 동작한다.
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let run = || {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetTitle(w!("프로필 사진 선택"))?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: w!("이미지"),
                pszSpec: w!("*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp"),
            }])?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)?;
            apps::claim_foreground();
            dialog.Show(None)?;
            let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = HSTRING::from_wide(raw.as_wide()).to_string();
            CoTaskMemFree(Some(raw.0 as *const _));
            Ok(path)
        };
        let result = run();
        CoUninitialize();
        result
    }
}

/// 사진을 골라 작은 사본으로 저장한다. 원본을 옮기거나 지워도 유지된다. 취소하면 그대로 둔다.
pub fn pick() -> std::result::Result<(), String> {
    let chosen = std::thread::spawn(choose_file).join().map_err(|_| "파일 선택 창을 열지 못했습니다.")?;
    let path = match chosen {
        Ok(path) => path,
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(()),
        Err(e) => return Err(e.message()),
    };
    save(&path)
}

fn save(path: &str) -> std::result::Result<(), String> {
    let png = image::thumbnail_png(path, SIZE).ok_or("이 사진을 읽지 못했습니다. 다른 파일을 골라 주세요.")?;
    fs::write(custom_file(), png).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sid_looks_like_a_user_sid() {
        assert!(user_sid().unwrap().starts_with("S-1-"));
    }
    #[test]
    fn thumbnail_reads_images_and_rejects_other_files() {
        crate::system::com();
        let root = env!("CARGO_MANIFEST_DIR");
        let png = image::thumbnail_png(&format!(r"{root}\icons\icon.ico"), SIZE);
        assert!(png.is_some_and(|p| p.starts_with(b"\x89PNG")));
        assert!(image::thumbnail_png(&format!(r"{root}\없는파일.png"), SIZE).is_none());
    }
}
