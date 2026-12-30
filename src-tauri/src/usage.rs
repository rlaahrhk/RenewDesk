//! CPU·GPU·메모리·디스크 사용률과 프로그램별 순위.
use crate::{apps, settings, sound};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::Storage::FileSystem::{CreateFileW, GetDiskFreeSpaceExW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::Ioctl::{PropertyStandardQuery, StorageDeviceSeekPenaltyProperty, DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_PROPERTY_QUERY};
use windows::Win32::System::Performance::*;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::System::IO::DeviceIoControl;

const EVERY: Duration = Duration::from_secs(2);
/// 항목마다 보일 프로그램 수
const SHOW: usize = 5;

/* ---------- 전체 사용률 ---------- */

fn times() -> (u64, u64) {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    let _ = unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) };
    let n = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    // 커널 시간에는 유휴 시간이 들어 있다.
    (n(idle), n(kernel) + n(user))
}

fn cpu_percent(before: (u64, u64), after: (u64, u64)) -> u32 {
    let (idle, total) = (after.0.saturating_sub(before.0), after.1.saturating_sub(before.1));
    if total == 0 { 0 } else { (100 * total.saturating_sub(idle) / total) as u32 }
}

fn memory() -> MEMORYSTATUSEX {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut m) };
    m
}

/// Windows가 있는 드라이브. "C:"
fn drive() -> String {
    std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())
}

/// Windows 드라이브가 SSD인지. 알아내지 못하면 false.
fn ssd() -> bool {
    static SSD: OnceLock<bool> = OnceLock::new();
    *SSD.get_or_init(|| unsafe {
        let path = HSTRING::from(format!(r"\\.\{}", drive()));
        let Ok(disk) = CreateFileW(&path, 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) else { return false };
        let ask = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceSeekPenaltyProperty, QueryType: PropertyStandardQuery, ..Default::default() };
        let (mut found, mut size) = (DEVICE_SEEK_PENALTY_DESCRIPTOR::default(), 0);
        let ok = DeviceIoControl(
            disk, IOCTL_STORAGE_QUERY_PROPERTY, Some(&ask as *const _ as *const _), size_of_val(&ask) as u32,
            Some(&mut found as *mut _ as *mut _), size_of_val(&found) as u32, Some(&mut size), None,
        );
        let _ = CloseHandle(disk);
        ok.is_ok() && !found.IncursSeekPenalty
    })
}

/* ---------- GPU와 디스크(성능 카운터) ---------- */

struct Counters {
    query: PDH_HQUERY,
    gpu: Option<PDH_HCOUNTER>,
    disk: Option<PDH_HCOUNTER>,
}

impl Counters {
    fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != 0 {
            return None;
        }
        let add = |path| {
            let mut counter = PDH_HCOUNTER::default();
            (unsafe { PdhAddEnglishCounterW(query, path, 0, &mut counter) } == 0).then_some(counter)
        };
        Some(Counters { query, gpu: add(w!(r"\GPU Engine(*)\Utilization Percentage")), disk: add(w!(r"\PhysicalDisk(*)\% Idle Time")) })
    }

    /// 두 번째 읽기부터 값이 나온다.
    fn collect(&self) {
        unsafe { PdhCollectQueryData(self.query) };
    }

    fn values(counter: Option<PDH_HCOUNTER>) -> Vec<(String, f64)> {
        let Some(counter) = counter else { return vec![] };
        let (mut size, mut count) = (0, 0);
        unsafe {
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None) != PDH_MORE_DATA {
                return vec![];
            }
            // 이름 글자까지 같은 버퍼에 담겨 오므로 바이트 크기로 잡는다.
            let mut buf = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); size as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1];
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(buf.as_mut_ptr())) != 0 {
                return vec![];
            }
            // 상태 0과 1만 쓸 수 있는 값이다.
            let good = buf.iter().take(count as usize).filter(|i| i.FmtValue.CStatus <= 1);
            good.filter_map(|i| Some((i.szName.to_string().ok()?, i.FmtValue.Anonymous.doubleValue))).collect()
        }
    }
}
impl Drop for Counters {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// "pid_1234_luid_…_eng_0_engtype_3D"를 프로세스 번호와 엔진으로 나눈다.
fn engine(name: &str) -> Option<(u32, &str)> {
    let (pid, engine) = name.strip_prefix("pid_")?.split_once('_')?;
    Some((pid.parse().ok()?, engine))
}

/// 작업 관리자처럼 가장 바쁜 엔진의 사용률을 GPU 사용률로 본다.
fn busiest(values: &[(String, f64)]) -> f64 {
    let mut engines: HashMap<&str, f64> = HashMap::new();
    for (_, engine, v) in values.iter().filter_map(|(n, v)| engine(n).map(|(pid, e)| (pid, e, v))) {
        *engines.entry(engine).or_default() += v;
    }
    engines.into_values().fold(0.0, f64::max).min(100.0)
}

/// Windows 드라이브가 있는 디스크가 바쁜 비율
fn disk_busy(values: &[(String, f64)], drive: &str) -> Option<f64> {
    let own = values.iter().find(|(n, _)| n.split(' ').any(|p| p.eq_ignore_ascii_case(drive)));
    own.or_else(|| values.iter().find(|(n, _)| n == "_Total")).map(|(_, idle)| (100.0 - idle).clamp(0.0, 100.0))
}

/* ---------- 프로그램별 ---------- */

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQuerySystemInformation(class: i32, info: *mut u8, size: u32, needed: *mut u32) -> i32;
}

