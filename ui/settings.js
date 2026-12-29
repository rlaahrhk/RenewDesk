// 설정 화면의 분류와 항목. 여기에 한 줄을 더하면 화면에 나온다. 값을 저장하고 적용하는 일은 main.js가 한다.
import { icons } from './icons.js';
import { LINKING } from './chzzk.js';
import { ACCENTS, DEFAULTS, motionOf } from './defaults.js';
import { SOURCES, order } from './lyrics.js';
import { chosen } from './places.js';

export { DEFAULTS };

const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

/* ---------- 항목 종류 ---------- */
const sw = (key, title, sub = '') => ({ type: 'switch', key, title, sub });
const seg = (key, title, options, sub = '') => ({ type: 'segment', key, title, options, sub });
const pick = (key, title, options, sub = '') => ({ type: 'pick', key, title, options, sub });
const city = (key, title, kind) => ({ type: 'city', key, title, kind });
const colors = (key, title, options) => ({ type: 'colors', key, title, options });
const range = (key, title, min, max, step, unit) => ({ type: 'range', key, title, min, max, step, unit });
const go = (act, title, sub = '') => ({ type: 'act', act, title, sub });

const COLORS = [['#b5f56a', '연두'], ['#f4d94a', '노랑'], ['#ff9ecb', '분홍'], ['#c3b1ff', '보라']];
const SOUNDS = [['none', '무음'], ...['Alarm', 'Ring'].flatMap((file) => Array.from({ length: 10 }, (_, i) => [`${file}${String(i + 1).padStart(2, '0')}`, `${file === 'Alarm' ? '알람' : '벨소리'} ${i + 1}`]))];

