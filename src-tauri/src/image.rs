//! 셸 아이콘·배경 이미지·창 내용을 픽셀로 읽는다.
use base64::Engine;
use windows::core::{Result, HSTRING, PWSTR};
use windows::Win32::Foundation::{E_FAIL, HWND, RECT, SIZE};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Pixels {
    pub width: usize,
    pub height: usize,
    /// BGRA, 위에서 아래로
    pub bgra: Vec<u8>,
}

pub fn load(path: &str, size: i32, flags: SIIGBF) -> Result<Pixels> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let bitmap = item.GetImage(SIZE { cx: size, cy: size }, flags)?;
        let pixels = read(bitmap);
        let _ = DeleteObject(bitmap.into());
        if pixels.bgra.is_empty() {
            return Err(E_FAIL.into());
        }
        Ok(pixels)
    }
}

fn read(bitmap: HBITMAP) -> Pixels {
    unsafe {
        let mut info = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut _));
        let (w, h) = (info.bmWidth, info.bmHeight.abs());
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        GetDIBits(dc, bitmap, 0, h as u32, Some(bgra.as_mut_ptr() as *mut _), &mut header, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        Pixels { width: w as usize, height: h as usize, bgra }
    }
}

/// 인터넷 바로가기(Steam 게임 등)의 아이콘은 단일 스레드 아파트에서만 나오고, 다른 스레드에서는 빈 문서 그림이 온다.
pub fn icon(path: &str) -> Option<String> {
    let read = || unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok().ok()?;
        let pixels = load(path, 64, SIIGBF_ICONONLY);
        CoUninitialize();
        Some(data_url(&to_png(pixels.ok()?)?))
    };
    std::thread::scope(|s| s.spawn(read).join().ok().flatten())
}

pub fn thumbnail_png(path: &str, size: i32) -> Option<Vec<u8>> {
    to_png(load(path, size, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK).ok()?)
}

pub fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png))
}

fn to_png(mut p: Pixels) -> Option<Vec<u8>> {
    // 투명도가 없는 사진은 알파가 모두 0으로 온다.
    if p.bgra.chunks_exact(4).all(|c| c[3] == 0) {
        p.bgra.chunks_exact_mut(4).for_each(|c| c[3] = 255);
    }
    let mut rgba = Vec::with_capacity(p.bgra.len());
    for c in p.bgra.chunks_exact(4) {
        let a = c[3] as u32;
        // 셸 비트맵은 알파가 미리 곱해져 있다.
        let un = |v: u8| if a == 0 { 0 } else { (v as u32 * 255 / a).min(255) as u8 };
        rgba.extend([un(c[2]), un(c[1]), un(c[0]), c[3]]);
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, p.width as u32, p.height as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().ok()?.write_image_data(&rgba).ok()?;
    Some(out)
}

/// 창 내용을 줄여 담은 PNG data URL. 내용을 얻을 수 없는 창이면 None.
pub fn window(hwnd: HWND, max_w: i32, max_h: i32) -> Option<String> {
    unsafe {
        if IsHungAppWindow(hwnd).as_bool() {
            return None;
        }
        let (mut full, mut frame) = (RECT::default(), RECT::default());
        GetWindowRect(hwnd, &mut full).ok()?;
        // 보이지 않는 크기 조절 테두리를 잘라낸다.
        let got = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut frame as *mut _ as *mut _,
            size_of::<RECT>() as u32,
        );
        if got.is_err() {
            frame = full;
        }
        let (fw, fh) = (full.right - full.left, full.bottom - full.top);
        let (w, h) = (frame.right - frame.left, frame.bottom - frame.top);
        if w <= 0 || h <= 0 || fw <= 0 || fh <= 0 {
            return None;
        }
        let scale = (max_w as f32 / w as f32).min(max_h as f32 / h as f32).min(1.0);
        let (tw, th) = (((w as f32 * scale) as i32).max(1), ((h as f32 * scale) as i32).max(1));
        let screen = GetDC(None);
        let (big_dc, small_dc) = (CreateCompatibleDC(Some(screen)), CreateCompatibleDC(Some(screen)));
        let (big, small) = (CreateCompatibleBitmap(screen, fw, fh), CreateCompatibleBitmap(screen, tw, th));
        let (old_big, old_small) = (SelectObject(big_dc, big.into()), SelectObject(small_dc, small.into()));
        // 2 = PW_RENDERFULLCONTENT: 가려진 창과 GPU로 그린 창도 담는다.
        let drawn = PrintWindow(hwnd, big_dc, PRINT_WINDOW_FLAGS(2)).as_bool();
        SetStretchBltMode(small_dc, HALFTONE);
        let (x, y) = (frame.left - full.left, frame.top - full.top);
        let _ = StretchBlt(small_dc, 0, 0, tw, th, Some(big_dc), x, y, w, h, SRCCOPY);
        SelectObject(big_dc, old_big);
        SelectObject(small_dc, old_small);
        let mut p = read(small);
        let _ = DeleteObject(big.into());
        let _ = DeleteObject(small.into());
        let _ = DeleteDC(big_dc);
        let _ = DeleteDC(small_dc);
        ReleaseDC(None, screen);
        // 화면 비트맵의 알파는 의미가 없고, 한 가지 색뿐이면 캡처가 막힌 창이다.
        p.bgra.chunks_exact_mut(4).for_each(|c| c[3] = 255);
        let blank = p.bgra.chunks_exact(4).all(|c| c == &p.bgra[..4]);
        if !drawn || blank {
            return None;
        }
        Some(data_url(&to_png(p)?))
    }
}