#[derive(Clone, Debug)]
struct Process {
    pid: u32,
    name: String,
    /// CPU를 쓴 시간(100ns)
    cpu: u64,
    memory: u64,
    /// 읽고 쓴 바이트
    io: u64,
}

/// 관리자 권한 프로세스까지 한 번에 읽는다. 자리는 64비트 SYSTEM_PROCESS_INFORMATION을 따른다.
fn processes() -> Vec<Process> {
    const ALL: i32 = 5;
    // 구조체를 8바이트 자리에 맞추려고 u64로 잡는다.
    let mut buf: Vec<u64> = vec![0; 1 << 17];
    let mut size = 0;
    loop {
        let status = unsafe { NtQuerySystemInformation(ALL, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut size) };
        if status >= 0 {
            break;
        }
        // 버퍼가 작다는 답이 아니면 그만둔다.
        if status != 0xC000_0004_u32 as i32 || buf.len() > 1 << 23 {
            return vec![];
        }
        buf.resize(buf.len() * 2, 0);
    }
    let mut found = Vec::new();
    let mut at = buf.as_ptr().cast::<u8>();
    unsafe {
        loop {
            let n = |offset| at.add(offset).cast::<u64>().read();
            let length = at.add(56).cast::<u16>().read() as usize / 2;
            let text = at.add(64).cast::<*const u16>().read();
            let name = if text.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(text, length)) };
            // 0번은 쉬는 시간을 나타내는 가짜 프로세스다.
            if n(80) != 0 {
                found.push(Process { pid: n(80) as u32, name, cpu: n(40) + n(48), memory: n(8), io: n(232) + n(240) });
            }
            match at.cast::<u32>().read() {
                0 => break,
                next => at = at.add(next as usize),
            }
        }
    }
    found
}

/// 시스템 계정의 프로세스처럼 경로를 읽을 수 없는 것까지 담은 번호별 파일 이름
pub fn file_names() -> HashMap<u32, String> {
    processes().into_iter().map(|p| (p.pid, p.name)).collect()
}

struct Taken {
    at: Instant,
    list: Vec<Process>,
}
impl Taken {
    fn now() -> Self {
        Taken { at: Instant::now(), list: processes() }
    }
}

#[derive(Clone, Serialize, PartialEq, Debug)]
struct Program {
    name: String,
    icon: Option<String>,
    value: f64,
    /// 묶은 프로세스 수
    count: usize,
}

/// 같은 파일 이름끼리 묶어 많이 쓰는 순서로 고른다. (파일 이름, 가장 많이 쓰는 프로세스, 합, 수)
fn rank<'a>(values: impl Iterator<Item = (&'a Process, f64)>, least: f64) -> Vec<(String, u32, f64, usize)> {
    let mut groups: HashMap<String, (u32, f64, f64, usize)> = HashMap::new();
    for (p, v) in values {
        let g = groups.entry(p.name.to_lowercase()).or_insert((p.pid, v, 0.0, 0));
        if v > g.1 {
            (g.0, g.1) = (p.pid, v);
        }
        g.2 += v;
        g.3 += 1;
    }
    let mut list: Vec<_> = groups.into_iter().map(|(name, (pid, _, sum, count))| (name, pid, sum, count)).filter(|g| g.2 >= least).collect();
    list.sort_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    list.truncate(SHOW);
    list
}

