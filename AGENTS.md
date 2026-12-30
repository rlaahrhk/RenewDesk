## Development Map

### Structure
```
src-tauri/src/
├─ main.rs       # 진입점, 화면에서 부르는 명령, 복구 프로세스
├─ overlay.rs    # 모니터마다 바 창 하나, 클릭 통과, 전체 화면·앱·색 감시
├─ glass.rs      # 알약 뒤 배경 블러와 유리 색(Windows 합성)
├─ taskbar.rs    # 작업 표시줄 숨김·복구, AppBar 자리 확보
├─ apps.rs       # 고정 앱·실행 창 목록, 최근에 쓴 창 순서, 앱 전환
├─ jump.rs       # 앱 우클릭 메뉴: 점프 목록, 관리자 실행·창 조절·작업 끝내기
├─ location.rs   # Windows 위치 서비스로 지금 위치 읽기
├─ cli.rs        # gh·claude·codex를 PC마다 다른 설치 자리에서 찾아 실행
├─ widgets.rs    # AI 사용률·GitHub(기여·PR·저장소) 자료, Claude Code 연결
├─ usage.rs      # CPU·GPU·메모리·디스크 사용률, 프로그램별 순위
├─ switcher.rs   # Alt+Tab·Alt+Space·Windows 키 후크, 창 미리보기 생성
├─ preview.rs    # 앱 창 미리보기 그림, 고른 창 비추기(DWM)
├─ start.rs      # 시작 화면 자료: 고정 앱 가져오기, 최근 파일, 전원
├─ notify.rs     # Windows 알림 읽기·누르기, 앱별 배너 끄기·복구
├─ center.rs     # 알림 센터를 열어 알림을 대신 누르기(Discord 등)
├─ files.rs      # 파일 이름 색인·검색, 휴지통 비우기
├─ tray.rs       # 트레이 아이콘과 앱 배지: 작업 표시줄로 가는 메시지를 함께 받기
├─ bluetooth.rs # 블루투스 기기 목록·연결·페어링
├─ sound.rs     # 출력·입력 장치 변경, 마이크·앱별 음량
├─ network.rs   # 네트워크 상태, Wi-Fi 목록·연결
├─ buds.rs       # 이어버드 연결 감지, 갤럭시 버즈 잔량 읽기
├─ call.rs       # 통화 감지(앱의 녹음 세션), 내 소리·상대 소리 크기
├─ media.rs      # 재생 중인 음악·영상 정보, 재생 조절, 소리 크기
├─ browser.rs    # 브라우저 주소창에서 YouTube 번호·SoundCloud, 치지직 화면의 채널 번호 읽기
├─ chzzk.rs      # 치지직 팔로우 목록 가져오기, 방송 상태
├─ queue.rs      # Spotify 창에서 다음 트랙 읽기(접근성)
├─ controls.rs   # 통화 앱 창의 단추 읽기·누르기, Discord 채널·참가자 읽기(접근성)
├─ timer.rs      # 타이머 시간·알림음·저장
├─ system.rs     # 소리·밝기·무선·배터리·전원 모드·야간·테마·강조색
├─ update.rs     # 새 버전 확인·설치, 설치 프로그램이 부르는 종료·정리
├─ accent.rs    # Windows 강조색(설치 창과 함께 사용)
├─ avatar.rs     # 프로필 사진 선택, Windows 계정 사진
├─ image.rs      # 셸 아이콘, 배경 색, 창 캡처
├─ logon.rs      # 로그인할 때 자동 실행(작업 스케줄러, 안 되면 Run 키)
└─ settings.rs   # 설정 파일
src-tauri/windows/hooks.nsh   # 설치·제거 전후 처리(NSIS)
installer/                    # 설치 창(별도 실행 파일, 화면은 ui/setup.*)
├─ build.rs                   # 앱 버전 읽기, NSIS 설치 파일 넣기
└─ src/                       # main.rs 창과 명령, latest.rs 최신 버전 받기, install.rs 설치·설정 저장
.github/workflows/release.yml # 시험 → 설치 파일 → 설치 창 → GitHub Releases
docs/                         # 소개 홈페이지(GitHub Pages), 화면 사진은 images/
└─ demo/       # 첫 화면에서 도는 데모. ui/나 docs의 js·css를 바꾸면 build.ps1로 다시 묶기(예시 자료 data.js, 시나리오 demo.js)
ui/
├─ main.js       # 바·퀵패널·메뉴 동작
├─ settings.js   # 설정 분류·항목 정의와 설정 화면(항목 추가는 여기)
├─ defaults.js   # 화면 설정 기본값, 위젯 목록, 강조색 계산(설치 창과 함께 사용)
├─ setup.*       # 설치 창: 단계별 설정과 바 미리보기
├─ island.js     # 가운데 알약: 시계·검색(바 또는 가운데 팝업)·타이머·이어버드
├─ start.js      # 자체 시작 화면: 고정 앱, 모든 앱, 검색
├─ tools.js      # 검색에서 바로 답하는 기능과 빠른 명령(추가는 여기)
├─ calc.js       # 계산식·단위·돈·날짜·알람·색 해석(화면과 무관)
├─ notices.js    # 알림 카드와 퀵패널 알림 목록
├─ buds3d.js     # 회전하는 이어버드 모델(WebGL)
├─ widgets.js    # 바 양쪽 위젯
├─ devices.js   # 퀵패널 안 네트워크·블루투스·소리·전원 화면
├─ ai.js         # AI 사용 한도 알약과 자세한 카드
├─ usage.js      # 시스템 사용률 알약, 많이 쓰는 프로그램 카드
├─ github.js     # GitHub 기여·PR 알약과 자세한 카드
├─ chzzk.js      # 치지직 로고 알약, 팔로우 목록 카드, 방송을 켜면 커지는 알약
├─ call.js       # 왼쪽 구석 통화 알약과 자세한 카드(위젯 배치와 별개)
├─ media.js      # 음악 알약과 재생 카드
├─ lyrics.js     # 가사 찾기(출처 추가는 `SOURCES`·`ASK`)와 시각 해석
├─ sky.js        # 날씨 자료, 날씨·세계 시각 알약의 자세한 카드
├─ picker.js     # 날씨·세계 시각 도시 고르기 카드
├─ places.js     # 도시 목록과 검색(도시 추가는 여기)
├─ dong.js       # 전국 행정동 좌표(자료만, 도시를 고를 때 불러옴)
├─ globe.js      # 지구본(WebGL), 지도 그림은 world.webp
├─ popover.js    # 위젯 카드 공통: 열고 닫기, 자리(새 카드는 main.js `POPS`에도 등록)
├─ editor.js     # 바 위 위젯 편집 카드: 끌기, 빼기, 넣기
├─ jump.js       # 앱 아이콘 우클릭 메뉴 화면
├─ switcher.js   # 창 전환기 선택·검색·배치
├─ preview.js    # 앱 아이콘에 커서를 올리면 뜨는 창 미리보기
├─ overscroll.js # 목록이 위·아래 끝에 닿을 때 튕기는 움직임(모든 목록에 자동)
├─ motion.js     # 움직임 도구: 바뀐 부분만 갱신, 등장·이동·숫자 굴림
├─ query.js, hangul.js  # 타이머 명령 해석, 검색 순위, 한영 변환
└─ style.css     # 모양과 모핑 애니메이션
```

