// 검색창의 앱 말고 나머지 답: 계산, 환율, 날씨, 빠른 명령, 웹 바로 가기, 열린 창, 파일, 이모지. 기능을 더하려면 여기에 넣는다.
import { icons } from './icons.js';
import { calculate, show, reading, convert, money, dates, alarm, color } from './calc.js';
import { score } from './query.js';
import { toHangul, toKeys } from './hangul.js';
import { ZONES, CITIES } from './widgets.js';

const { invoke } = window.__TAURI__.core;
let hooks;
/** act, panel, start, editor, settings(설정 항목 목록), engine: main.js가 맡는 일. */
export const setup = (h) => { hooks = h; };

/* ---------- 늦게 오는 자료 ---------- */
const cache = new Map();
/** 받은 적이 있으면 바로 돌려주고, 없으면 받은 뒤 결과를 다시 그린다. */
function later(key, minutes, load, refresh) {
  const hit = cache.get(key);
  if (hit && Date.now() < hit.until) return hit.value;
  if (!hit?.loading) {
    const entry = { value: hit?.value, until: 0, loading: true };
    cache.set(key, entry);
    load().then((value) => Object.assign(entry, { value, until: Date.now() + minutes * 60e3 }), () => Object.assign(entry, { value: entry.value ?? null, until: Date.now() + 10e3 }))
      .finally(() => { entry.loading = false; refresh(); });
  }
  return hit?.value;
}
async function json(url) {
  const res = await fetch(url);
  if (!res.ok) throw new Error(res.status);
  return res.json();
}

/* ---------- 답 만들기 ---------- */
// 결과를 다시 그려도 뽑은 값과 확인 단계가 바뀌지 않게 검색어마다 기억한다.
let memo = { q: null };
const once = (name, make) => (memo[name] ??= make());
const random = (n) => { const a = new Uint32Array(1); do crypto.getRandomValues(a); while (a[0] >= 2 ** 32 - (2 ** 32 % n)); return a[0] % n; };

const copy = (ctx, text) => async () => {
  try { await navigator.clipboard.writeText(text); } catch (e) { console.error(e); }
  ctx.done(true);
};
const answer = (ctx, icon, title, sub, text = title) => ({ icon, tint: true, big: true, title, sub, verb: '복사', run: copy(ctx, text) });
const note = (icon, title, sub) => ({ icon, tint: true, title, sub, verb: '', run() {} });

function numbers(q, ctx) {
  const day = dates(q);
  if (day) return [answer(ctx, icons.calendar, day.title, day.sub)];
  const n = calculate(q);
  if (n != null) return [answer(ctx, icons.calculator, show(n), reading(n) || `${q.replace(/=+$/, '').trim()} =`, String(n))];
  const cash = money(q);
  if (cash) return exchange(cash, ctx);
  const units = convert(q);
  if (units) return units.map((u) => answer(ctx, icons.ruler, `${show(u.value, 6)} ${u.name}`, `${u.from} · ${u.group}`, String(u.value)));
  const c = color(q);
  if (c) return [c.hex, c.rgb, c.hsl].map((text) => ({ ...answer(ctx, `<svg viewBox="0 0 24 24" aria-hidden="true"><rect x="1" y="1" width="22" height="22" rx="7" fill="${c.hex}"/></svg>`, text, '색'), tint: false }));
  const at = alarm(q);
  if (at) return [{ icon: icons.timer, tint: true, title: `${at.label}에 알람`, sub: '타이머로 맞춥니다', verb: '시작', run: () => { invoke('timer_action', { action: 'start', ms: at.seconds * 1000 }); ctx.done(true); } }];
  return [];
}

function exchange({ value, from, to }, ctx) {
  const data = later('rates', 180, () => json('https://open.er-api.com/v6/latest/USD'), ctx.refresh);
  if (data === undefined) return [note(icons.coin, '환율을 불러오는 중', 'ExchangeRate-API')];
  if (!data?.rates) return [note(icons.coin, '환율을 불러오지 못했습니다', '인터넷 연결을 확인해 주세요.')];
  const day = new Intl.DateTimeFormat('ko-KR', { timeZone: 'Asia/Seoul', month: 'long', day: 'numeric' }).format(data.time_last_update_unix * 1000);
  return to.map((t) => {
    const v = value / data.rates[from.code] * data.rates[t.code], digits = ['KRW', 'JPY', 'VND', 'IDR'].includes(t.code) ? (v < 100 ? 2 : 0) : 2;
    return answer(ctx, icons.coin, `${show(v, digits)} ${t.name}`, `${show(value)} ${from.name}${reading(v) ? ` · ${reading(v)}` : ''} · ${day} 기준, ExchangeRate-API`, v.toFixed(digits));
  });
}

