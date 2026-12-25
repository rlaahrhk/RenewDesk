//! Windows에서 고른 강조색. 앱과 설치 창이 함께 쓴다.
use serde::Serialize;
use windows_registry::CURRENT_USER;

/// Windows 강조색. `color`는 설정한 색, `light`는 검은 바탕 위 표시용 밝은 단계.
#[derive(Clone, Serialize, PartialEq, Debug)]
pub struct Accent {
    color: [u8; 3],
    light: [u8; 3],
}

/// 팔레트는 RGBA 8칸이며 밝은 단계 3개 다음에 설정한 색이 온다.
fn parse_palette(p: &[u8]) -> Option<Accent> {
    let at = |i: usize| p.get(i * 4..i * 4 + 3)?.try_into().ok();
    Some(Accent { color: at(3)?, light: at(1)? })
}

pub fn accent() -> Option<Accent> {
    let key = CURRENT_USER.open(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent").ok()?;
    parse_palette(&key.get_value("AccentPalette").ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palette_reads_fourth_and_second_colors() {
        let p: Vec<u8> = (0..32).collect();
        assert_eq!(parse_palette(&p), Some(Accent { color: [12, 13, 14], light: [4, 5, 6] }));
        assert_eq!(parse_palette(&p[..8]), None);
    }
}
