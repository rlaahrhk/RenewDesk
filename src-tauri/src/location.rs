//! 이 컴퓨터의 위치. Windows 위치 서비스에만 묻고, 화면에서 동네를 고르는 데만 쓴다.
use serde::Serialize;
use windows::core::Result;
use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};
use windows::Foundation::TimeSpan;

#[derive(Serialize, Debug)]
pub struct Spot {
    lat: f64,
    lon: f64,
    /// 오차 반지름(m)
    accuracy: f64,
}

const SECOND: i64 = 10_000_000;

/// 꺼져 있으면 `off`, 켜져 있지만 찾지 못하면 `lost`.
pub fn find() -> std::result::Result<Spot, &'static str> {
    let allowed = Geolocator::RequestAccessAsync().and_then(|a| a.get()).map_err(|_| "lost")?;
    if allowed != GeolocationAccessStatus::Allowed {
        return Err("off");
    }
    let read = || -> Result<Spot> {
        let time = |s: i64| TimeSpan { Duration: s * SECOND };
        // 10분 안에 알아낸 위치가 있으면 다시 찾지 않는다.
        let c = Geolocator::new()?.GetGeopositionAsyncWithAgeAndTimeout(time(600), time(20))?.get()?.Coordinate()?;
        let p = c.Point()?.Position()?;
        Ok(Spot { lat: p.Latitude, lon: p.Longitude, accuracy: c.Accuracy()? })
    };
    read().map_err(|_| "lost")
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 좌표는 찍지 않는다.
    #[test]
    #[ignore = "이 컴퓨터의 위치를 읽는다"]
    fn real_location() {
        crate::system::com();
        let start = std::time::Instant::now();
        match find() {
            Ok(s) => println!("찾음, 우리나라 {}, 오차 {}m, {:?}", (33.0..39.0).contains(&s.lat) && (124.0..132.0).contains(&s.lon), s.accuracy.round(), start.elapsed()),
            Err(e) => println!("못 찾음 {e} {:?}", start.elapsed()),
        }
    }
}