/// 다른 앱의 아이콘 핸들을 PNG data URL로 바꾼다.
pub fn from_icon(icon: HICON) -> Option<String> {
    const SIZE: i32 = 32;
    let render = |white: bool| unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, SIZE, SIZE);
        let old = SelectObject(dc, bitmap.into());
        let brush = GetStockObject(if white { WHITE_BRUSH } else { BLACK_BRUSH });
        FillRect(dc, &RECT { left: 0, top: 0, right: SIZE, bottom: SIZE }, HBRUSH(brush.0));
        let ok = DrawIconEx(dc, 0, 0, icon, SIZE, SIZE, 0, None, DI_NORMAL).is_ok();
        SelectObject(dc, old);
        let pixels = read(bitmap);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        ok.then_some(pixels)
    };
    let (mut black, white) = (render(false)?, render(true)?);
    alpha_from_backgrounds(&mut black.bgra, &white.bgra);
    if black.bgra.chunks_exact(4).all(|c| c[3] == 0) {
        return None;
    }
    Some(data_url(&to_png(black)?))
}

/// 검은 바탕과 흰 바탕에 그린 결과의 차이로 투명도를 구한다. 투명도가 없는 옛 아이콘에도 통한다.
fn alpha_from_backgrounds(black: &mut [u8], white: &[u8]) {
    for (b, w) in black.chunks_exact_mut(4).zip(white.chunks_exact(4)) {
        b[3] = 255 - w[1].saturating_sub(b[1]);
    }
}

pub fn wallpaper_path() -> String {
    let mut buf = [0u16; 1024];
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            buf.len() as u32,
            Some(buf.as_mut_ptr() as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        PWSTR(buf.as_mut_ptr()).to_string().unwrap_or_default()
    }
}

/// 바가 놓이는 쪽 가장자리의 색을 왼쪽부터 `count`칸으로 평균 낸다.
pub fn edge_colors(p: &Pixels, count: usize, top: bool) -> Vec<[u8; 3]> {
    let band = (p.height / 8).max(1).min(p.height);
    let rows = if top { 0..band } else { p.height - band..p.height };
    (0..count)
        .map(|i| {
            let (x0, x1) = (i * p.width / count, ((i + 1) * p.width / count).max(i * p.width / count + 1));
            let (mut sum, mut n) = ([0u64; 3], 0u64);
            for y in rows.clone() {
                for x in x0..x1.min(p.width) {
                    let o = (y * p.width + x) * 4;
                    for (s, v) in sum.iter_mut().zip([p.bgra[o + 2], p.bgra[o + 1], p.bgra[o]]) {
                        *s += v as u64;
                    }
                    n += 1;
                }
            }
            sum.map(|s| (s / n.max(1)) as u8)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 인터넷 바로가기가 정한 아이콘이 나오는지 본다. 빈 문서 그림이면 다른 주소의 것과 똑같다.
    #[test]
    fn internet_shortcut_shows_its_own_icon() {
        // 앱이 쓰는 스레드처럼 다중 스레드 아파트에서 부른다.
        unsafe { let _ = CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED); }
        let make = |name: &str, index: i32| {
            let path = std::env::temp_dir().join(format!("renewdesk-{}-{name}.url", std::process::id()));
            let shell = std::path::Path::new(&std::env::var("SystemRoot").unwrap()).join(r"System32\shell32.dll");
            std::fs::write(&path, format!("[InternetShortcut]\r\nURL=steam://rungameid/{index}\r\nIconFile={}\r\nIconIndex={index}\r\n", shell.display())).unwrap();
            let found = icon(&path.to_string_lossy());
            let _ = std::fs::remove_file(&path);
            found.unwrap()
        };
        assert_ne!(make("a", 3), make("b", 15));
    }
    #[test]
    fn alpha_comes_from_background_difference() {
        // 불투명 회색, 완전 투명
        let mut black = vec![90, 90, 90, 0, 0, 0, 0, 0];
        alpha_from_backgrounds(&mut black, &[90, 90, 90, 0, 255, 255, 255, 0]);
        assert_eq!((black[3], black[7]), (255, 0));
    }
    #[test]
    fn edge_colors_split_left_to_right_and_pick_edge() {
        // 2x8: 윗줄은 검정, 마지막 줄만 왼쪽 빨강·오른쪽 파랑
        let mut bgra = vec![0u8; 2 * 8 * 4];
        bgra[56..64].copy_from_slice(&[0, 0, 255, 255, 255, 0, 0, 255]);
        let p = Pixels { width: 2, height: 8, bgra };
        assert_eq!(edge_colors(&p, 2, false), vec![[255, 0, 0], [0, 0, 255]]);
        assert_eq!(edge_colors(&p, 2, true), vec![[0, 0, 0], [0, 0, 0]]);
    }
}
