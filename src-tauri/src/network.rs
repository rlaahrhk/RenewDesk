//! 퀵패널의 네트워크 화면: 연결 상태, Wi-Fi 목록과 연결.
use serde::Serialize;
use windows::core::{Result, HSTRING};
use windows::Devices::WiFi::*;
use windows::Networking::Connectivity::*;
use windows::Networking::HostNameType;
use windows::Security::Credentials::PasswordCredential;

type Answer<T> = std::result::Result<T, String>;

#[derive(Serialize, Debug, Default)]
pub struct Network {
    name: Option<String>,
    wifi: bool,
    internet: bool,
    address: Option<String>,
    mbps: Option<u64>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Wifi {
    ssid: String,
    /// 0~4칸
    bars: u8,
    secured: bool,
    known: bool,
    connected: bool,
}

fn ssid_of(p: &ConnectionProfile) -> Option<String> {
    p.WlanConnectionProfileDetails().ok()?.GetConnectedSsid().ok().map(|s| s.to_string())
}

pub fn get() -> Network {
    let Ok(p) = NetworkInformation::GetInternetConnectionProfile() else { return Network::default() };
    let adapter = p.NetworkAdapter().ok();
    let id = adapter.as_ref().and_then(|a| a.NetworkAdapterId().ok());
    let address = NetworkInformation::GetHostNames().ok().and_then(|all| {
        all.into_iter()
            .filter(|h| h.Type().is_ok_and(|t| t == HostNameType::Ipv4))
            .find(|h| h.IPInformation().and_then(|i| i.NetworkAdapter()).and_then(|a| a.NetworkAdapterId()).ok() == id)
            .and_then(|h| h.CanonicalName().ok())
    });
    Network {
        name: p.ProfileName().ok().map(|n| n.to_string()),
        wifi: p.IsWlanConnectionProfile().unwrap_or(false),
        internet: p.GetNetworkConnectivityLevel().is_ok_and(|l| l == NetworkConnectivityLevel::InternetAccess),
        address: address.map(|a| a.to_string()),
        mbps: adapter.and_then(|a| a.OutboundMaxBitsPerSecond().ok()).map(|b| b / 1_000_000),
    }
}

fn adapter() -> Answer<WiFiAdapter> {
    let all = WiFiAdapter::FindAllAdaptersAsync().and_then(|op| op.get()).map_err(|e| e.message())?;
    all.into_iter().next().ok_or_else(|| "Wi-Fi 장치를 찾지 못했습니다.".into())
}

/// 이름이 같은 공유기는 신호가 가장 센 것만 남긴다.
fn tidy(mut list: Vec<Wifi>) -> Vec<Wifi> {
    list.sort_by_key(|w| (!w.connected, !w.known, std::cmp::Reverse(w.bars), w.ssid.clone()));
    let mut seen = std::collections::HashSet::new();
    list.retain(|w| !w.ssid.is_empty() && seen.insert(w.ssid.clone()));
    list
}

pub fn wifi(scan: bool) -> Answer<Vec<Wifi>> {
    let allowed = WiFiAdapter::RequestAccessAsync().and_then(|op| op.get()).is_ok_and(|s| s == WiFiAccessStatus::Allowed);
    if !allowed {
        return Err("Wi-Fi 목록을 보려면 Windows 설정의 위치 권한에서 데스크톱 앱을 허용해 주세요.".into());
    }
    let adapter = adapter()?;
    if scan {
        let _ = adapter.ScanAsync().and_then(|op| op.get());
    }
    let profiles: Vec<ConnectionProfile> = NetworkInformation::GetConnectionProfiles().map(|p| p.into_iter().collect()).unwrap_or_default();
    let known: Vec<String> = profiles.iter().filter(|p| p.IsWlanConnectionProfile().unwrap_or(false)).filter_map(|p| p.ProfileName().ok()).map(|n| n.to_string()).collect();
    let current = NetworkInformation::GetInternetConnectionProfile().ok().and_then(|p| ssid_of(&p));
    let read = |n: WiFiAvailableNetwork| -> Result<Wifi> {
        let ssid = n.Ssid()?.to_string();
        let open = n.SecuritySettings()?.NetworkAuthenticationType()? == NetworkAuthenticationType::Open80211;
        Ok(Wifi { bars: n.SignalBars()?, secured: !open, known: known.contains(&ssid), connected: current.as_ref() == Some(&ssid), ssid })
    };
    let all = adapter.NetworkReport().and_then(|r| r.AvailableNetworks()).map_err(|e| e.message())?;
    Ok(tidy(all.into_iter().filter_map(|n| read(n).ok()).collect()))
}

pub fn connect(ssid: &str, password: &str) -> Answer<()> {
    let adapter = adapter()?;
    let all = adapter.NetworkReport().and_then(|r| r.AvailableNetworks()).map_err(|e| e.message())?;
    let network = all
        .into_iter()
        .filter(|n| n.Ssid().is_ok_and(|s| s == ssid))
        .max_by_key(|n| n.SignalBars().unwrap_or(0))
        .ok_or("이 Wi-Fi가 더 이상 보이지 않습니다.")?;
    let run = || -> Result<WiFiConnectionStatus> {
        let keep = WiFiReconnectionKind::Automatic;
        if password.is_empty() {
            return adapter.ConnectAsync(&network, keep)?.get()?.ConnectionStatus();
        }
        let secret = PasswordCredential::new()?;
        secret.SetPassword(&HSTRING::from(password))?;
        adapter.ConnectWithPasswordCredentialAsync(&network, keep, &secret)?.get()?.ConnectionStatus()
    };
    match run().map_err(|e| e.message())? {
        WiFiConnectionStatus::Success => Ok(()),
        WiFiConnectionStatus::InvalidCredential => Err("비밀번호가 맞지 않습니다.".into()),
        WiFiConnectionStatus::Timeout => Err("시간이 지나 연결하지 못했습니다.".into()),
        WiFiConnectionStatus::NetworkNotAvailable => Err("이 Wi-Fi가 더 이상 보이지 않습니다.".into()),
        _ => Err("연결하지 못했습니다.".into()),
    }
}

pub fn disconnect() -> Answer<()> {
    adapter()?.Disconnect().map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_name_keeps_strongest_and_connected_first() {
        let w = |ssid: &str, bars, connected| Wifi { ssid: ssid.into(), bars, secured: true, known: false, connected };
        let list = tidy(vec![w("a", 1, false), w("a", 4, false), w("", 4, false), w("b", 2, true)]);
        assert_eq!(list, [w("b", 2, true), w("a", 4, false)]);
    }
    #[test]
    #[ignore = "이 컴퓨터의 네트워크를 읽는다"]
    fn real_network() {
        crate::system::com();
        println!("{:?}\n{:?}", get(), wifi(false));
    }
}
