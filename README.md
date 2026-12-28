# RenewDesk

Windows 11 작업 표시줄을 알약 모양 바와 퀵패널로 바꿔 주는 프로그램입니다.

## 설치

1. [Releases](https://github.com/rlaahrhk/RenewDesk/releases/latest)에서 `RenewDesk_…_x64-setup.exe`를 받습니다.
2. 실행하면 설치 창이 열립니다. 바 위치, 강조색, 위젯, 날씨 지역, 자동 실행 등을 고르면 작은 바탕 화면에 바로 보입니다.
3. **설치**를 누르면 관리자 권한 없이 내 계정에만 설치됩니다.

예전에 받은 파일이어도 인터넷에 연결돼 있으면 최신 버전을 받아 설치합니다. 연결할 수 없으면 파일에 든 버전을 설치합니다.

이미 설치한 뒤에 다시 실행하면 쓰던 설정이 미리 골라져 있습니다. 바꾸지 않은 설정은 그대로 남습니다. `…_x64-update.exe`는 앱이 업데이트할 때 쓰는 파일이라 받지 않아도 됩니다.

아직 코드 서명 인증서가 없어서 "Windows의 PC 보호" 창이 나올 수 있습니다. 이 저장소의 Releases에서 받은 파일이 맞다면 **추가 정보 → 실행**을 누르세요.

Windows 11 64비트가 필요합니다. WebView2가 없으면 설치하면서 함께 받습니다.

## 업데이트

새 버전이 나오면 퀵패널 알약에 "업데이트가 있습니다"가 3초씩 번갈아 나옵니다. 이 글씨를 누르면 바로 받아서 설치하며, 진행률은 퀵패널 위에 나옵니다. 누르지 않아도 컴퓨터를 5분 넘게 쓰지 않을 때 받아서 설치합니다. 통화하거나 음악을 듣거나 타이머를 쓰는 중에는 기다립니다. 저절로 설치하는 것은 **설정 → 일반 → 업데이트**에서 끌 수 있고, 꺼도 새 버전 안내는 나옵니다.

## 할 수 있는 일

- 바: 고정한 앱과 실행 중인 앱, 시계, 날씨, 위젯(메모리, CPU, 음악, 세계 시각, GitHub, AI 사용률)
- 서브모니터: 시계와 앱 목록(**설정 → 바와 앱 목록**에서 날씨, 위젯, 네트워크·소리 추가 또는 끄기)
- 앱 아이콘 우클릭: 최근 항목과 작업(점프 목록), 고정, 관리자 권한 실행, 창 조절, 작업 끝내기
- 퀵패널: 네트워크, 블루투스, 소리, 밝기, 전원, 트레이, 알림
- 검색(`Alt+Space`): 앱, 파일, 계산, 환율, 날씨, 타이머
- 창 전환기(`Alt+Tab`), 시작 화면(`Windows` 키)
- 음악: 재생 조절, Spotify로 듣는 곡의 실시간 가사
- 통화 알약, 갤럭시 버즈 연결 카드

## Windows에서 바꾸는 것

실행하는 동안 다음을 바꾸고, 종료하거나 제거하면 되돌립니다. 각각 설정에서 끌 수 있습니다.

- 작업 표시줄을 숨깁니다.
- 앱별 Windows 알림 배너를 끄고 직접 띄웁니다.
- `Alt+Tab`, `Alt+Space`, `Windows` 키를 받습니다.

종료하려면 **설정 → 일반 → RenewDesk 종료**를 누르세요. 문제가 생겨 작업 표시줄이 돌아오지 않으면 `Win+R`에서 아래 명령을 실행하세요.

```
%LOCALAPPDATA%\RenewDesk\renewdesk.exe --restore
```

## 개인정보

사용 기록을 모으지 않으며, 설정은 `%APPDATA%\RenewDesk`에만 저장합니다. 다음 기능은 외부 서비스에 접속합니다.

| 서비스 | 보내는 내용 |
| --- | --- |
| Open-Meteo | 날씨 지역과 세계 시각 도시의 좌표, 지역 검색어 |
| Windows 위치 서비스 | 날씨의 "현재 위치 자동 인식"을 켰을 때만 위치를 물음(처음에는 꺼짐). 동네 이름은 앱 안에서 찾음 |
| Photon(OpenStreetMap) | 지역 검색어 |
| open.er-api.com | 환율 요청 |
| LRCLIB, BiniLyrics, LyricsPlus, Unison, AMLL | 듣는 곡의 이름, 가수, 앨범, 길이(가사를 찾을 때. 브라우저에서는 SoundCloud 곡과 노래로 보이는 영상만 보냄. 설정 → 위젯에서 끄거나, Spotify 곡만 찾게 하거나, 쓸 곳을 고를 수 있음) |
| YouTube(i.ytimg.com) | 브라우저에서 재생 중인 YouTube 영상의 번호(맞는 커버 그림을 받을 때) |
| 치지직·네이버 | 위젯을 연결했을 때만. 팔로우 목록과 방송 상태를 1분마다 확인. 로그인은 네이버 로그인 창에서 직접 하고, 앱은 비밀번호와 쿠키를 읽지 않음 |
| GitHub | 새 버전 확인. GitHub 위젯은 GitHub CLI(`gh`)의 로그인을 빌려 사용(설정 → 위젯에서 연결) |

## 개발

[Rust](https://rustup.rs)와 Visual Studio C++ 빌드 도구가 필요합니다.

```
cd src-tauri
cargo run
cargo test
```

설치 창은 `installer` 폴더에 있습니다. `cargo run`은 실제로 설치하지 않는 시험 모드로 열립니다. 설치 파일까지 만들려면 [Tauri CLI](https://v2.tauri.app/reference/cli/)로 앱 설치 파일을 먼저 만든 뒤 설치 창을 빌드합니다.

```
cd src-tauri
cargo tauri build --config '{"bundle":{"createUpdaterArtifacts":false}}'
cd ../installer
cargo build --release
```

결과는 `src-tauri/target/release/renewdesk-setup.exe`입니다.

### 새 버전 배포

1. `src-tauri/Cargo.toml`의 `version`을 올립니다.
2. `cargo check`를 한 번 실행해 `Cargo.lock`에도 반영합니다.
3. 커밋해서 `master`에 푸시합니다.

GitHub Actions가 시험하고 설치 파일을 만들어 Releases에 올립니다. 설치된 앱은 6시간마다 새 버전을 확인합니다. 버전을 올리지 않은 푸시는 배포하지 않습니다.

업데이트 파일은 저장소 비밀 값 `TAURI_SIGNING_PRIVATE_KEY`로 서명합니다. 이 키를 잃어버리면 이미 설치한 사람에게 업데이트를 보낼 수 없습니다.

## 자료 출처

- 날씨와 지역: [Open-Meteo](https://open-meteo.com), [GeoNames](https://www.geonames.org), © [OpenStreetMap](https://www.openstreetmap.org/copyright) 기여자
- 행정동 좌표: 통계청 SGIS, [vuski/admdongkor](https://github.com/vuski/admdongkor) 가공(CC BY 4.0)
- 지구본 지도: [Natural Earth](https://www.naturalearthdata.com)
- 환율: [Rates By Exchange Rate API](https://www.exchangerate-api.com)
- 가사: [LRCLIB](https://lrclib.net), [BiniLyrics](https://lrc.red), [LyricsPlus](https://lyricsplus.binimum.org), Lyrics from [Unison](https://unison.boidu.dev), [AMLL](https://github.com/amll-dev/amll-ttml-db)
- 유리 디자인과 퀵패널 배치: [Flipside](https://github.com/blixfncs123-blip/Flipside)([MIT](ui/flipside-license.txt))
- 글꼴: [Pretendard](https://github.com/orioncactus/pretendard)([SIL OFL 1.1](ui/fonts/LICENSE.txt))
