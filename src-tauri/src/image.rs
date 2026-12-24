//! 셸 아이콘·배경 이미지를 픽셀로 읽는다.
use base64::Engine;
use windows::core::{Result, HSTRING, PWSTR};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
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
        let _ = DeleteObject(bitmap.into());
        Ok(Pixels { width: w as usize, height: h as usize, bgra })
    }
}

pub fn icon(path: &str) -> Option<String> {
    Some(data_url(&to_png(load(path, 64, SIIGBF_ICONONLY).ok()?)?))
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
    let band = (p.height / 8).max(1);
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