const PLACES = [...ZONES, ['Asia/Hong_Kong', '홍콩'], ['Asia/Bangkok', '방콕'], ['Asia/Ho_Chi_Minh', '하노이'], ['Asia/Kolkata', '인도'], ['Asia/Taipei', '타이베이'], ['Europe/Berlin', '베를린'], ['Europe/Rome', '로마'], ['Europe/Madrid', '마드리드'], ['Europe/Moscow', '모스크바'], ['America/Chicago', '시카고'], ['America/Vancouver', '밴쿠버'], ['America/Sao_Paulo', '상파울루'], ['Pacific/Honolulu', '하와이'], ['Pacific/Auckland', '뉴질랜드'], ['Asia/Shanghai', '중국'], ['Asia/Tokyo', '일본'], ['Europe/London', '영국'], ['Europe/Paris', '프랑스']];
const WEATHER = [[0, '맑음'], [1, '대체로 맑음'], [2, '구름 조금'], [3, '흐림'], [48, '안개'], [57, '이슬비'], [67, '비'], [77, '눈'], [82, '소나기'], [86, '눈'], [99, '천둥 번개']];

function world(q, ctx) {
  const place = q.match(/^(\S+)\s*(?:시간|시각|몇\s*시)$/)?.[1], zone = PLACES.find(([, n]) => n === place);
  if (zone) {
    const text = new Intl.DateTimeFormat('ko-KR', { timeZone: zone[0], month: 'long', day: 'numeric', weekday: 'short', hour: 'numeric', minute: '2-digit' }).format(new Date());
    return [answer(ctx, icons.clock, text, `${zone[1]} 현재 시각`)];
  }
  const w = q.match(/^(?:(\S+)\s+)?날씨$/);
  if (!w) return [];
  const [name, lat, lon] = CITIES.find(([n]) => n === (w[1] ?? hooks.option('city'))) ?? [];
  if (!name) return [];
  const data = later(`weather ${name}`, 10, () => json(`https://api.open-meteo.com/v1/forecast?latitude=${lat}&longitude=${lon}&current=temperature_2m,apparent_temperature,relative_humidity_2m,weather_code&daily=temperature_2m_max,temperature_2m_min,precipitation_probability_max,weather_code&forecast_days=3&timezone=Asia%2FSeoul`), ctx.refresh);
  if (data === undefined) return [note(icons.cloud, '날씨를 불러오는 중', name)];
  if (!data) return [note(icons.cloud, '날씨를 불러오지 못했습니다', '인터넷 연결을 확인해 주세요.')];
  const sky = (code) => WEATHER.find(([max]) => code <= max)?.[1] ?? '', f = hooks.option('temp_unit') === 'F', deg = (v) => `${Math.round(f ? v * 1.8 + 32 : v)}°`, d = data.daily, now = data.current;
  return ['오늘', '내일', '모레'].map((day, i) => answer(ctx, icons.cloud, i ? `${day} ${sky(d.weather_code[i])} ${deg(d.temperature_2m_min[i])} / ${deg(d.temperature_2m_max[i])}` : `${name} ${sky(now.weather_code)} ${deg(now.temperature_2m)}`,
    `${i ? '' : `체감 ${deg(now.apparent_temperature)} · 습도 ${now.relative_humidity_2m}% · ${deg(d.temperature_2m_min[0])} / ${deg(d.temperature_2m_max[0])} · `}비 올 확률 ${d.precipitation_probability_max[i] ?? 0}%`));
}