export const PAGES = {
  look: { icon: 'display', title: '화면', sub: '화이트 모드, 블러, 강조색, 애니메이션', groups: [
    ['', [seg('theme', '화면 모드', [['dark', '다크'], ['light', '화이트'], ['windows', 'Windows와 같게']])]],
    ['배경', [seg('material', '재질', [['liquid', '리퀴드 글라스'], ['blur', '기본 블러']]), sw('blur', '배경 블러', '끄면 불투명한 배경을 씁니다.'), range('glass', '배경 진하기', 30, 95, 1, '%')]],
    ['색', [colors('accent', '강조색', ACCENTS)]],
    ['움직임', [seg('motion', '애니메이션 강도', [['off', '끄기'], ['soft', '약하게'], ['full', '기본']]),
      range('open_bounce', '열리고 닫힐 때 튀는 정도', 0, 100, 10, '%'), sw('one_by_one', '차례로 나타나기', '끄면 아이콘과 목록이 한꺼번에 나타납니다.'),
      range('hover_size', '커서를 올리면 커지는 정도', 0, 6, .5, '%'), range('hover_bounce', '커서를 올리면 튀는 정도', 0, 100, 5, '%')]],
    ['Windows', [{ type: 'state', act: 'dark', state: 'dark', title: 'Windows 다크 모드' }, { type: 'state', act: 'night', state: 'night', title: '야간 모드' }, go('open-background', '배경화면 바꾸기')]],
  ] },
  bar: { icon: 'bar', title: '바와 앱 목록', sub: '위치, 작업 표시줄, 아이콘 크기', groups: [
    ['바', [seg('position', '위치', [['bottom', '아래'], ['top', '위']]), sw('hide_on_fullscreen', '전체 화면에서 숨기기', '게임이나 영상을 볼 때 가립니다.')]],
    ['서브모니터', [sw('all_monitors', '서브모니터에도 표시', '시계와 앱 목록이 보입니다. 아래 항목을 더할 수 있습니다.'), sw('sub_weather', '날씨와 배터리'), sw('sub_widgets', '위젯'), sw('sub_status', '네트워크와 소리')]],
    ['작업 표시줄', [sw('replace_taskbar', '작업 표시줄 대체', '끄면 Windows 작업 표시줄이 돌아옵니다.'), go('peek', '10초 동안 원래 작업 표시줄 보기')]],
    ['앱 목록', [sw('show_apps', '앱 목록 표시'), sw('show_start', '시작 단추 표시'), sw('show_dots', '실행 중 표시'), seg('app_icon', '아이콘 크기', [[20, '작게'], [24, '보통'], [28, '크게']])]],
    ['창 미리보기', [sw('app_preview', '아이콘에 커서를 올리면 표시', '열려 있는 창을 보고 고르거나 닫습니다.'), sw('preview_peek', '고른 창 비춰 보기', '미리보기에 커서를 두면 다른 창을 잠깐 투명하게 합니다.')]],
  ] },
  call: { icon: 'phone', title: '통화', sub: '통화 중 왼쪽 구석 알약', groups: [
    ['', [sw('show_call', '통화 알약 표시', 'Discord, Zoom, Teams 등에서 통화하는 동안 나옵니다. 누르면 참가자와 장치를 볼 수 있고, 단추는 각 앱의 음소거를 그대로 씁니다.')]],
  ] },
  start: { icon: 'windows', title: '시작 화면', sub: 'Windows 키, 고정한 앱, 최근 파일', groups: [
    ['', [sw('own_start', 'RenewDesk 시작 화면 사용', '끄면 Windows 시작 메뉴를 엽니다.'), sw('win_key', 'Windows 키로 열기', '꺼도 시작 단추로 열 수 있습니다.')]],
    ['내용', [sw('start_recent', '최근 파일 표시'), go('start-import', '고정한 앱 다시 가져오기', 'Windows 시작 메뉴의 목록으로 바꿉니다.')]],
  ] },
  clock: { icon: 'clock', title: '시계와 날짜', sub: '24시간제, 초, 날짜 형식', groups: [
    ['시간', [sw('clock_24', '24시간제'), sw('clock_seconds', '초 표시')]],
    ['안내', [sw('clock_hint', '“클릭하여 검색” 표시', '시계와 3초씩 번갈아 보입니다.')]],
    ['날짜', [sw('clock_date', '날짜 표시'), sw('clock_month', '월도 함께 표시', '날짜를 표시할 때만 보입니다.'), sw('clock_weekday', '요일 표시')]],
  ] },
  weather: { icon: 'cloud', title: '날씨', sub: '지역, 온도 단위', groups: [
    ['', [sw('show_weather', '날씨 표시'), sw('auto_city', '현재 위치 자동 인식', 'Windows 위치 서비스로 동네를 찾고 30분마다 확인합니다. 지역을 직접 고르면 꺼집니다.'), city('city', '지역', 'weather'), seg('temp_unit', '온도 단위', [['C', '°C'], ['F', '°F']]), seg('weather_minutes', '새로 고침', [[15, '15분'], [30, '30분'], [60, '1시간']]), go('open-location', 'Windows 위치 설정')]],
  ] },
  widgets: { icon: 'grid', title: '위젯', sub: '바 양쪽에 보일 정보', groups: [
    ['', [go('edit-widgets', '위젯 편집', '순서를 바꾸거나 넣고 뺍니다.')]],
    ['음악', [seg('lyrics', '가사', [['off', '끄기'], ['card', '카드에만'], ['all', '바와 카드']], '곡 이름, 가수, 앨범, 길이를 켜 둔 가사 소스에 보내 찾습니다.'), seg('lyrics_from', '가사를 찾을 앱', [['spotify', 'Spotify만'], ['all', '모든 앱']], '모든 앱을 고르면 SoundCloud와 YouTube 커버곡도 찾습니다. 브라우저에서는 SoundCloud 곡과 노래로 보이는 영상만 묻습니다.'), { type: 'link', view: 'lyrics_src', title: '가사 소스', sub: '찾을 곳과 순서를 고릅니다.' }, sw('next_track', '다음 트랙 미리 알림', 'Spotify 곡이 끝나기 10초 전부터 바에 다음 곡 제목을 보입니다.')]],
    ['자세히', [sw('memory_gb', '메모리 용량 표시'), sw('memory_bar', '메모리 막대 표시'), sw('cpu_graph', 'CPU 그래프 표시'), sw('github_days', 'GitHub 7일 기록 표시'), city('world_zone', '세계 시각 도시', 'world')]],
    ['치지직', [{ type: 'chzzk' }, sw('chzzk_alert', '방송 시작 알리기', '팔로우한 스트리머가 방송을 켜면 치지직 위젯이 3초 동안 커져서 알려 줍니다.'), go('chzzk-try', '알림 미리보기')]],
    ['연결', [{ type: 'github' }, { type: 'ai', id: 'claude' }, { type: 'ai', id: 'codex' }, sw('claude', 'Claude 사용률 바로 받기', '켜지 않아도 5분마다 확인합니다. 켜면 터미널에서 쓰는 동안 바로 바뀝니다. Claude Code 상태 표시줄 명령 앞에 RenewDesk를 추가하고, 끄면 되돌립니다.')]],
  ] },
  lyrics_src: { icon: 'music', title: '가사 소스', sub: '찾을 곳과 순서', back: 'widgets', groups: [
    ['위에서부터 차례로 찾습니다', [{ type: 'sources' }]],
  ] },
  panel: { icon: 'sliders', title: '퀵패널', sub: '보일 항목, 막대 색', groups: [
    ['항목', [['brightness', '밝기'], ['volume', '소리'], ['battery', '배터리'], ['tray', '트레이'], ['windows', 'Windows 퀵패널 열기']].map(([id, name]) => sw(`panel_hidden:${id}`, name))],
    ['바로 가기 단추', [['mic', '마이크'], ['snip', '캡처'], ['night', '야간'], ['output', '소리'], ['power', '전원'], ['lock', '잠금']].map(([id, name]) => sw(`panel_hidden:${id}`, name))],
    ['막대', [colors('slider_color', '막대 색', [['white', '흰색'], ['accent', '강조색'], ...COLORS]), sw('slider_spring', '반발력 있는 움직임')]],
  ] },
  alerts_set: { icon: 'bell', title: '알림', sub: 'Windows 알림 대신 띄우기', groups: [
    ['', [sw('own_toast', 'RenewDesk로 알림 띄우기', '켜 두는 동안 앱별 Windows 배너를 끄고, 끄거나 종료하면 되돌립니다.'), go('open-notifications', '앱별 알림 설정', 'Windows 설정에서 바꿉니다.')]],
    ['카드', [seg('toast_ms', '표시 시간', [[4000, '짧게'], [6000, '보통'], [12000, '길게']]), seg('toast_side', '위치', [['left', '왼쪽'], ['center', '가운데'], ['right', '오른쪽']]), sw('toast_text', '내용 표시', '끄면 앱 이름만 보입니다.')]],
  ] },
  search: { icon: 'search', title: '검색', sub: '모양, 단축키, 검색 엔진', groups: [
    ['', [seg('search_style', '검색 창 모양', [['bar', '바에서'], ['popup', '팝업']], '팝업은 화면 가운데에 크게 뜹니다.'), sw('alt_space', 'Alt+Space로 열기'), pick('search_engine', '검색 엔진', [['google', 'Google'], ['naver', '네이버'], ['daum', '다음'], ['bing', 'Bing'], ['duckduckgo', 'DuckDuckGo']]), seg('search_rows', '결과 개수', [[5, '5개'], [7, '7개'], [9, '9개']])]],
  ] },
  switcher: { icon: 'layers', title: '창 전환기', sub: 'Alt+Tab, 창 배치', groups: [
    ['', [sw('replace_alt_tab', 'Alt+Tab 창 미리보기', '끄면 Windows 기본 화면을 씁니다.'), sw('switch_minimized', '최소화한 창도 표시')]],
    ['배치', [seg('switch_size', '크기', [[1, '작게'], [1.35, '보통'], [1.7, '크게']], '화면이 좁으면 한 번에 보이는 창이 줄어듭니다.'), seg('switch_cols', '한 줄에 보일 창', [[4, '4개'], [5, '5개'], [6, '6개']]), seg('switch_rows', '한 번에 보일 줄', [[1, '1줄'], [2, '2줄'], [3, '3줄']])]],
  ] },
  timer: { icon: 'timer', title: '타이머', sub: '알림음, 울리는 시간', groups: [
    ['', [pick('timer_sound', '알림음', SOUNDS, '고르면 미리 들려줍니다.'), seg('timer_ring_seconds', '울리는 시간', [[30, '30초'], [60, '1분'], [180, '3분']])]],
  ] },
  buds: { icon: 'output', title: '이어버드', sub: '연결 카드', groups: [
    ['', [{ type: 'buds' }, sw('buds_card', '연결할 때 카드 표시'), seg('buds_ms', '카드 표시 시간', [[3000, '짧게'], [4500, '보통'], [8000, '길게']]), go('open-bluetooth', 'Windows Bluetooth 설정')]],
  ] },
  general: { icon: 'gear', title: '일반', sub: '자동 실행, 업데이트, 초기화, 종료', groups: [
    ['', [sw('autostart', 'Windows 시작 시 실행'), go('open-settings', 'Windows 설정 열기')]],
    ['업데이트', [sw('auto_update', '새 버전 알림', '새 버전이 나오면 퀵패널 알약에서 바로 알려 줍니다. 누르면 받아서 설치합니다.'), { type: 'update' }]],
    ['', [{ type: 'reset' }, go('quit', 'RenewDesk 종료')]],
    ['정보', [{ type: 'version' }]],
  ] },
};
const HOME = [['look', 'bar', 'start', 'panel', 'alerts_set'], ['clock', 'weather', 'widgets'], ['search', 'switcher', 'timer', 'call', 'buds'], ['general']];