/// 화면에 보일 이름과 아이콘
fn known(file: &str, pid: u32) -> (String, Option<String>) {
    match file {
        "system" => return ("Windows 시스템".into(), None),
        "memory compression" => return ("압축된 메모리".into(), None),
        "registry" => return ("레지스트리".into(), None),
        _ => {}
    }
    match sound::exe_of(pid) {
        Some(path) => apps::describe_exe(&path),
        None => (file.trim_end_matches(".exe").to_string(), None),
    }
}

struct Latest {
    taken: Option<Taken>,
    gpu: Option<HashMap<u32, f64>>,
    /// 카드가 마지막으로 순위를 물은 때
    asked: Option<Instant>,
    answer: Value,
}
static LATEST: Mutex<Latest> = Mutex::new(Latest { taken: None, gpu: None, asked: None, answer: Value::Null });

/// 카드를 보는 동안 화면이 2초마다 부른다. 처음에는 잠깐 사이를 두고 두 번 재서 바로 답한다.
pub fn programs() -> Value {
    let (before, gpu) = {
        let mut l = LATEST.lock().unwrap();
        l.asked = Some(Instant::now());
        // 다른 모니터의 바가 방금 물었으면 같은 답을 준다.
        if !l.answer.is_null() && l.taken.as_ref().is_some_and(|t| t.at.elapsed() < Duration::from_millis(900)) {
            return l.answer.clone();
        }
        (l.taken.take().filter(|t| t.at.elapsed() < EVERY * 3), l.gpu.clone())
    };
    let before = before.unwrap_or_else(|| {
        let first = Taken::now();
        std::thread::sleep(Duration::from_millis(500));
        first
    });
    let after = Taken::now();
    let seconds = (after.at - before.at).as_secs_f64().max(0.001);
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let old: HashMap<u32, &Process> = before.list.iter().map(|p| (p.pid, p)).collect();
    // 번호를 물려받은 새 프로세스는 이름이 다르거나 값이 줄어 있다.
    let since = |p: &Process, value: fn(&Process) -> u64| old.get(&p.pid).filter(|o| o.name == p.name).map_or(0, |o| value(p).saturating_sub(value(o))) as f64;
    let show = |list: Vec<(String, u32, f64, usize)>| -> Vec<Program> {
        list.into_iter().map(|(file, pid, value, count)| { let (name, icon) = known(&file, pid); Program { name, icon, value, count } }).collect()
    };
    let all = || after.list.iter();
    let m = memory();
    let (mut free, mut total) = (0, 0);
    let _ = unsafe { GetDiskFreeSpaceExW(&HSTRING::from(format!("{}\\", drive())), None, Some(&mut total), Some(&mut free)) };
    let answer = json!({
        "cpu": show(rank(all().map(|p| (p, since(p, |p| p.cpu) / 1e5 / seconds / cores)), 0.05)),
        "memory": show(rank(all().map(|p| (p, p.memory as f64)), 1048576.0)),
        "disk": show(rank(all().map(|p| (p, since(p, |p| p.io) / seconds)), 1024.0)),
        "gpu": gpu.map(|g| show(rank(all().filter_map(|p| Some((p, *g.get(&p.pid)?))), 0.05))),
        "memory_used": m.ullTotalPhys - m.ullAvailPhys, "memory_total": m.ullTotalPhys,
        "drive": drive(), "disk_free": free, "disk_total": total, "cores": cores,
    });
    let mut l = LATEST.lock().unwrap();
    l.taken = Some(after);
    l.answer = answer.clone();
    answer
}

