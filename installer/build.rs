//! 앱의 버전을 읽고, 그 버전의 NSIS 설치 파일을 실행 파일 안에 넣는다.
use std::{env, fs, path::Path};

fn main() {
    const APP: &str = "../src-tauri/Cargo.toml";
    let manifest = fs::read_to_string(APP).expect("앱의 Cargo.toml을 읽지 못했습니다.");
    let version = manifest.lines().find_map(|l| l.strip_prefix("version = \"")?.strip_suffix('"')).expect("앱의 버전을 찾지 못했습니다.");
    let payload = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join(format!("../src-tauri/target/release/bundle/nsis/RenewDesk_{version}_x64-setup.exe"));
    let copy = Path::new(&env::var("OUT_DIR").unwrap()).join("payload.exe");
    let release = env::var("PROFILE").unwrap() == "release";
    // 디버그 빌드는 언제나 비워 두어, 화면을 시험하다가 실제로 설치하는 일이 없게 한다.
    if release {
        fs::copy(&payload, &copy).unwrap_or_else(|e| panic!("먼저 src-tauri에서 `cargo tauri build`로 설치 파일을 만들어 주세요: {} ({e})", payload.display()));
    } else {
        fs::write(&copy, []).unwrap();
    }
    println!("cargo:rerun-if-changed={APP}");
    println!("cargo:rerun-if-changed={}", payload.display());
    println!("cargo:rustc-env=APP_VERSION={version}");
    // 파일 속성에 보이는 버전도 앱과 같게 한다.
    env::set_var("TAURI_CONFIG", format!(r#"{{"version":"{version}"}}"#));
    tauri_build::build()
}