### Flow
- 감시 스레드 → `apps`·`tint`·`accent`·`dismiss` 이벤트 → ui/main.js
- ui/main.js → `invoke` 명령 → main.rs → apps·system·settings
- 모니터 목록 → overlay.rs → 주 모니터 `bar`, 서브모니터 `bar-2`…(같은 화면을 창 이름으로 구분)
- 설정 저장 → `settings` 이벤트 → 다른 모니터의 바에도 반영
- Alt+Tab 후크 → `switcher` 이벤트 → ui/switcher.js → `window_action`
- 앱 아이콘에 커서 → ui/preview.js → `app_windows`·`window_shot`·`peek_window` → 고르면 `window_action`
- 앱 아이콘 우클릭 → ui/jump.js → `app_menu`·`app_menu_act`·`toggle_pin` → jump.rs·apps.rs
- Alt+Space·시계 클릭 → ui/island.js → `installed_apps`·`open_result`·`timer_action`
- Windows 키·시작 단추 → `start` 이벤트 → ui/start.js → `start_pins`·`recent_files`·`open_result`
- 검색어 → island.js `find` → tools.js `answers` → calc.js·`find_files`·`open_windows`·환율·날씨
- Windows 알림 → notify.rs → `notices` 이벤트 → ui/notices.js → `notice_action` → 앱에 직접 전달, 안 되면 center.rs
- 블루투스 연결 → buds.rs가 상태 메시지 듣기 → `buds` 이벤트 → 연결 카드·퀵패널
- 통화 앱 녹음 세션 → call.rs → `call`·`call-level` 이벤트 → ui/call.js → `act`(call-*) → controls.rs → 앱 단추, 카드가 열린 동안만 `call_details`
- Windows 미디어 세션 → media.rs → `media`·`media-level` 이벤트 → ui/media.js → `act`(media-*)
- 재생 중인 곡(설정하면 Spotify만, 브라우저는 SoundCloud와 노래로 보이는 영상만) → media.js `look` → lyrics.js → 설정한 순서의 가사 사이트 → 알약의 지금 줄, 카드의 가사(누르면 그 자리로 이동)
- 음악 카드를 열거나 곡이 끝나기 25초 전 → `track_queue` → queue.rs → 다음 트랙 목록, 바의 "다음 트랙" 안내
- 날씨·세계 시각 알약 → sky.js 카드(Open-Meteo) → "바꾸기"·설정 → picker.js → places.js·dong.js(없으면 온라인 검색) → 설정 저장
- "현재 위치 자동 인식" → main.js `locate` → location.rs → places.js `placeAt`(앱 안의 행정동) → 날씨 지역 저장
- 퀵패널 장치 화면 → ui/devices.js → `devices`·`device_action` → bluetooth·sound·network·system
- 앱의 Shell_NotifyIcon → tray.rs의 Shell_TrayWnd 창 → 원래 작업 표시줄에도 전달
- 사용률 기록(Clau `usage.json`·`--claude-status(-pass)`·Codex 세션) → 5분 넘게 묵으면 `claude -p /usage`·`codex app-server`에 물음 → widgets.rs
- `gh api`(없거나 로그인 전이면 설정에서 `github-connect`) → widgets.rs → `widgets` 이벤트
- 치지직 연결 → 기본 브라우저에 치지직 채널별 알림 설정 → browser.rs가 채널 번호 읽기 → `chzzk.json` → chzzk.rs 방송 상태 확인(로그인 없이) → `chzzk` 이벤트 → chzzk.js
- 알약 자리·모양 → `set_hits`·`set_glass` → overlay.rs 클릭 통과, glass.rs 블러
- 위젯 편집 → editor.js → `widget_layout` 저장 → widgets.js가 바에 배치
- 설치 창 → `start_info`(쓰던 설정) → 단계별 선택 → `run_install` → 최신 버전 받기(`latest.json`, 실패하면 안에 든 것) → NSIS `/S` → 바꾼 설정만 settings.json에 덮어쓰기
- Cargo.toml 버전 올려 master 푸시 → release.yml → Releases의 `latest.json` → update.rs(5분마다 확인) → `update` 이벤트 → main.js 퀵패널 알약 안내·카드 → 누르면 받기 → 설치 → 재실행
- 본체 종료 → `--watchdog` 프로세스 → 작업 표시줄·알림 배너·화면 색 복구