pub fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let mut before = times();
        let mut counters: Option<Counters> = None;
        loop {
            // GPU와 디스크는 보고 있을 때만 잰다.
            let seen = settings::uses_widget("system") || LATEST.lock().unwrap().asked.is_some_and(|t| t.elapsed() < EVERY * 3);
            if seen && counters.is_none() {
                counters = Counters::open();
                counters.iter().for_each(Counters::collect);
            } else if !seen {
                counters = None;
            }
            std::thread::sleep(EVERY);
            let (mut gpu, mut disk) = (None, None);
            let mut each = None;
            if let Some(c) = &counters {
                c.collect();
                let engines = Counters::values(c.gpu);
                if !engines.is_empty() {
                    gpu = Some(busiest(&engines).round());
                    let mut most: HashMap<u32, f64> = HashMap::new();
                    for (pid, v) in engines.iter().filter_map(|(n, v)| Some((engine(n)?.0, *v))) {
                        let e = most.entry(pid).or_default();
                        *e = e.max(v);
                    }
                    each = Some(most);
                }
                disk = disk_busy(&Counters::values(c.disk), &drive()).map(f64::round);
            }
            LATEST.lock().unwrap().gpu = each;
            let (after, m) = (times(), memory());
            let gb = (m.ullTotalPhys - m.ullAvailPhys) as f64 / (1u64 << 30) as f64;
            let _ = app.emit("usage", json!({ "memory": m.dwMemoryLoad, "gb": gb, "cpu": cpu_percent(before, after), "gpu": gpu, "disk": disk, "ssd": ssd() }));
            before = after;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_uses_difference_only() {
        assert_eq!(cpu_percent((100, 200), (150, 300)), 50);
        assert_eq!(cpu_percent((1, 1), (1, 1)), 0);
    }
    #[test]
    fn gpu_takes_the_busiest_engine() {
        let v = |n: &str, v| (n.to_string(), v);
        let list = [v("pid_10_luid_0x0_phys_0_eng_0_engtype_3D", 30.0), v("pid_22_luid_0x0_phys_0_eng_0_engtype_3D", 25.0), v("pid_10_luid_0x0_phys_0_eng_1_engtype_VideoDecode", 40.0), v("이상한 이름", 99.0)];
        assert_eq!(busiest(&list), 55.0);
        assert_eq!(engine(&list[1].0).unwrap().0, 22);
    }
    #[test]
    fn disk_follows_the_windows_drive() {
        let list = [("0 D:".to_string(), 10.0), ("1 C: E:".to_string(), 97.0), ("_Total".to_string(), 53.5)];
        assert_eq!(disk_busy(&list, "C:"), Some(3.0));
        assert_eq!(disk_busy(&list, "F:"), Some(46.5));
        assert_eq!(disk_busy(&[], "C:"), None);
    }
    #[test]
    fn programs_are_grouped_and_sorted() {
        let p = |pid, name: &str, memory| Process { pid, name: name.into(), cpu: 0, memory, io: 0 };
        let list = [p(1, "a.exe", 10), p(2, "B.exe", 15), p(3, "A.EXE", 20), p(4, "c.exe", 1)];
        assert_eq!(rank(list.iter().map(|p| (p, p.memory as f64)), 5.0), [("a.exe".to_string(), 3, 30.0, 2), ("b.exe".to_string(), 2, 15.0, 1)]);
    }
    #[test]
    fn this_process_is_measured() {
        let me = processes().into_iter().find(|p| p.pid == std::process::id()).expect("이 프로세스가 목록에 없다");
        assert!(me.name.to_lowercase().ends_with(".exe") && me.memory > 1 << 20 && me.memory < 1 << 32, "{me:?}");
    }
    /// 실제 PC에서 값과 걸린 시간을 본다. 프로그램 이름은 찍지 않는다.
    #[test]
    #[ignore]
    fn real_usage() {
        crate::system::com();
        let c = Counters::open().unwrap();
        c.collect();
        std::thread::sleep(Duration::from_secs(1));
        let t = Instant::now();
        c.collect();
        let (gpu, disk) = (Counters::values(c.gpu), Counters::values(c.disk));
        println!("카운터 {:?}, GPU 항목 {} → {:.1}%, 디스크 {:?}, SSD {}", t.elapsed(), gpu.len(), busiest(&gpu), disk_busy(&disk, &drive()), ssd());
        let t = Instant::now();
        println!("프로세스 {}개 {:?}", processes().len(), t.elapsed());
        for _ in 0..2 {
            let t = Instant::now();
            let v = programs();
            let sums: Vec<_> = ["cpu", "memory", "disk"].iter().map(|k| { let l = v[*k].as_array().unwrap(); (l.len(), l.iter().filter(|p| !p["icon"].is_null()).count(), l.iter().map(|p| p["value"].as_f64().unwrap()).sum::<f64>()) }).collect();
            println!("순위 {:?} {sums:?} 메모리 {} / {} 디스크 {} / {}", t.elapsed(), v["memory_used"], v["memory_total"], v["disk_free"], v["disk_total"]);
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}