/** 검색에서 찾을 설정 항목. */
export const entries = () => Object.entries(PAGES).flatMap(([page, p]) => [{ page, title: p.title, where: '분류' }, ...p.groups.flatMap(([, rows]) => rows).filter((r) => r.key && r.title).map((r) => ({ page, title: r.title, where: p.title }))]);

const items = Object.values(PAGES).flatMap((p) => p.groups.flatMap(([, rows]) => rows));
const byKey = new Map(items.filter((r) => r.key).map((r) => [r.key, r]));
/** 고른 순서를 실제 값으로 바꾼다. */
export const optionValue = (key, i) => byKey.get(key).options[i][0];
export const optionName = (key, value) => byKey.get(key).options.find(([v]) => v === value)?.[1] ?? '';

/* ---------- 그리기 ---------- */
export const label = (title, sub) => `<span>${title}${sub ? `<span class="sub">${sub}</span>` : ''}</span>`;
export const toggleRow = (attr, title, sub, on) => `<button class="row" role="switch" aria-checked="${!!on}" ${attr}>${label(title, sub)}<span class="switch"><i></i></span></button>`;

/** 설치할 새 버전이 있는지. 받거나 설치하다 실패한 버전도 다시 시도할 수 있다. */
export const hasUpdate = (u) => u.step === 'available' || (u.step === 'failed' && !!u.version);