function words(q, ctx) {
  const out = (title, sub, text) => [answer(ctx, icons.text, title, sub, text)];
  const m = q.match(/^(글자\s*수|대문자|소문자|거꾸로|base64\s*풀기|base64|url\s*인코딩|url\s*풀기)\s+([\s\S]+)$/i);
  if (m) {
    const kind = m[1].replace(/\s/g, '').toLowerCase(), t = m[2];
    try {
      if (kind === '글자수') return out(`${[...t].length}자`, `공백 빼고 ${[...t.replace(/\s/g, '')].length}자 · ${new TextEncoder().encode(t).length}바이트`);
      const made = { 대문자: () => t.toUpperCase(), 소문자: () => t.toLowerCase(), 거꾸로: () => [...t].reverse().join(''), base64: () => btoa(String.fromCharCode(...new TextEncoder().encode(t))), base64풀기: () => new TextDecoder('utf-8', { fatal: true }).decode(Uint8Array.from(atob(t), (c) => c.charCodeAt(0))), url인코딩: () => encodeURIComponent(t), url풀기: () => decodeURIComponent(t) }[kind]();
      return out(made, m[1]);
    } catch { return [note(icons.text, '바꿀 수 없는 글입니다', m[1])]; }
  }
  const pass = q.match(/^(?:비밀번호|password)(?:\s*(?:생성|만들기))?\s*(\d{1,2})?$/i);
  if (pass) {
    const size = Math.min(64, Math.max(8, Number(pass[1] ?? 16))), set = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnpqrstuvwxyz23456789!@#$%^&*-_=+';
    return out(once('pass', () => Array.from({ length: size }, () => set[random(set.length)]).join('')), `무작위 비밀번호 ${size}자`);
  }
  if (/^(uuid|guid)$/i.test(q)) return out(once('uuid', () => crypto.randomUUID()), 'UUID');
  if (/^(주사위|dice)$/i.test(q)) return out(String(once('dice', () => random(6) + 1)), '주사위');
  if (/^동전(\s*던지기)?$/.test(q)) return out(once('coin', () => (random(2) ? '앞면' : '뒷면')), '동전 던지기');
  const range = q.match(/^(?:랜덤|무작위|random)(?:\s+(\d{1,9})(?:\s*[-~\s]\s*(\d{1,9}))?)?$/i);
  if (range) {
    const [a, b] = range[2] ? [Number(range[1]), Number(range[2])].sort((x, y) => x - y) : [1, Math.max(1, Number(range[1] ?? 100))];
    return out(String(once('range', () => a + random(b - a + 1))), `${a}부터 ${b}까지 무작위`);
  }
  const pickOne = q.match(/^(?:뽑기|골라줘)\s+(.+)$/)?.[1].split(/[,/]|\s+/).filter(Boolean);
  if (pickOne?.length > 1) return out(once('pick', () => pickOne[random(pickOne.length)]), `${pickOne.length}개 중 하나`);
  return [];
}

const EMOJI = '😀웃음 기쁨 스마일|😂웃음 눈물 ㅋㅋ|🤣웃음 폭소|😊미소 행복|😍사랑 하트눈|🥰사랑 하트|😘뽀뽀|😎선글라스 멋짐|🤔생각 고민|😅땀 민망|😭울음 슬픔|😢눈물 슬픔|😡화남 분노|😱놀람 충격|🥺부탁 애원|😴잠 졸림|🤯충격 폭발|🥳파티 축하|😷마스크 아픔|🤗포옹|🙄눈굴림|😉윙크|👍좋아요 엄지 최고|👎싫어요|👏박수|🙏감사 부탁 기도|👋안녕 인사 손|👌오케이|✌️브이|💪힘 화이팅 근육|🤝악수|👀눈|❤️하트 사랑 빨강|🧡하트 주황|💛하트 노랑|💚하트 초록|💙하트 파랑|💜하트 보라|🖤하트 검정|💔이별 하트|✨반짝 별|⭐별|🔥불|💯백점|🎉축하 파티|🎂생일 케이크|🎁선물|✅체크 완료|❌엑스 취소|⚠️경고 주의|❓물음표 질문|❗느낌표|💡전구 아이디어|📌핀 고정|📅달력 날짜|⏰시계 알람|☀️해 맑음|☁️구름|🌧️비|❄️눈송이 겨울|🌈무지개|🌸벚꽃 꽃|🎄크리스마스 트리|🐶강아지 개|🐱고양이|🐰토끼|🐻곰|🍕피자|🍔햄버거|🍗치킨|🍜라면 국수|☕커피|🍺맥주|🎮게임|🎵음악 노래|⚽축구|🚗자동차|✈️비행기 여행|🏠집|💻노트북 컴퓨터|📱휴대폰|💰돈|🚀로켓'.split('|').map((s) => { const [icon] = [...new Intl.Segmenter().segment(s)].map((x) => x.segment); return [icon, s.slice(icon.length)]; });
function emoji(q, ctx) {
  const key = q.match(/^(?:이모지|emoji)(?:\s+(.+))?$/i);
  if (!key) return [];
  return EMOJI.filter(([, names]) => !key[1] || names.includes(key[1])).slice(0, 6).map(([icon, names]) => ({ ...answer(ctx, `<span class="emoji">${icon}</span>`, `${icon} ${names.split(' ')[0]}`, '이모지', icon), tint: false, big: false }));
}