### Dependencies
- Tauri 2: 투명 창과 WebView2 화면 (Node 없음)
- windows·windows-registry: Win32·WinRT 호출, 테마·자동 실행
- tauri-plugin-updater: 서명 확인과 업데이트 설치
- Open-Meteo: 날씨, 지역 검색(GeoNames 자료)
- Photon(OpenStreetMap): 법정동 검색
- 통계청 SGIS·vuski/admdongkor(CC BY 4.0): 행정동 좌표(출처 표기 필요)
- Natural Earth: 지구본 지도(world.webp, 퍼블릭 도메인)
- open.er-api.com: 환율(출처 표기 필요)
- LRCLIB·BiniLyrics·LyricsPlus·Unison·AMLL: 가사(Unison은 출처 표기 필요)
- Flipside(MIT): 유리 디자인과 퀵패널 배치를 참고(ui/flipside-license.txt 유지)
- GitHub CLI(gh): 기여·PR·저장소·검사 상태(선택)

### Decisions & Constraints
- 버전은 `src-tauri/Cargo.toml` 한 곳에만 적기
- `latest.json`은 설치 창(`-setup.exe`)이 아닌 서명한 NSIS 파일(`-update.exe`)을 가리킴
- 설치 창은 디버그 빌드에서 설치하지 않고, 앱 소스(accent·image·logon·settings.rs)를 그대로 가져다 씀
- 설치하지 않은 빌드에서 업데이트 화면 보기: `RENEWDESK_TRY_UPDATE=1`(받기만 하고 설치하지 않음)
- 업데이트 서명 키는 저장소 비밀 값으로만 두고 `pubkey`는 바꾸지 않기(기존 설치의 업데이트가 끊김)
- 실행 파일을 바꾸거나 지우기 전에는 `--stop`·`--uninstall`로 정상 종료
- 작업 표시줄은 원래 상태를 `taskbar.state`에 저장한 뒤에만 숨김
- 끝날 때는 `taskbar::leave`: 컴퓨터를 끄는 중이면 다음 부팅을 위해 자동 숨김을 남기고, 아니면 원래대로 복구
- 트레이 수신(`tray::listen`)은 화면보다 먼저 시작하고, 다시 등록하지 않는 앱(NVIDIA 등)을 위해 누르는 방법을 `tray.json`에 남기며, 끝내 받지 못한 앱은 프로그램 아이콘으로 대신 보임
- 알림 배너는 원래 값을 `banners.json`에 저장한 뒤에만 끄고, 끄기·종료 때 복구
- 알림 데이터베이스는 읽기 전용으로만 열기
- 누름 값이 없는 알림은 창만 띄우지 말고 center.rs로 누르기(Windows가 눌러야 채팅방 등으로 이동)
- 되돌릴 수 없는 빠른 명령은 두 번 눌러야 실행
- 점프 목록의 비공개 COM 인터페이스는 알려진 IID가 맞을 때만 부르고, 없으면 목록만 빼기
- 바의 고정·제거는 `bar_pins`·`bar_unpins`에만 저장(Windows의 고정은 바꾸지 않음)
- 통화 음소거는 앱의 단추로만 하고 Windows 마이크는 끄지 않음
- 바 높이는 overlay.rs `BAR_HEIGHT`와 style.css를 함께 변경
- 마우스를 받는 요소에는 `hit` 클래스 필수
- 서브모니터 바는 시계와 앱 목록이 기본, 나머지는 `sub_*` 설정(main.js `shown`)
- 단축키·새 알림·통화·이어버드 카드·위치 찾기는 주 모니터 바만 처리(main.js `SUB`)
- 화면 이벤트는 `target`을 붙여 듣기(없으면 다른 바에 보낸 것까지 받음)
- 확보한 자리는 탐색기가 지울 수 있으므로 overlay.rs `lost`로 확인해 다시 잡기
- 바 창은 포커스를 가져가지 않음(`WS_EX_NOACTIVATE`)
- 반복해 그리는 화면은 `innerHTML` 대신 motion.js `morph`로 갱신(전환 유지)
- 움직임은 motion.js를 거쳐 "애니메이션 줄이기"를 따름
- 길어지는 카드는 안쪽 `.card-body`만 굴리기(카드가 직접 구르면 유리 테두리가 내용과 함께 밀림)
- 강조 표시는 `--accent` 계열 변수만 사용
- 바탕·글자색은 style.css 맨 위의 변수로만 쓰고, 화이트 모드(`.light`)는 파일 끝에서 그 변수만 바꾸기
- Spotify 대기열은 읽기만 하고 순서는 바꾸지 않음(메뉴를 대신 누르면 곡이 겹치거나 빠짐)
- 키보드 후크 안에서는 전달만 하고 즉시 반환
- `DeviceEventFilter::Always` 유지(없으면 바 창이 앞일 때 키 후크가 멈춤)
- 키보드 입력을 받는 화면은 island.js `typing`으로만 켜고 끄기
- 콘솔 없는 실행 파일 유지(복구 프로세스 보호)
- 합성 객체는 메인 스레드에서만 다루고, 투명 효과가 꺼지면 불투명 배경 사용
- Alt+Tab 순서는 apps.rs `RECENT` 기록으로 정함(창 쌓인 순서는 최소화한 게임을 맨 뒤로 보냄)
- 바 창을 화면 캡처·화면 공유에서 숨기지 않기(뒤 화면을 읽어 휘는 굴절은 숨겨야만 되므로 쓰지 않음)
- 브라우저가 주는 영상 그림은 앞 영상의 것일 수 있어 그대로 믿지 않기(media.js `picture`)
- 치지직 로그인은 이용자의 브라우저에만 두고, 비밀번호와 쿠키를 읽지 않기
- 재생 위치는 0.12초만 어긋나도 다시 알리기(media.rs `same`), 가사 시각은 원래 값을 두고 lyrics.js `tune`으로만 고치기
- 가사 사이트를 더하면 tauri.conf.json CSP에도 추가하고, 봇을 막거나 앱 키가 필요한 곳은 쓰지 않기
- 화면 전용 설정의 기본값은 ui/defaults.js, Rust도 쓰는 설정은 settings.rs
- AppBar 요청은 taskbar.rs `request`, 원래 작업 표시줄은 `main_taskbar`로만 접근
- 버즈 채널은 듣기만 하고 잔량을 받으면 바로 닫기(다른 버즈 앱과 충돌 방지)
- Claude·Codex 토큰은 읽지 않고, Claude Code 설정은 스위치를 켤 때만 수정
- 위치 좌표는 밖으로 보내지 않고, 날씨에는 동네 가운데 좌표만 사용
- 날짜·시간은 `Asia/Seoul` 고정(세계 시각 위젯만 예외)