/** 업데이트 진행 상태. 할 일이 있을 때만 누를 수 있다. */
export function updateRow(u) {
  const v = u.version ? ` ${esc(u.version)}` : '';
  const waiting = {
    off: ['업데이트', '설치 파일로 설치한 RenewDesk에서만 확인합니다.'], checking: ['새 버전을 확인하는 중…'],
    downloading: ['새 버전을 받는 중…', `${esc(u.version)}${u.percent == null ? '' : ` · ${u.percent}%`}`], installing: ['설치하는 중…', '잠시 뒤 다시 열립니다.'],
  }[u.step];
  if (waiting) return `<div class="row" role="status">${label(...waiting)}</div>`;
  if (hasUpdate(u)) return `<button class="row update" data-act="update-install">${label(`새 버전${v} 설치`, u.error ? esc(u.error) : '누르면 받아서 설치하고 다시 엽니다.')}${icons.chevron}</button>`;
  return `<button class="row" data-act="update-check">${label('업데이트 확인', u.step === 'failed' ? esc(u.error) : u.step === 'latest' ? '최신 버전입니다.' : '')}</button>`;
}

/** GitHub 위젯은 GitHub CLI의 로그인을 빌린다. */
function githubRow({ github, github_state: state }) {
  const connect = (title, sub) => `<button class="row" data-act="github-connect">${label(title, sub)}${icons.chevron}</button>`;
  if (state === 'missing') return connect('GitHub 연결', 'GitHub CLI를 설치하고 브라우저에서 로그인합니다.');
  if (state === 'login') return connect('GitHub 로그인', '브라우저에서 로그인합니다. 코드는 자동으로 복사됩니다.');
  return `<div class="row">${label('GitHub', state === 'failed' ? 'GitHub에서 답을 받지 못했습니다. 잠시 뒤 다시 확인합니다.' : github ? `${esc(github.login)} 계정으로 연결됨` : '확인하는 중…')}</div>`;
}
/** 치지직 팔로우 목록은 이용자가 이미 로그인한 브라우저에서 가져온다. */
function chzzkRow({ step, link, all }) {
  if (step === 'off') return `<button class="row" data-act="chzzk-connect">${label('치지직 연결', LINKING[link] ?? '이미 로그인한 인터넷 창에서 팔로우 목록만 가져옵니다.')}${icons.chevron}</button>`;
  const sub = LINKING[link] ?? { ok: `팔로우한 스트리머 ${all.length}명`, failed: '치지직에서 답을 받지 못했습니다. 잠시 뒤 다시 확인합니다.' }[step] ?? '확인하는 중…';
  return `<div class="row">${label('치지직', sub)}<span class="buttons"><button data-act="chzzk-connect" title="새로 팔로우한 스트리머를 넣으려면 누르세요.">다시 가져오기</button><button data-act="chzzk-disconnect" title="가져온 목록을 지웁니다.">연결 해제</button></span></div>`;
}
/** 사용률은 설치된 프로그램에 물어서 받는다. */
function aiRow(id, data) {
  const [name, program] = { claude: ['Claude 사용률', 'Claude Code'], codex: ['Codex 사용률', 'Codex'] }[id], { limits = [], missing } = data[id] ?? {};
  return `<div class="row">${label(name, limits.length ? '연결됨' : missing ? `이 PC에서 ${program}를 찾지 못했습니다.` : `받은 한도가 없습니다. ${program}에 구독 계정으로 로그인했는지 확인해 주세요.`)}</div>`;
}