/* ---------- 웹 ---------- */
const SITES = [['유튜브', 'yt|youtube', 'https://www.youtube.com/results?search_query='], ['네이버', 'n|naver', 'https://search.naver.com/search.naver?query='], ['구글', 'g|google', 'https://www.google.com/search?q='], ['이미지', 'img', 'https://www.google.com/search?tbm=isch&q='], ['지도', 'map', 'https://map.naver.com/p/search/'], ['번역', 'tr|translate', 'https://translate.google.com/?sl=auto&tl=ko&op=translate&text='], ['사전', 'dic|dict', 'https://dict.naver.com/search.dict?dicQuery='], ['나무위키', '나무|namu', 'https://namu.wiki/Search?q='], ['위키백과', '위키|wiki', 'https://ko.wikipedia.org/w/index.php?search='], ['깃허브', 'gh|github', 'https://github.com/search?q='], ['쿠팡', 'coupang', 'https://www.coupang.com/np/search?q=']];
const openUrl = (ctx, url) => () => { ctx.done(false); invoke('open_result', { kind: 'url', value: url }); };

function web(q, ctx) {
  const list = [], [, head, rest] = q.match(/^(\S+)\s+(.+)$/) ?? [];
  const site = head && SITES.find(([name, more]) => name === head || more.split('|').includes(head.toLowerCase()));
  if (site) list.push({ icon: icons.globe, tint: true, title: site[0] === '번역' ? `“${rest}” 번역` : `${site[0]}에서 “${rest}” 찾기`, sub: new URL(site[2]).hostname, verb: '열기', run: openUrl(ctx, site[2] + encodeURIComponent(rest)) });
  // 확장자처럼 보이는 이름은 주소가 아니라 파일로 본다.
  const host = q.match(/^(?:https?:\/\/)?((?:[a-z0-9-]+\.)+([a-z]{2,}))(?::\d+)?(?:[/?#]\S*)?$/i);
  if (host && (/^https?:/i.test(q) || !/^(docx?|xlsx?|pptx?|pdf|txt|md|png|jpe?g|gif|mp[34]|zip|exe|json|js|css|html?|csv|hwpx?|py|rs)$/i.test(host[2]))) {
    list.push({ icon: icons.globe, tint: true, title: `${host[1]} 열기`, sub: '웹 주소', verb: '열기', run: openUrl(ctx, /^https?:/i.test(q) ? q : `https://${q}`) });
  }
  return list;
}

/* ---------- 빠른 명령 ---------- */
// [이름들, 아이콘, 제목, 할 일, 되돌릴 수 없으면 true]
const act = (name) => () => hooks.act(name), ms = (page) => act(`ms-settings:${page}`);
// 다른 화면을 여는 명령이면 쓰던 창으로 포커스를 되돌리지 않는다.
const opens = (title, icon) => icon === 'gear' || /설정|열기|보기|편집|기기|장치|전원 모드|네트워크|앱$|저장소|시작 프로그램|배경화면|정보/.test(title);
const COMMANDS = [
  ['잠금|화면 잠금|lock', 'lock', '화면 잠금', act('lock')], ['절전|sleep', 'moon', '절전 모드', act('sleep'), true], ['로그아웃|logout', 'power', '로그아웃', act('signout'), true],
  ['다시 시작|재부팅|재시작|restart|reboot', 'power', '컴퓨터 다시 시작', act('restart'), true], ['시스템 종료|컴퓨터 끄기|전원 끄기|shutdown', 'power', '시스템 종료', act('shutdown'), true],
  ['휴지통 비우기|trash', 'trash', '휴지통 비우기', act('trash'), true], ['다크 모드|라이트 모드|dark mode', 'moon', '다크 모드 켜기/끄기', act('dark')], ['야간 모드|night', 'moon', '야간 모드 켜기/끄기', act('night')],
  ['음소거|mute', 'muted', '소리 켜기/끄기', act('mute')], ['마이크 음소거|마이크 끄기|mic', 'mic', '마이크 켜기/끄기', act('mic')], ['와이파이 켜기|와이파이 끄기|wifi', 'wifi', 'Wi-Fi 켜기/끄기', act('wifi')], ['블루투스 켜기|블루투스 끄기', 'bluetooth', 'Bluetooth 켜기/끄기', act('bluetooth')],
  ['재생|일시정지|음악|노래|play|pause', 'music', '음악 재생/일시정지', act('media-toggle')], ['다음 곡|다음 노래|next', 'next', '다음 곡', act('media-next')], ['이전 곡|이전 노래|previous', 'prev', '이전 곡', act('media-prev')],
  ['캡처|스크린샷|screenshot', 'snip', '화면 캡처', act('snip')], ['음성 입력|받아쓰기', 'mic', '음성 입력', act('voice')],
  ['네트워크|인터넷 연결', 'ethernet', '네트워크', () => hooks.panel('net')], ['블루투스|bluetooth', 'bluetooth', 'Bluetooth 기기', () => hooks.panel('bt')], ['소리 장치|출력 장치|스피커', 'output', '소리 장치', () => hooks.panel('sound')], ['전원 모드|배터리', 'bolt', '전원 모드', () => hooks.panel('power')],
  ['알림|알림 센터', 'bell', '알림 보기', () => hooks.panel('alerts')], ['시작 화면|모든 앱', 'windows', '시작 화면 열기', () => hooks.start()], ['위젯 편집', 'grid', '위젯 편집', () => hooks.act('edit-widgets')], ['퀵패널', 'sliders', '퀵패널 열기', () => hooks.panel('main')],
  ['작업 표시줄 보기', 'bar', '작업 표시줄 10초 동안 보기', act('peek')], ['RenewDesk 종료', 'close', 'RenewDesk 종료', act('quit'), true],
  ['윈도우 업데이트|windows update', 'gear', 'Windows 업데이트', ms('windowsupdate')], ['디스플레이|해상도', 'display', '디스플레이 설정', ms('display')], ['프린터', 'gear', '프린터 설정', ms('printers')], ['마우스 설정', 'gear', '마우스 설정', ms('mousetouchpad')], ['키보드 설정|입력기|언어', 'gear', '언어와 키보드 설정', ms('regionlanguage')],
  ['프로그램 제거|앱 제거|설치된 앱', 'grid', '설치된 앱', ms('appsfeatures')], ['기본 앱|기본 브라우저', 'grid', '기본 앱 설정', ms('defaultapps')], ['저장소|저장 공간|디스크 정리', 'gear', '저장소', ms('storagesense')], ['시작 프로그램', 'bolt', '시작 프로그램', ms('startupapps')], ['개인 정보|카메라 권한', 'lock', '개인 정보 설정', ms('privacy')], ['배경화면|테마', 'display', '배경화면 바꾸기', act('open-background')], ['시스템 정보|컴퓨터 사양|사양', 'cpu', '이 컴퓨터 정보', ms('about')], ['VPN', 'lock', 'VPN 설정', ms('network-vpn')], ['글꼴|폰트', 'text', '글꼴 설정', ms('fonts')],
].map(([names, icon, title, run, danger]) => ({ names: [...new Set([...names.split('|'), title.replace(' 켜기/끄기', '')])], icon, title, run, danger }));

function commands(q, ctx) {
  const level = q.match(/^(볼륨|소리|음량|volume|밝기|brightness)\s*(\d{1,3})\s*%?$/i);
  if (level) {
    const sound = !/^(밝기|bright)/i.test(level[1]), percent = Math.min(100, Number(level[2]));
    return [[-1, { icon: sound ? icons.volume : icons.sun, tint: true, title: `${sound ? '소리' : '밝기'} ${percent}%로 맞추기`, sub: '빠른 명령', verb: '적용', run: () => { invoke(sound ? 'set_volume' : 'set_brightness', { percent }).catch(console.error); ctx.done(true); } }]];
  }
  if (q.length < 2) return [];
  const best = (names) => Math.min(...names.map((n) => score(n, q)).filter((s) => s >= 0), Infinity);
  const quick = COMMANDS.map((c) => [best(c.names), {
    icon: icons[c.icon], tint: true, title: memo.sure === c.title ? `한 번 더 누르면 ${c.title}` : c.title, sub: '빠른 명령', verb: '실행',
    // 잘못 눌러 컴퓨터가 꺼지지 않게 두 번 눌러야 한다.
    run: () => { if (c.danger && memo.sure !== c.title) { memo.sure = c.title; ctx.refresh(); return; } ctx.done(!opens(c.title, c.icon)); c.run(); },
  }]);
  const options = hooks.settings().map(({ page, title, where }) => [best([title]) + 500, { icon: icons.gear, title, sub: `RenewDesk 설정 · ${where}`, verb: '열기', run: () => { ctx.done(false); hooks.panel(page); } }]);
  return [...quick, ...options].filter(([s]) => s < Infinity);
}

/* ---------- 열린 창과 파일 ---------- */
function windows(q, ctx) {
  if (q.length < 2) return [];
  const list = later('windows', .05, () => invoke('open_windows'), ctx.refresh) ?? [];
  return list.filter((w) => score(w.title, q) >= 0).slice(0, 2).map((w) => ({ image: w.icon, icon: icons.layers, title: w.title, sub: `열린 창 · ${w.app}`, verb: '이동', run: () => { ctx.done(false); invoke('open_result', { kind: 'window', value: String(w.hwnd) }); } }));
}
function files(q, ctx) {
  const text = q.replace(/^(파일|찾기|file)\s+/i, ''), asked = text !== q;
  if (text.length < 2) return [];
  const found = later(`file ${text}`, 1, () => invoke('find_files', { query: text, limit: 8 }), ctx.refresh) ?? [];
  return found.slice(0, asked ? 8 : 3).map((f) => ({ icon: f.folder ? icons.folder : icons.file, title: f.name, sub: `${f.folder ? '폴더' : '파일'} · ${f.place}`, verb: '열기', more: ['폴더에서 보기', () => { ctx.done(false); invoke('open_result', { kind: 'folder', value: f.path }); }], run: () => { ctx.done(false); invoke('open_result', { kind: 'file', value: f.path }); } }));
}

/* ---------- 도움말 ---------- */
const HELP = [['calculator', '계산기', '(1200+350)*3'], ['calculator', '한글 금액 계산', '3억 5천만 / 12'], ['coin', '환율', '100달러'], ['ruler', '단위 변환', '32평'], ['calendar', '날짜와 디데이', '100일 뒤'], ['timer', '타이머', '타이머 10분'], ['timer', '알람', '알람 7시 30분'], ['cloud', '날씨', '부산 날씨'], ['clock', '세계 시각', '뉴욕 시간'], ['bolt', '빠른 명령', '볼륨 30'], ['globe', '사이트에서 찾기', '유튜브 재즈'], ['file', '파일 찾기', '파일 보고서'], ['text', '글자 도구', '글자수 안녕하세요'], ['text', '비밀번호 만들기', '비밀번호 16'], ['display', '색 변환', '#4c8dff'], ['bell', '이모지', '이모지 하트']];
const help = (ctx) => HELP.map(([icon, title, text]) => ({ icon: icons[icon], tint: true, title, sub: text, verb: '써 보기', run: () => ctx.fill(text) }));

/** 검색어에 대한 답. first는 맨 위, ranked는 앱과 함께 순위를 겨룰 [점수, 줄], last는 아래쪽. only면 다른 결과를 붙이지 않는다. */
export function answers(q, ctx) {
  if (memo.q !== q) memo = { q };
  if (cache.size > 300) cache.clear();
  if (/^(\?|도움말|기능|help)$/i.test(q)) return { only: help(ctx) };
  // 한/영을 잘못 두고 친 '날씨', '환율' 같은 말도 알아듣는다.
  const tries = [q, toHangul(q), toKeys(q)].filter((t, i, all) => t && all.indexOf(t) === i);
  let first = [];
  for (const t of tries) if (!first.length) first = [numbers, world, words, emoji].flatMap((f) => f(t, ctx));
  return { first: [...first, ...web(q, ctx)], ranked: commands(q, ctx), last: first.length ? [] : [...windows(q, ctx), ...files(q, ctx)] };
}