function row(r, c, page) {
  const now = r.key === 'motion' ? motionOf(c.settings) : c.settings[r.key];
  // 애니메이션을 끄면 세부 항목은 쓰이지 않는다.
  const idle = c.settings.calm && ['open_bounce', 'one_by_one', 'hover_size', 'hover_bounce'].includes(r.key);
  switch (r.type) {
    case 'switch': {
      const [list, id] = r.key.split(':');
      const on = id ? !c.settings[list].includes(id) : r.key === 'autostart' ? c.autostart : r.key === 'claude' ? c.claudeLinked : now;
      return toggleRow(`data-set="${r.key}" ${idle ? 'disabled' : ''}`, r.title, r.sub, on);
    }
    case 'state': return toggleRow(`data-act="${r.act}"`, r.title, '', c.info[r.state]);
    case 'segment': return `<div class="row">${label(r.title, r.sub)}<span class="segment" role="radiogroup" aria-label="${r.title}">${r.options.map(([v, n], i) => `<button role="radio" aria-checked="${v === now}" data-pick="${r.key}" data-at="${i}">${n}</button>`).join('')}</span></div>`;
    case 'pick': return `<button class="row" data-view="${page}/${r.key}">${label(r.title, r.sub)}<span class="value">${optionName(r.key, now)}${icons.chevron}</span></button>`;
    case 'city': return `<button class="row" data-city="${r.kind}">${label(r.title)}<span class="value">${esc(chosen(r.kind, c.settings).name)}${icons.chevron}</span></button>`;
    case 'colors': return `<div class="row">${label(r.title)}<span class="swatches">${r.options.map(([v, n], i) => `<button data-pick="${r.key}" data-at="${i}" title="${n}" aria-pressed="${v === now}" style="background:rgb(${c.rgb(v)})"></button>`).join('')}</span></div>`;
    case 'range': return `<label class="row stack${idle ? ' idle' : ''}"><span class="line">${r.title}<b class="num">${now}${r.unit}</b></span><input type="range" data-range="${r.key}" data-unit="${r.unit}" min="${r.min}" max="${r.max}" step="${r.step}" value="${now}" ${idle ? 'disabled' : ''}></label>`;
    case 'link': return `<button class="row" data-view="${r.view}">${label(r.title, r.sub)}${icons.chevron}</button>`;
    case 'sources': return order(c.settings.lyrics_order).map((id) => { const [, name, sub] = SOURCES.find(([s]) => s === id); return `<div class="row source" data-source="${id}">${toggleRow(`data-set="lyrics_off:${id}"`, name, sub, !c.settings.lyrics_off.includes(id))}<span class="grip" title="끌어서 순서 바꾸기"><i></i></span></div>`; }).join('');
    case 'act': return `<button class="row" data-act="${r.act}">${label(r.title, r.sub)}</button>`;
    case 'buds': return `<div class="row">${c.buds ? label(esc(c.buds.name), c.levels || '연결됨') : label('연결된 이어버드가 없습니다.')}</div>`;
    case 'reset': return `<button class="row" data-reset>${c.resetting ? label('한 번 더 누르면 초기화합니다.', '자동 실행과 프로필 사진은 그대로 둡니다.') : label('설정 초기화')}</button>`;
    case 'github': return githubRow(c.links);
    case 'chzzk': return chzzkRow(c.chzzk);
    case 'ai': return aiRow(r.id, c.links);
    case 'update': return updateRow(c.update);
    case 'version': return `<div class="row">${label('RenewDesk', '날씨·지역 자료: Open-Meteo, GeoNames, © OpenStreetMap 기여자, 통계청 SGIS(vuski/admdongkor 가공, CC BY 4.0) · 가사: LRCLIB, BiniLyrics, LyricsPlus, Lyrics from Unison (unison.boidu.dev), AMLL · 유리 디자인과 퀵패널 배치: Flipside(MIT)')}<span class="value">${c.version}</span></div>`;
  }
}

export const head = (back, title) => `<div class="head"><button class="round" data-view="${back}" title="뒤로">${icons.back}</button><div class="who"><b>${title}</b></div></div>`;
export const group = (title, rows) => `${title ? `<h2>${title}</h2>` : ''}<div class="group">${rows.join('')}</div>`;

/** view: "settings", "look", "weather/city"처럼 분류와 고를 항목을 잇는다. */
export function render(view, c) {
  const note = c.notice ? `<div class="notice" role="alert">${esc(c.notice)}</div>` : '';
  const [id, key] = view.split('/'), page = PAGES[id];
  if (!page) {
    const profile = `<div class="row"><span class="profile">${c.avatar}${label(`<b>${esc(c.info.user)}</b>`, c.info.avatar_custom ? '직접 고른 사진' : c.info.avatar ? 'Windows 계정 사진' : '기본 캐릭터')}</span>
      <span class="buttons">${c.info.avatar_custom ? '<button data-act="avatar-reset" title="Windows 계정 사진으로 되돌리기">되돌리기</button>' : ''}<button data-act="avatar-pick">사진 선택</button></span></div>`;
    const entry = (p) => `<button class="row entry" data-view="${p}"><i>${icons[PAGES[p].icon]}</i>${label(PAGES[p].title, PAGES[p].sub)}${icons.chevron}</button>`;
    return `${head('main', '설정')}${note}<div class="scroll">${group('', [profile])}${HOME.map((g) => group('', g.map(entry))).join('')}</div>`;
  }
  if (key) {
    const r = byKey.get(key), now = c.settings[key];
    return `${head(id, r.title)}${note}<div class="scroll" role="radiogroup" aria-label="${r.title}">${group('', r.options.map(([v, n], i) => `<button class="row" role="radio" aria-checked="${v === now}" data-pick="${key}" data-at="${i}">${label(n)}${v === now ? icons.check : ''}</button>`))}</div>`;
  }
  return `${head(page.back ?? 'settings', page.title)}${note}<div class="scroll">${page.groups.map(([title, rows]) => group(title, rows.map((r) => row(r, c, id)))).join('')}</div>`;
}

/* ---------- 가사 소스 순서 끌기 ---------- */
let drag = null;
/** 끄는 동안에는 화면을 다시 그리지 않아야 손을 놓치지 않는다. */
export const dragging = () => !!drag;
export function sortable(root, done) {
  root.addEventListener('pointerdown', (e) => {
    const item = e.target.closest('.grip')?.parentElement;
    if (!item || e.button) return;
    const all = [...item.parentElement.children];
    root.setPointerCapture(e.pointerId);
    drag = { item, all, from: all.indexOf(item), to: all.indexOf(item), y: e.clientY, h: item.offsetHeight };
    item.classList.add('held');
  });
  root.addEventListener('pointermove', (e) => {
    if (!drag) return;
    const { item, all, from, h } = drag, by = Math.max(-from * h, Math.min((all.length - 1 - from) * h, e.clientY - drag.y));
    drag.to = from + Math.round(by / h);
    all.forEach((r, i) => { r.style.translate = r === item ? `0 ${by}px` : `0 ${i > from && i <= drag.to ? -h : i < from && i >= drag.to ? h : 0}px`; });
  });
  const drop = (e) => {
    if (!drag) return;
    const { item, all, from, to } = drag, ids = all.map((r) => r.dataset.source);
    drag = null;
    item.classList.remove('held');
    // 옮긴 차례로 다시 그리는 순간에는 미끄러지지 않게 한다.
    all.forEach((r) => { r.style.transition = 'none'; r.style.translate = ''; });
    requestAnimationFrame(() => requestAnimationFrame(() => all.forEach((r) => { r.style.transition = ''; })));
    if (e.type !== 'pointerup' || from === to) return;
    ids.splice(to, 0, ...ids.splice(from, 1));
    done(ids);
  };
  for (const type of ['pointerup', 'pointercancel']) root.addEventListener(type, drop);
}
