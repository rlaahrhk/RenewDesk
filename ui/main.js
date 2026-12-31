import { icons } from './icons.js';
import { MOTION, accentOf, complete, hexRgb, isHex, textOn } from './defaults.js';
import * as switcher from './switcher.js';
import * as island from './island.js';
import * as widgets from './widgets.js';
import * as config from './settings.js';
import * as editor from './editor.js';
import * as motion from './motion.js';
import * as ai from './ai.js';
import * as github from './github.js';
import * as jump from './jump.js';
import * as media from './media.js';
import * as picker from './picker.js';
import { placeAt } from './places.js';
import * as sky from './sky.js';
import * as devices from './devices.js';
import * as start from './start.js';
import * as notices from './notices.js';
import * as tools from './tools.js';
import * as call from './call.js';
import * as chzzk from './chzzk.js';
import * as usage from './usage.js';
import * as preview from './preview.js';
import './overscroll.js';

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (s, root = document) => root.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const ZONE = 'Asia/Seoul';
const PANEL_WIDTH = 320;
// 서브모니터의 바는 이름이 bar-2, bar-3…이다. 단축키, 새 알림, 통화, 이어버드 카드는 주 모니터에서만 띄운다.
const LABEL = window.__TAURI__.window?.getCurrentWindow?.().label ?? 'bar', SUB = LABEL.startsWith('bar-');
/** 서브모니터에서는 고른 항목(weather, widgets, status)만 보인다. */
const shown = (part) => !SUB || !!settings?.[`sub_${part}`];
const showsWeather = () => settings.show_weather && shown('weather');
const forWidgets = () => (shown('widgets') ? settings : { ...settings, widget_layout: { left: [], right: [] } });
/** 퀵패널이 나오는 알약. */
const panelPill = () => $(shown('status') ? '#status' : '#island');

let settings, autostart, apps = [], tint = [], status = {}, tray = [], buds = null, claudeLinked = false, update = { step: 'off' }, defaults, version, resetting = false, glassReady = false, info = null, view = 'main', open = false, notice = '';

/* ---------- 클릭 영역과 배경 색 ---------- */
/** 배율이 다른 모니터로 옮겨도 자리를 화면 픽셀에 맞춘다. */
const setPx = () => document.documentElement.style.setProperty('--px', `${1 / devicePixelRatio}px`);
setPx();
addEventListener('resize', setPx);
let lastHits = '';
function syncHits() {
  notices.avoid();
  const k = devicePixelRatio;
  const rects = [...document.querySelectorAll('.hit')].filter((e) => !e.hidden).map((e) => {
    const r = e.getBoundingClientRect();
    return { x: Math.floor(r.x * k), y: Math.floor(r.y * k), w: Math.ceil(r.width * k), h: Math.ceil(r.height * k) };
  });
  const text = JSON.stringify(rects);
  if (text !== lastHits) { lastHits = text; invoke('set_hits', { rects }); }
  if (sendGlass()) followGlass();
}
setInterval(syncHits, 150);

// 알약 뒤 블러는 Windows가 그리므로 자리와 모양을 알려 준다. 움직이는 동안에는 프레임마다 따라간다.
// 웹 화면은 블러보다 한두 프레임 늦게 나타나므로, 최근 세 프레임이 겹치는 자리에만 두어 밖으로 새지 않게 한다.
const recent = new WeakMap();
let lastGlass = '[false,[]]', still = 0, following = false, followUntil = 0;
function glassShape(e) {
  const k = devicePixelRatio, now = e.getBoundingClientRect();
  if (!now.width) { recent.delete(e); return null; }
  const rects = [...(recent.get(e) ?? []), now].slice(-3);
  recent.set(e, rects);
  const style = getComputedStyle(e);
  // 가장자리는 0.5px 안쪽으로 둔다.
  const x = Math.max(...rects.map((r) => r.left)) * k + .5, y = Math.max(...rects.map((r) => r.top)) * k + .5;
  const w = Math.min(...rects.map((r) => r.right)) * k - .5 - x, h = Math.min(...rects.map((r) => r.bottom)) * k - .5 - y;
  return w > 0 && h > 0 ? { x, y, w, h, r: Math.min(parseFloat(style.borderTopLeftRadius) * k, w / 2, h / 2), o: Number(style.opacity) } : null;
}
function sendGlass() {
  const body = document.body.classList;
  const all = body.contains('glass') && body.contains('ready') ? document.querySelectorAll('.pill, .card') : [];
  const liquid = body.contains('liquid'), shapes = [...all].map(glassShape).filter(Boolean), text = JSON.stringify([liquid, shapes]);
  if (text === lastGlass) return false;
  lastGlass = text;
  invoke('set_glass', { shapes, liquid });
  return true;
}
function followGlass(ms = 0) {
  still = 0;
  followUntil = Math.max(followUntil, performance.now() + ms);
  if (following) return;
  following = true;
  const step = () => {
    still = sendGlass() ? 0 : still + 1;
    if (still < 5 || performance.now() < followUntil) requestAnimationFrame(step); else following = false;
  };
  step();
}
for (const type of ['pointerdown', 'pointerup']) addEventListener(type, () => requestAnimationFrame(() => followGlass()));
// 커서가 드나들며 알약이 되튀는 동안에도 블러가 따라간다.
for (const type of ['pointerover', 'pointerout']) {
  document.querySelector('#bar').addEventListener(type, (e) => {
    const pill = e.target.closest('.pill');
    if (pill && !pill.contains(e.relatedTarget)) followGlass(450);
  });
}
// 리퀴드 글라스: 커서 쪽에서 빛이 번지고, 테두리의 반짝임이 커서를 따라 돈다.
addEventListener('pointermove', (e) => {
  const glass = document.body.classList.contains('liquid') && e.target.closest?.('.pill, .card');
  if (!glass) return;
  const r = glass.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top;
  glass.style.setProperty('--gx', `${Math.round(x)}px`);
  glass.style.setProperty('--gy', `${Math.round(y)}px`);
  glass.style.setProperty('--beam', `${Math.round(110 + 70 * (x / r.width - .5))}deg`);
}, { passive: true });
const moved = () => { syncHits(); requestAnimationFrame(() => followGlass()); };
const setGlass = (on = glassReady) => { glassReady = on; document.body.classList.toggle('glass', on && !!settings?.blur); document.body.classList.toggle('liquid', on && !!settings?.blur && settings.material === 'liquid'); followGlass(); };

// 알약마다 배경색이 달라 보이지 않도록 배경화면 가장자리의 평균색 하나를 함께 쓴다.
function paintTint() {
  if (!tint.length) return;
  const mean = [0, 1, 2].map((c) => Math.round(tint.reduce((sum, t) => sum + t[c], 0) / tint.length));
  document.documentElement.style.setProperty('--tint', mean.join(' '));
  // 배경이 밝을수록 유리를 진하게 해 글자가 읽히게 한다.
  document.documentElement.style.setProperty('--lum', ((mean[0] * .2126 + mean[1] * .7152 + mean[2] * .0722) / 255).toFixed(2));
}

let accent = { color: [0, 120, 212], light: [96, 205, 255] };
// 설정에서 고른 강조색이 Windows 강조색보다 우선한다.
const accentNow = () => accentOf(settings?.accent, accent);
const colorRgb = (name) => (isHex(name) ? hexRgb(name) : name === 'windows' ? accent.color : name === 'accent' ? accentNow().color : [255, 255, 255]);
/** 흰 바탕에서도 글자가 읽힐 만큼 어둡게 한다. */
const deep = (color) => { let c = color; while (textOn(c) !== '#fff') c = c.map((v) => Math.round(v * .9)); return c; };
const windowsLight = matchMedia('(prefers-color-scheme: light)');
function paintTheme() {
  const mode = settings?.theme;
  document.documentElement.classList.toggle('light', mode === 'light' || (mode === 'windows' && windowsLight.matches));
}
windowsLight.addEventListener('change', () => { paintTheme(); paintAccent(); });
function paintAccent(a) {
  accent = a ?? accent;
  const { color, light } = accentNow(), chosen = colorRgb(settings?.slider_color), slider = document.documentElement.classList.contains('light') && chosen.every((v) => v > 235) ? [58, 57, 52] : chosen;
  const s = document.documentElement.style;
  s.setProperty('--accent', `rgb(${color})`);
  // 흰 바탕에서는 밝은 강조색과 흰 막대가 보이지 않아 어둡게 쓴다.
  const pale = document.documentElement.classList.contains('light');
  s.setProperty('--accent-light', `rgb(${pale ? deep(color) : light})`);
  s.setProperty('--on-accent', textOn(color));
  s.setProperty('--slider', `rgb(${slider})`);
  s.setProperty('--on-slider', textOn(slider));
}
const paintGlass = (percent) => document.documentElement.style.setProperty('--glass', `${percent}%`);
// 튀는 정도 0%는 넘치지 않고 멈추고, 100%는 커진 만큼의 두 배 가까이 넘쳤다가 돌아온다.
function paintHover(size, bounce) {
  const s = document.documentElement.style;
  s.setProperty('--grow', size / 100);
  s.setProperty('--kick', 1 + bounce * .028);
  // 앱 아이콘이 커지는 정도도 함께 줄인다. 기본(3.5%)보다 크게 해도 아이콘은 겹치지 않게 그대로 둔다.
  s.setProperty('--swell', Math.min(1, size / 3.5));
}
/** 설정을 바꾸면 가운데 알약이 한 번 커졌다 돌아와 느낌을 바로 보여 준다. */
function tryHover() {
  const pill = $('#island');
  clearTimeout(tryHover.timer);
  pill.classList.add('try');
  followGlass(1000);
  tryHover.timer = setTimeout(() => pill.classList.remove('try'), 520);
}

/* ---------- 바 ---------- */
function drawClock() {
  const now = new Date(), { clock_24: h24, clock_seconds, clock_month, clock_date, clock_weekday } = settings;
  const f = (o) => new Intl.DateTimeFormat('ko-KR', { timeZone: ZONE, ...o }).format(now);
  const day = clock_date && { day: 'numeric', ...(clock_month && { month: 'long' }) };
  const date = !day && !clock_weekday ? '' : f({ ...day, ...(clock_weekday && { weekday: day ? 'short' : 'long' }) }).replace(/[()]/g, '');
  const time = f({ hour: h24 ? '2-digit' : 'numeric', minute: '2-digit', ...(clock_seconds && { second: '2-digit' }), hourCycle: h24 ? 'h23' : 'h12' });
  if (`${date}|${time}` === drawClock.last) return;
  drawClock.last = `${date}|${time}`;
  $('#clock .date').textContent = date;
  $('#clock .date').hidden = !date;
  motion.digits($('#clock .time'), time);
  drawClock.html = `${date ? `<span class="date">${date}</span>` : ''}<b class="num" data-roll="${time}"></b>`;
  widgets.draw();
  island.layout();
}
function runClock() {
  // 그리다 오류가 나도 시계가 멈추지 않게 다음 차례를 먼저 잡는다.
  setTimeout(runClock, 1000 - (Date.now() % 1000));
  drawClock();
}

async function loadWeather() {
  clearTimeout(loadWeather.timer);
  drawWeather();
  if (!showsWeather()) return;
  const ok = await sky.load('weather');
  clearTimeout(loadWeather.timer);
  loadWeather.timer = setTimeout(loadWeather, ok ? settings.weather_minutes * 60e3 : 60e3);
}

function drawWeather() {
  // 가운데가 검색이나 타이머로 바뀌면 시계가 이쪽으로 옮겨온다.
  const parts = island.clockVisible() ? [] : [drawClock.html];
  const now = sky.weather()?.current;
  // 받는 중이거나 인터넷이 끊겨도 눌러 볼 수 있게 자리는 남긴다.
  if (showsWeather()) parts.push(sky.skyIcon(now?.weather_code ?? 3, now?.is_day), `<b class="num">${now ? sky.degree(now.temperature_2m, settings.temp_unit) : '–°'}</b>`);
  if (status.battery && shown('weather')) parts.push(`<b class="num">${status.battery.percent}</b><span class="battery"><i style="width:${status.battery.percent}%"></i></span>`);
  const html = parts.join('');
  const pill = $('#weather');
  if (html !== drawWeather.last && parts.length) motion.fit(pill, () => motion.morph(pill, drawWeather.last = html));
  if (pill.hidden === !!parts.length) motion.glide(widgets.pills, () => { pill.hidden = !parts.length; });
  $('#weather').title = `${settings.city} 날씨 · 눌러서 예보 보기`;
}

// 누르는 도중에 버튼이 바뀌면 클릭이 사라지므로 기존 버튼을 재사용한다.
function drawApps() {
  const box = $('#apps');
  if (!box.firstChild) box.innerHTML = `<button class="app" data-act="start" title="시작">${icons.start}</button>`;
  motion.fit(box, () => motion.glide(() => box.querySelectorAll('[data-app]'), () => placeApps(box), box));
  requestAnimationFrame(syncHits);
}
function placeApps(box) {
  const old = new Map([...box.querySelectorAll('[data-app]')].map((b) => [b.dataset.app, b]));
  apps.forEach((a, i) => {
    let b = old.get(a.id);
    old.delete(a.id);
    if (!b) {
      b = document.createElement('button');
      b.dataset.app = a.id;
    }
    // 처음에 읽지 못한 아이콘이 나중에 올 수 있다.
    const face = a.icon ?? a.name;
    if (b.face !== face) { b.face = face; b.mark = null; b.innerHTML = a.icon ? `<img src="${a.icon}" alt="" draggable="false">` : `<b>${esc(a.name[0])}</b>`; }
    if ((b.mark ?? null) !== (a.badge ?? null)) {
      b.mark = a.badge;
      b.querySelector('.badge')?.remove();
      if (a.badge) { b.insertAdjacentHTML('beforeend', `<img class="badge" src="${a.badge}" alt="" draggable="false">`); motion.pop(b.lastElementChild); }
    }
    // 미리보기가 뜨는 앱에는 이름표가 겹치지 않게 한다.
    b.title = a.windows.length && settings?.app_preview ? '' : a.name;
    b.setAttribute('aria-label', a.name);
    b.className = `app ${a.windows.length ? 'running' : ''} ${a.active ? 'active' : ''}`;
    if (box.children[i + 1] !== b) box.insertBefore(b, box.children[i + 1] ?? null);
  });
  old.forEach(motion.leave);
}

const networkIcon = () => (!status.network ? icons.offline : status.wifi ? icons.wifi : icons.ethernet);
const volumeIcon = () => (status.muted || !status.volume ? icons.muted : icons.volume);

const updating = () => ['downloading', 'installing'].includes(update.step);
/** 새 버전이 있으면 아이콘과 안내를 3초씩 번갈아 보이고(island.js의 flip), 받는 동안에는 진행률을 보인다. */
function drawStatus() {
  const pill = $('#status'), marks = networkIcon() + volumeIcon(), news = config.hasUpdate(update);
  const say = news ? '업데이트가 있습니다' : `업데이트 중…${update.percent == null ? '' : `<b class="num">${update.percent}%</b>`}`;
  motion.fit(pill, () => {
    pill.classList.toggle('news', news);
    motion.morph(pill, news || updating() ? `${news ? `<span class="s-marks">${marks}</span>` : ''}<span class="s-news">${icons.download}${say}</span>` : marks);
  });
}

async function loadStatus() {
  try {
    if (!open && !shown('status') && !shown('weather')) return;
    const next = await invoke('status');
    if (dragging === 'volume') next.volume = status.volume;
    if (JSON.stringify(next) !== JSON.stringify(status)) {
      status = next;
      drawStatus();
      drawWeather();
      if (open && !dragging && (view === 'main' || devices.has(view))) drawPanel();
    }
  } finally {
    clearTimeout(loadStatus.timer);
    loadStatus.timer = setTimeout(loadStatus, open ? 1000 : 3000);
  }
}

/* ---------- 퀵패널 ---------- */
const face = `<svg class="face" viewBox="0 0 32 32" aria-hidden="true"><rect y="2" width="32" height="30" rx="13" fill="var(--accent)" opacity=".6"/><rect width="32" height="29" rx="13" fill="var(--accent)"/><circle cx="10.500" cy="14" r="4.600" fill="#fff"/><circle cx="21.500" cy="14" r="4.600" fill="#fff"/><circle cx="11.500" cy="14" r="2.300"/><circle cx="20.500" cy="14" r="2.300"/></svg>`;

const avatar = () => (info.avatar ? `<img class="face" src="${info.avatar}" alt="" draggable="false">` : face);

const tile = (act, go, icon, title, sub, on) => `<div class="tile ${on ? 'on' : ''}">
  <button class="main" ${devices.has(act) ? 'data-view' : 'data-act'}="${act}" title="${title}${sub ? `&#10;${esc(sub)}` : ''}" aria-pressed="${!!on}"><i>${icon}</i><span><b>${title}</b>${sub ? `<span class="sub">${esc(sub)}</span>` : ''}</span></button>
  <button class="go" data-view="${go}" title="${title} 자세히">${icons.chevron}</button></div>`;

/** 퀵패널 첫 화면의 세로 막대 */
const slider = (id, icon, value, label) => `<div class="slider tall">
  <div class="track" data-slider="${id}"><i style="height:${value}%"></i>
  <button ${id === 'volume' ? 'data-act="mute" title="음소거"' : `tabindex="-1" title="${label}"`}>${icon}</button></div>
  <button class="num" data-level="${id}" title="눌러서 값 입력">${value}</button></div>`;

/** 소리 화면의 가로 막대. press는 아이콘을 누르면 할 일. */
const wide = (id, icon, value, label, press) => `<div class="slider">
  <div class="track ${value < 12 ? 'low' : ''}" data-slider="${id}"><i style="width:${value}%"></i>
  <button ${press ?? (id === 'volume' ? 'data-act="mute" title="음소거"' : `tabindex="-1" title="${label}"`)}>${icon}</button></div>
  <button class="num" data-level="${id}" title="눌러서 값 입력">${value}</button></div>`;

const quick = (act, icon, label, on) => `<button ${devices.has(act) ? 'data-view' : 'data-act'}="${act}" class="${on ? 'on' : ''}">${icon}<span>${label}</span></button>`;

function remaining(b) {
  if (b.charging) return '충전 중';
  if (b.minutes == null) return '사용 중';
  return `${Math.floor(b.minutes / 60)}시간 ${b.minutes % 60}분 남음`;
}

const budsLevels = () => (buds ? [['L', buds.left], ['R', buds.right], ['케이스', buds.case], ['잔량', buds.single]].filter(([, v]) => v != null).map(([n, v]) => `${n} ${v}`).join(' · ') : '');

function mainView() {
  const date = new Intl.DateTimeFormat('ko-KR', { timeZone: ZONE, month: 'long', day: 'numeric', weekday: 'long' }).format(new Date());
  const wifi = info.wifi_on != null;
  const net = wifi
    ? tile('wifi', 'net', icons.wifi, 'Wi-Fi', status.wifi ? status.network : info.wifi_on ? '연결 안 됨' : '꺼짐', info.wifi_on)
    : tile('net', 'net', networkIcon(), '이더넷', status.network === '이더넷' ? '연결됨' : status.network ?? '연결 안 됨', !!status.network);
  const levels = budsLevels(), shows = (id) => !settings.panel_hidden.includes(id);
  const bt = tile('bluetooth', 'bt', icons.bluetooth, esc(info.bluetooth_on && buds ? buds.name : 'Bluetooth'),
    info.bluetooth_on == null ? '사용할 수 없음' : !info.bluetooth_on ? '꺼짐' : buds ? levels || '연결됨' : info.bluetooth_device, info.bluetooth_on);
  const b = status.battery;
  const buttons = [['mic', 'mic', status.mic_muted ? icons.micOff : icons.mic, '마이크'], ['snip', 'snip', icons.snip, '캡처'], ['night', 'night', icons.moon, '야간', info.night], ['output', 'sound', icons.output, '소리'], ['power', 'power', icons.bolt, '전원'], ['lock', 'lock', icons.lock, '잠금']]
    .filter(([id]) => shows(id)).map(([, ...rest]) => quick(...rest)).join('');
  return `<div class="head"><button class="avatar" data-view="settings" title="프로필 사진 바꾸기">${avatar()}</button><div class="who"><b>${esc(info.user)}</b><span>${date}</span></div>
      <button class="round ${info.dark ? 'on' : ''}" data-act="dark" title="Windows 다크 모드">${icons.moon}</button>
      <button class="round bell" data-view="alerts" title="알림 ${notices.count()}개">${icons.bell}${notices.count() ? '<em></em>' : ''}</button>
      <button class="round" data-view="settings" title="설정">${icons.gear}</button></div>
    <div class="controls"><div class="tiles">${net}${bt}</div>
    ${info.brightness == null || !shows('brightness') ? '' : slider('brightness', icons.sun, info.brightness, '밝기')}
    ${status.volume == null || !shows('volume') ? '' : slider('volume', volumeIcon(), status.muted ? 0 : status.volume, '소리')}</div>
    ${b && shows('battery') ? `<div class="power"><div class="text"><b>${b.percent}%</b><span class="sub">${remaining(b)}</span></div>
      <div class="meter"><i style="width:${b.percent}%"></i></div><button data-view="power">${icons.leaf}전원 모드</button></div>` : ''}
    ${buttons ? `<div class="quick">${buttons}</div>` : ''}
    ${tray.length && shows('tray') ? `<div class="tray"><span class="sub">트레이</span><div>${tray.map((t) => `<button data-tray="${esc(t.id)}" title="${esc(t.tip)}"><img src="${t.image}" alt="${esc(t.tip)}" draggable="false"></button>`).join('')}</div></div>` : ''}
    ${shows('windows') ? `<button class="native" data-act="open-quick">${icons.windows}<span>Windows 퀵패널 열기</span>${icons.chevron}</button>` : ''}
    ${notice ? `<div class="notice" role="alert">${esc(notice)}</div>` : ''}`;
}

const setView = () => (view === 'main' ? mainView() : view === 'alerts' ? notices.render(config.head('main', '알림'), notice ? `<div class="notice" role="alert">${esc(notice)}</div>` : '') : devices.has(view) ? devices.render(view, { status, info, buds, levels: budsLevels(), notice, slider: wide }) : config.render(view, { settings, autostart, claudeLinked, links: widgets.links(), chzzk: chzzk.current(), update, info, buds, levels: budsLevels(), notice, resetting, version, avatar: avatar(), rgb: colorRgb }));

const isTop = () => settings.position === 'top';

function placePanel(expanded) {
  requestAnimationFrame(() => followGlass());
  const p = $('#panel').style, from = panelPill().getBoundingClientRect();
  if (!expanded) {
    Object.assign(p, { left: `${from.x}px`, top: `${from.y}px`, width: `${from.width}px`, height: `${from.height}px` });
    drawUpdate(null);
    return;
  }
  const h = $('#panel-body').offsetHeight;
  const left = Math.min(innerWidth - PANEL_WIDTH - 10, Math.max(10, from.x + from.width / 2 - PANEL_WIDTH / 2));
  const top = isTop() ? from.bottom + 8 : from.y - 8 - h;
  Object.assign(p, { left: `${left}px`, top: `${top}px`, width: `${PANEL_WIDTH}px`, height: `${h}px` });
  drawUpdate({ left, top, height: h });
}

/* 퀵패널 위(바가 위쪽이면 아래)에 뜨는 업데이트 카드. at은 퀵패널이 펼쳐진 자리이고, 없으면 닫는다. */
function drawUpdate(at) {
  const card = $('#update-card'), news = config.hasUpdate(update);
  let show = !!at && view === 'main' && (news || updating());
  if (show) {
    clearTimeout(drawUpdate.timer);
    card.hidden = false;
    const [title, sub] = news ? (update.error ? ['업데이트하지 못했습니다', update.error] : ['업데이트가 있습니다', `새 버전 ${update.version}`])
      : ['업데이트 중…', update.step === 'installing' ? '설치하는 중입니다. 잠시 뒤 다시 열립니다.' : `새 버전 ${update.version} 다운로드 중`];
    motion.morph(card, `<div class="u-line"><i>${icons.download}</i><div class="u-text"><b>${title}</b><span class="sub">${esc(sub)}</span></div>
      ${news ? `<button data-act="update-install">${update.error ? '다시 시도' : '업데이트'}</button>` : update.percent == null ? '' : `<b class="num">${update.percent}%</b>`}</div>
      ${news ? '' : `<div class="u-meter${update.percent == null ? ' wait' : ''}"><i style="width:${update.percent ?? 100}%"></i></div>`}`);
    const h = card.offsetHeight, top = isTop() ? at.top + at.height + 8 : at.top - 8 - h;
    // 설정처럼 긴 화면이라 자리가 없으면 띄우지 않는다.
    show = top >= 6 && top + h <= innerHeight - 6;
    Object.assign(card.style, { left: `${at.left}px`, top: `${top}px` });
    card.offsetWidth;
  }
  if (!show && !card.hidden) { clearTimeout(drawUpdate.timer); drawUpdate.timer = setTimeout(() => { card.hidden = true; syncHits(); }, 200); }
  card.classList.toggle('open', show);
}

const scrolls = new Map();
function drawPanel() {
  if (!info || config.dragging() || typed) return;
  if (open) devices.enter(view);
  const body = $('#panel-body'), old = $('.scroll', body), before = drawPanel.view;
  if (old) scrolls.set(before, old.scrollTop);
  // 안쪽으로 들어갈 때는 맨 위에서, 뒤로 나올 때는 보던 자리에서 시작한다.
  if (depth(view) > depth(before)) scrolls.delete(view);
  if (open && view === before) { redraw(body); placePanel(true); return; }
  body.innerHTML = setView();
  const scroll = $('.scroll', body);
  if (scroll) scroll.scrollTop = scrolls.get(view) ?? 0;
  if (open) {
    // 처음 열 때는 아래에서, 화면을 옮길 때는 옆에서 차례로 들어온다.
    const from = !before ? 0 : depth(view) > depth(before) ? 26 : -26;
    const parts = [...body.children].flatMap((e) => (e === scroll ? [...e.children] : [e]));
    motion.stagger(parts, (e, delay) => motion.rise(e, delay, before ? 0 : 14, from));
    for (const bar of body.querySelectorAll('.slider:not(.tall) .track > i, .meter > i')) motion.grow(bar, 120);
  }
  drawPanel.view = view;
  if (open) placePanel(true);
}
/** 같은 화면은 달라진 곳만 고쳐 스위치와 막대가 이어서 움직이게 한다. */
function redraw(body) {
  const picked = () => new Map([...body.querySelectorAll('.segment [aria-checked=true]')].map((b) => [b.dataset.pick, b]));
  const old = picked();
  motion.morph(body, setView());
  for (const [key, b] of picked()) motion.slide(old.get(key), b);
}
const depth = (v) => (!v || v === 'main' ? 0 : v === 'settings' || v === 'alerts' || devices.has(v) ? 1 : v.includes('/') || v === 'lyrics_src' ? 3 : 2);

async function openPanel(next = 'main') {
  preview.close();
  closeCards();
  island.close(false);
  hideMenu();
  view = next; notice = ''; resetting = false; drawPanel.view = null;
  const panel = $('#panel');
  clearTimeout(closePanel.timer);
  if (!info) info = await invoke('panel');
  open = true;
  panel.hidden = false;
  if (!panel.classList.contains('open')) { placePanel(false); panel.offsetWidth; }
  panel.classList.add('open');
  $('#status').setAttribute('aria-expanded', 'true');
  drawPanel();
  loadStatus();
  info = await invoke('panel');
  if (open && !dragging) drawPanel();
}

function closePanel() {
  if (!open) return;
  typed?.blur();
  open = false;
  devices.enter(null);
  $('#panel').classList.remove('open');
  $('#status').setAttribute('aria-expanded', 'false');
  placePanel(false);
  closePanel.timer = setTimeout(() => { $('#panel').hidden = true; syncHits(); }, 380);
}

/* ---------- 슬라이더 ---------- */
let dragging = null;
const pending = {};
// 장치가 느리면 마지막 값만 보낸다.
async function send(kind, percent) {
  if (pending[kind]) { pending[kind].next = percent; return; }
  pending[kind] = {};
  try {
    if (kind === 'volume' || kind === 'brightness') await invoke(`set_${kind}`, { percent });
    else await invoke('device_action', { name: 'level', id: kind, value: String(percent) });
  }
  catch (e) { notice = String(e); }
  const { next } = pending[kind];
  pending[kind] = null;
  if (next !== undefined) send(kind, next);
}

/** 막대로 고르거나 숫자로 적은 값을 화면 자료에 적고 장치에 보낸다. */
function setLevel(kind, v) {
  if (kind === 'volume') { status.volume = v; status.muted = v === 0; }
  else if (kind === 'brightness') info.brightness = v;
  else devices.setLevel(kind, v);
  send(kind, v);
}

/* 막대 옆 숫자를 누르면 그 자리에 값을 적는다. Enter나 다른 곳을 누르면 적용하고, Esc는 되돌린다. */
let typed = null;
async function typeLevel(button) {
  const kind = button.dataset.level, input = document.createElement('input');
  Object.assign(input, { type: 'text', inputMode: 'numeric', maxLength: 3, className: 'num', value: button.textContent, ariaLabel: '값 입력 (0~100)' });
  const done = (apply, restore) => {
    if (typed !== input) return;
    typed = null;
    const v = Math.min(100, parseInt(input.value, 10));
    input.replaceWith(button);
    if (apply && v >= 0 && input.value !== button.textContent) { button.textContent = v; setLevel(kind, v); }
    island.typing(false, restore);
    if (open) drawPanel();
  };
  input.addEventListener('input', () => { input.value = input.value.replace(/\D/g, ''); });
  input.addEventListener('keydown', (e) => {
    if (e.key !== 'Enter' && e.key !== 'Escape') return;
    e.stopPropagation();
    done(e.key === 'Enter', true);
  });
  input.addEventListener('blur', () => done(true, false));
  typed = input;
  button.replaceWith(input);
  await island.typing(true);
  input.focus();
  input.select();
}
$('#panel').addEventListener('click', (e) => { const b = e.target.closest('[data-level]'); if (b) typeLevel(b); });

const calm = matchMedia('(prefers-reduced-motion: reduce)');
const calmNow = () => calm.matches || !!settings?.calm;
const stiff = () => calmNow() || !settings.slider_spring;
$('#panel').addEventListener('pointerdown', (e) => {
  const track = e.target.closest('.track');
  if (!track || e.target.closest('[data-act], [data-dev], .tall button')) return;
  const kind = track.dataset.slider, fill = $('i', track), rect = track.getBoundingClientRect(), tall = !!track.closest('.tall'), length = tall ? 'height' : 'width';
  let x = parseFloat(fill.style[length]), v = 0, target = x, held = true, last = performance.now();
  dragging = kind;
  track.setPointerCapture(e.pointerId);
  track.classList.add('grab', 'live');
  fill.getAnimations().forEach((a) => a.cancel());

  const move = (ev) => {
    const at = tall ? (rect.bottom - ev.clientY) / rect.height : (ev.clientX - rect.x) / rect.width;
    target = Math.round(Math.max(0, Math.min(1, at)) * 100);
    // 끝을 넘겨 끌수록 점점 덜 늘어난다.
    const over = at < 0 ? -at : Math.max(0, at - 1);
    const stretch = stiff() ? 0 : .045 * (1 - 1 / (1 + over * 2.5));
    track.style.transformOrigin = tall ? (at < 0 ? 'top' : 'bottom') : at < 0 ? 'right' : 'left';
    const long = 1 + stretch, thin = 1 - stretch * 2.5;
    track.style.transform = tall ? `scale(${thin}, ${long})` : `scale(${long}, ${thin})`;
    track.nextElementSibling.textContent = target;
    setLevel(kind, target);
  };
  // 감쇠가 약한 스프링: 목표를 살짝 넘었다가 돌아온다. 실제 값은 바로 반영된다.
  const step = (now) => {
    for (let left = Math.min(.05, (now - last) / 1000); left > 0; left -= .004) {
      const dt = Math.min(.004, left);
      v += ((target - x) * 420 - v * 19) * dt;
      x += v * dt;
    }
    last = now;
    const still = Math.abs(target - x) < .1 && Math.abs(v) < 1;
    if (still || stiff()) { x = target; v = 0; }
    fill.style[length] = `${Math.max(0, x)}%`;
    track.classList.toggle('low', x < 12);
    if (held || !(still || stiff())) requestAnimationFrame(step);
    else { track.classList.remove('live'); if (dragging === kind) dragging = null; }
  };
  const end = () => {
    held = false;
    track.removeEventListener('pointermove', move);
    track.classList.remove('grab');
    track.style.transform = '';
  };
  move(e);
  requestAnimationFrame(step);
  track.addEventListener('pointermove', move);
  track.addEventListener('pointerup', end, { once: true });
  track.addEventListener('pointercancel', end, { once: true });
});

/* ---------- 메뉴 ---------- */
function showMenu(anchor, items, keep, note) {
  const html = items.map(([label, , now], i) => `<button role="menuitem" data-item="${i}" class="${now ? 'now' : ''}">${label}</button>`).join('') + (note ? `<p class="note">${note}</p>` : '');
  placeMenu(anchor, html, (t) => { const i = t.closest('[data-item]')?.dataset.item; if (i != null) { hideMenu(); items[i][1](); } }, keep);
}
/** html이 null이면 내용은 두고 자리만 다시 잡는다. again: 열린 메뉴 안에서 화면만 바꾼다. */
function placeMenu(anchor, html, click, keep, again) {
  preview.close();
  if (!keep) closeCards();
  const m = $('#menu');
  // 블러는 창 뒤만 흐리므로, 시작 화면 위에 겹치는 메뉴는 비치지 않게 한다.
  m.classList.toggle('solid', !!keep);
  if (html != null) m.innerHTML = html;
  m.onclick = (e) => click(e.target);
  clearTimeout(hideMenu.timer);
  m.classList.remove('closing');
  m.hidden = false;
  const a = anchor.getBoundingClientRect(), r = { w: m.offsetWidth, h: m.offsetHeight };
  m.style.left = `${Math.max(10, Math.min(innerWidth - r.w - 10, a.x + a.width / 2 - r.w / 2))}px`;
  // 바에서 먼 쪽으로 펴되, 자리가 모자라면 반대쪽으로 펴서 창 밖으로 잘리지 않게 한다.
  const under = a.bottom + 8, over = a.y - 8 - r.h, fits = { under: under + r.h <= innerHeight - 10, over: over >= 10 };
  const down = isTop() ? fits.under || !fits.over : !fits.over && fits.under;
  m.style.top = `${Math.max(10, Math.min(innerHeight - r.h - 10, down ? under : over))}px`;
  m.style.transformOrigin = down ? 'top' : 'bottom';
  if (!again) motion.stagger(m.children, (e, delay) => motion.rise(e, delay, down ? -8 : 8), 16);
  moved();
}
function hideMenu() {
  jump.cancel();
  const m = $('#menu');
  if (m.hidden || m.classList.contains('closing')) return;
  m.classList.add('closing');
  hideMenu.timer = setTimeout(() => { m.hidden = true; m.classList.remove('closing'); moved(); }, calmNow() ? 0 : 130);
  moved();
}

document.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  if (jump.context(e.target) || e.target.closest('#menu')) return;
  const icon = e.target.closest('[data-tray]');
  // 앱의 메뉴를 부를 방법을 아직 받지 못한 아이콘은 여는 것만 할 수 있다. 앱을 다시 켜면 받고, 그 뒤로는 기억한다.
  if (icon && tray.find((t) => t.id === icon.dataset.tray)?.stand_in) { showMenu(icon, [['열기', () => invoke('tray_click', { id: icon.dataset.tray, button: 'left' })]], true, '이 앱을 완전히 종료했다가 다시 켜면 앱의 메뉴가 나옵니다.'); return; }
  if (icon) { invoke('tray_click', { id: icon.dataset.tray, button: 'right' }); return; }
  const more = island.moreOf(e.target);
  if (more) { showMenu(e.target.closest('.result'), [more], true); return; }
  if (e.target.closest('#call')) { closePanel(); showMenu($('#call'), call.menu()); return; }
  if (e.target.closest('#start')) { start.menu(e.target); return; }
  const button = e.target.closest('[data-app]');
  if (button) {
    closePanel();
    preview.close();
    hideMenu();
    jump.open(button, apps.find((a) => a.id === button.dataset.app), e.shiftKey);
  } else if (e.target.closest('.pill') && !e.target.closest('#search')) {
    closePanel();
    showMenu(e.target.closest('.pill'), [...(shown('widgets') ? [['위젯 편집', openEditor]] : []), ['알림 보기', () => openPanel('alerts')], ['RenewDesk 설정', () => openPanel('settings')], ['Windows 설정', () => act('open-settings')], ['작업 표시줄 10초 동안 보기', () => act('peek')], ['RenewDesk 종료', () => act('quit')]]);
  }
});

/* ---------- 동작 ---------- */
const CLOSES = /^(open-|github-connect$|chzzk-connect$|snip|lock|peek|quit)/;
async function act(name) {
  notice = '';
  if (name === 'clear-notices') { notices.clear(); return; }
  if (name === 'edit-widgets') { openEditor(); return; }
  if (name === 'start' && settings.own_start) { start.toggle(); return; }
  if (name === 'start-import') {
    // 가져온 결과를 바로 볼 수 있게 시작 화면을 연다.
    try { await start.importPins(); start.toggle(); } catch (e) { notice = String(e); drawPanel(); }
    return;
  }
  if (name === 'chzzk-try') { closePanel(); chzzk.preview(); return; }
  if (name === 'chzzk-connect') {
    chzzk.close();
    // 연결하면 바에 바로 보이도록, 빼 둔 위젯을 오른쪽 끝에 넣는다.
    store((now) => (widgets.unused(now.widget_layout).includes('chzzk') ? { widget_layout: { ...now.widget_layout, right: [...now.widget_layout.right, 'chzzk'] } } : {}));
  }
  if (CLOSES.test(name)) closePanel();
  try { await invoke('act', { name }); } catch (e) { notice = String(e); }
  // 파일 선택 창을 누르는 동안 패널이 닫히므로 다시 연다.
  if (name === 'avatar-pick' && !open) { const error = notice; await openPanel('settings'); notice = error; drawPanel(); return; }
  if (!open) return;
  info = await invoke('panel');
  await loadStatus();
  if (devices.has(view)) devices.refresh();
  drawPanel();
}

/** 값이 없으면 켜고 끄는 항목으로 보고 뒤집는다. "목록:이름"은 목록에 넣고 뺀다. */
async function save(key, value) {
  const [list, id] = key.split(':');
  notice = '';
  if (key === 'claude') {
    try { await invoke('link_claude', { on: !claudeLinked }); claudeLinked = !claudeLinked; } catch (e) { notice = String(e); }
    drawPanel();
    return;
  }
  if (key === 'motion') { await store(MOTION[value]); if (value !== 'off') tryHover(); }
  else if (key === 'autostart') await store({}, true);
  else if (id) await store((now) => ({ [list]: now[list].includes(id) ? now[list].filter((x) => x !== id) : [...now[list], id] }));
  else await store((now) => ({ [key]: value ?? !now[key] }));
  if (key === 'timer_sound' && !notice) invoke('timer_action', { action: 'preview', ms: 0 });
}

/** 바꿀 값(또는 지금 설정으로 그 값을 만드는 함수)만 받는다. 잇따라 바꿔도 앞의 것이 지워지지 않게 차례로 저장한다. */
let storing = Promise.resolve();
const store = (change, flip = false) => (storing = storing.then(() => commit(change, flip)).catch(console.error));
async function commit(change, flip) {
  const old = settings, next = { ...old, ...(typeof change === 'function' ? change(old) : change) }, auto = flip ? !autostart : autostart;
  try {
    await invoke('save_settings', { value: next, autostart: auto });
    settings = next; autostart = auto;
  } catch (e) { notice = String(e); }
  apply(old);
  if (old.position !== settings.position) closePanel();
  drawPanel();
}

/** 설정을 화면에 반영한다. old는 바뀌기 전 설정. */
function apply(old) {
  const root = document.documentElement;
  root.classList.toggle('top', isTop());
  root.dataset.toasts = settings.toast_side;
  root.classList.toggle('calm', settings.calm);
  root.classList.toggle('no-dots', !settings.show_dots);
  root.style.setProperty('--app-icon', `${settings.app_icon}px`);
  paintTheme();
  paintAccent();
  paintGlass(settings.glass);
  paintHover(settings.hover_size, settings.hover_bounce);
  root.style.setProperty('--lively', settings.open_bounce / 100);
  setGlass();
  $('#apps').hidden = !settings.show_apps;
  $('#status').hidden = !shown('status');
  drawApps();
  $('#apps [data-act=start]').hidden = !settings.show_start;
  drawClock();
  call.draw();
  widgets.draw(forWidgets());
  island.layout();
  if (!old || ['latitude', 'longitude', 'show_weather', 'sub_weather', 'weather_minutes'].some((k) => old[k] !== settings[k])) {
    loadWeather();
  }
  if (!old || ['auto_city', 'show_weather'].some((k) => old[k] !== settings[k])) locate();
  drawWeather();
  if (old && old.position !== settings.position) enterBar();
}

/** 알약이 가운데부터 바깥으로 차례로 올라온다. */
function enterBar() {
  const pills = [...widgets.pills()].filter((e) => e.offsetWidth), middle = pills.indexOf($('#island'));
  pills.forEach((e, i) => motion.rise(e, settings.one_by_one ? Math.abs(i - middle) * 45 : 0, isTop() ? -30 : 30));
}

/** 위젯을 누르면 뜨는 카드: 알약 → [카드 요소, 여닫기]. */
const POPS = { 'weather': ['sky', (t) => sky.toggle('weather', t), sky.sky.close], 'w-world': ['zone', (t) => sky.toggle('world', t), sky.zone.close], 'call': ['call-card', null, call.close], 'w-media': ['media', media.open, media.close], 'w-ai': ['ai', ai.toggle, ai.close], 'w-github': ['gh-activity', (t) => github.toggle(github.activity, t), github.activity.close], 'w-pulls': ['gh-pulls', (t) => github.toggle(github.pulls, t), github.pulls.close], 'w-chzzk': ['chzzk', chzzk.toggle, chzzk.close], ...Object.fromEntries(['w-system', 'w-memory', 'w-cpu'].map((id) => [id, ['usage', usage.toggle, usage.close]])) };
/** 카드와, 그 카드를 여는 알약 모두 */
const around = (card) => [`#${card}`, ...Object.keys(POPS).filter((pill) => POPS[pill][0] === card).map((pill) => `#${pill}`)].join();
const closeCards = () => { preview.close(); editor.close(); for (const [, , close] of Object.values(POPS)) close(); picker.close(); start.close(); };

function openEditor() {
  closeCards();
  closePanel(); hideMenu(); island.close(false);
  editor.open();
}

/** 도시 고르기. then은 고른 뒤 돌아갈 화면을 여는 함수. */
function pickCity(kind, anchor, then) {
  closePanel(); hideMenu(); island.close(false); closeCards();
  picker.open(kind, anchor, then);
}
const saveCity = (kind, { name, region, lat, lon, zone }) => store(kind === 'world' ? { world_zone: zone, world_city: { name, region, lat, lon, zone } } : { city: name, city_region: region, city_zone: zone, latitude: lat, longitude: lon, auto_city: false });

/* ---------- 날씨 위치 자동 인식 ---------- */
const LOST = { off: 'Windows 위치 서비스가 꺼져 있습니다. 설정 → 날씨 → Windows 위치 설정에서 켜 주세요.', lost: '현재 위치를 찾지 못했습니다. 5분 뒤에 다시 찾습니다.' };
/** 켜져 있는 동안 30분마다 지금 있는 동네로 날씨 지역을 바꾼다. */
async function locate() {
  clearTimeout(locate.timer);
  // 찾은 동네는 설정으로 저장되어 다른 바에도 전해지므로 주 모니터의 바만 찾는다.
  if (SUB) return;
  const mine = locate.turn = {}, on = () => settings.auto_city && settings.show_weather && locate.turn === mine;
  locate.error = '';
  if (!on()) return;
  let wait = 30;
  try {
    const { name, region, lat, lon, zone } = await placeAt(await invoke('locate'));
    if (!on()) return;
    if (name !== settings.city || lat !== settings.latitude || lon !== settings.longitude) await store({ city: name, city_region: region, city_zone: zone, latitude: lat, longitude: lon });
  } catch (e) {
    if (!on()) return;
    locate.error = LOST[e] ?? LOST.lost;
    wait = 5;
    if (open && view.startsWith('weather')) { notice = locate.error; drawPanel(); }
  }
  sky.refresh();
  locate.timer = setTimeout(locate, wait * 60e3);
}


async function reset() {
  if (!resetting) { resetting = true; drawPanel(); return; }
  resetting = false; notice = '';
  await store({ ...config.DEFAULTS, ...defaults });
}

document.addEventListener('input', (e) => {
  const key = e.target.dataset?.range;
  if (!key) return;
  e.target.parentElement.querySelector('b').textContent = e.target.value + e.target.dataset.unit;
  if (key === 'glass') paintGlass(e.target.value);
  if (key.startsWith('hover_')) { const now = { ...settings, [key]: e.target.value }; paintHover(now.hover_size, now.hover_bounce); tryHover(); }
});
document.addEventListener('change', (e) => { if (e.target.dataset?.range) save(e.target.dataset.range, Number(e.target.value)); });

document.addEventListener('dblclick', (e) => {
  const icon = e.target.closest('[data-tray]');
  if (icon) invoke('tray_click', { id: icon.dataset.tray, button: 'double' });
});

document.addEventListener('click', (e) => {
  if (!e.composedPath().some((n) => n.id === 'menu')) hideMenu();
  for (const [card, , close] of Object.values(POPS)) if (!e.target.closest(around(card))) close();
  // 시작 화면은 누른 단추를 그 자리에서 다시 그리기도 하므로, 지금 위치가 아니라 누를 때의 경로로 안쪽인지 본다.
  if (!e.composedPath().some((n) => n.matches?.('#start, #menu, [data-act=start]'))) start.close();
  if (!e.composedPath().some((n) => n.matches?.('#city, [data-city], [data-place]'))) picker.close();
  const t = e.target.closest('[data-app], [data-act], [data-dev], [data-view], [data-set], [data-pick], [data-reset], [data-tray], [data-city], [data-place], [data-locate], #status, #clock, #weather, #w-world, #w-ai, #w-github, #w-pulls, #w-chzzk, #w-media, #w-system, #w-memory, #w-cpu');
  if (!t) return;
  if (t.dataset.app) { preview.close(); motion.bounce(t.firstElementChild); closePanel(); invoke('app_action', { id: t.dataset.app, action: 'activate' }); }
  else if (t.dataset.tray) { if (e.detail < 2) invoke('tray_click', { id: t.dataset.tray, button: 'left' }); }
  else if (t.dataset.act) { if (t.dataset.act === 'start') motion.bounce(t.firstElementChild); act(t.dataset.act); }
  else if (t.dataset.dev) devices.click(t);
  else if (t.dataset.view) { view = t.dataset.view; notice = ''; resetting = false; drawPanel(); }
  else if (t.dataset.set) save(t.dataset.set);
  else if (t.dataset.pick) save(t.dataset.pick, config.optionValue(t.dataset.pick, t.dataset.at));
  else if (t.dataset.reset != null) reset();
  else if (t.dataset.locate != null) save('auto_city', true);
  else if (t.id === 'status') {
    // 안내 글씨가 보일 때 누르면 바로 업데이트하고, 아이콘이 보일 때 누르면 퀵패널만 연다.
    const news = $('#status.news .s-news');
    if (!open && news && getComputedStyle(news).opacity > .5) act('update-install');
    open ? closePanel() : openPanel();
  }
  else if (t.id === 'clock') island.openSearch();
  else if (POPS[t.id]) { closePanel(); editor.close(); POPS[t.id][1](t); }
  else if (t.dataset.city) { const page = view; pickCity(t.dataset.city, panelPill(), () => openPanel(page)); }
  // 카드에서 바꾸면 고른 뒤 그 카드로 돌아온다.
  else if (t.dataset.place) { const kind = t.dataset.place, pill = $(kind === 'world' ? '#w-world' : '#weather'); pickCity(kind, pill, () => sky.toggle(kind, pill)); }
});

/* ---------- 시작 ---------- */
motion.setup({ calm: calmNow, lively: () => (settings?.open_bounce ?? 100) / 100, together: () => settings?.one_by_one === false, follow: (ms) => requestAnimationFrame(() => followGlass(ms)) });
devices.setup({ draw: () => { if (open && !dragging) drawPanel(); }, fail: (text) => { notice = text; }, dragging: () => !!dragging, info: () => info });
ai.setup({ changed: moved, top: isTop });
sky.setup({ changed: moved, top: isTop, settings: () => settings, lost: () => locate.error, loaded: () => drawWeather() });
github.setup({ changed: moved, top: isTop });
usage.setup({ changed: moved, top: isTop });
chzzk.setup({ changed: () => { moved(); requestAnimationFrame(() => followGlass(500)); }, top: isTop, option: (key) => settings?.[key], main: () => !SUB, redraw: () => { if (widgets.draw()) syncHits(); } });
config.sortable($('#panel-body'), (lyrics_order) => store({ lyrics_order }));
media.setup({ changed: moved, top: isTop, option: (key) => (key === 'lyrics' && !shown('widgets') ? 'off' : settings?.[key]), redraw: () => { if (widgets.draw()) syncHits(); } });
picker.setup({ changed: moved, top: isTop, calm: calmNow, tone: () => accentNow().light, settings: () => settings, save: saveCity });
editor.setup({ calm: calmNow, changed: moved, layout: () => settings.widget_layout, save: (layout) => save('widget_layout', layout) });
const POWER = [['잠금', 'lock'], ['절전', 'sleep'], ['로그아웃', 'signout'], ['다시 시작', 'restart'], ['시스템 종료', 'shutdown']];
start.setup({
  opened: () => { closeCards(); hideMenu(); closePanel(); island.close(false); }, changed: moved, option: (key) => settings[key], save: (list) => save('start_pins', list),
  menu: (anchor, items) => showMenu(anchor, items, true), settings: () => openPanel('settings'), profile: () => (info ? { user: info.user, avatar: avatar() } : { user: '', avatar: face }),
  power: (anchor) => showMenu(anchor, POWER.map(([label, name]) => [label, () => { start.close(); act(name); }]), true),
});
switcher.setup({ opened: () => { closeCards(); hideMenu(); closePanel(); island.close(false); }, changed: moved, option: (key) => settings[key] });
island.setup({ top: isTop, opened: () => { closeCards(); hideMenu(); closePanel(); }, changed: () => { if (settings) drawWeather(); moved(); }, menu: showMenu, glow: () => accentNow().light, calm: calmNow, option: (key) => settings?.[key], engine: () => config.optionName('search_engine', settings.search_engine) });
notices.setup({ changed: moved, option: (key) => settings[key], draw: () => { if (open && !dragging) drawPanel(); }, close: closePanel, fail: (text) => { notice = text; openPanel('alerts').then(() => { notice = text; drawPanel(); }); } });
call.setup({ changed: moved, top: isTop, before: () => { closeCards(); closePanel(); hideMenu(); island.close(false); }, on: () => !SUB && !!settings?.show_call, settings: () => openPanel('call'), fail: (text) => openPanel('call').then(() => { notice = text; drawPanel(); }) });
jump.setup({ show: (anchor, html, click, again) => placeMenu(anchor, html, click, false, again), hide: hideMenu, save: store });
preview.setup({ apps: () => apps, ready: () => !open && $('#menu').hidden && $('#switcher').hidden && $('#start').hidden && $('#editor').hidden, option: (key) => settings?.[key], changed: moved, calm: calmNow });
tools.setup({ act, panel: openPanel, start: () => start.toggle(), settings: config.entries, option: (key) => settings[key] });
$('#clock .hint').innerHTML = `${icons.search}클릭하여 검색`;
for (const [id, icon] of [['#search-icon', 'search'], ['#voice', 'mic'], ['#timer-icon', 'timer']]) $(id).innerHTML = icons[icon];
$('#switch-icon').innerHTML = icons.search;
$('#city .start-find i').innerHTML = icons.search;
// 처음 상태를 받아 오는 사이에 온 소식이 더 새것이므로, 이미 소식을 들은 것은 처음 상태로 덮지 않는다.
const heard = new Set();
// target이 없으면 다른 바에만 보낸 소식까지 듣는다.
const on = (name, run) => listen(name, (e) => { heard.add(name); run(e); }, { target: LABEL });
await Promise.all([
  on('apps', (e) => { apps = e.payload; preview.remember(apps); drawApps(); }),
  on('tint', (e) => { tint = e.payload; paintTint(); }),
  on('glass', (e) => setGlass(e.payload)),
  on('accent', (e) => paintAccent(e.payload)),
  on('dismiss', (e) => { hideMenu(); closePanel(); switcher.cancel(); island.close(e.payload); start.close(e.payload); closeCards(); }),
  on('settings', ({ payload: { value, autostart: auto, from } }) => {
    if (!settings || from === LABEL) return;
    const old = settings;
    settings = complete(value); autostart = auto;
    apply(old);
    if (old.position !== settings.position) closePanel();
    if (open && !dragging) drawPanel();
  }),
  on('search', () => { if (!SUB) island.openSearch(); }),
  on('start', () => {
    if (SUB) return;
    motion.bounce($('#apps [data-act=start]')?.firstElementChild); start.toggle();
  }),
  on('timer', (e) => island.setTimer(e.payload)),
  on('usage', (e) => { if (widgets.setUsage(e.payload)) syncHits(); }),
  on('widgets', (e) => { if (widgets.setData(e.payload)) syncHits(); if (open && !dragging && view === 'widgets') drawPanel(); }),
  on('buds', (e) => {
    buds = e.payload.device;
    if (!buds) island.hideBuds(); else if (e.payload.fresh && settings?.buds_card && !SUB) island.showBuds(buds);
    if (open && !dragging && (view === 'main' || view === 'buds' || view === 'bt')) drawPanel();
  }),
  on('bt-found', (e) => devices.onFound(e.payload)),
  on('bt-pin', (e) => devices.onPin(e.payload)),
  on('notices', (e) => {
    notices.receive(SUB || !settings ? { ...e.payload, fresh: [] } : e.payload, open && view === 'alerts');
    if (open && !dragging && (view === 'main' || view === 'alerts')) drawPanel();
  }),
  on('media', (e) => { if (widgets.setMedia(e.payload)) syncHits(); }),
  on('chzzk', (e) => { if (widgets.setChzzk(e.payload)) syncHits(); if (open && !dragging && view === 'widgets') drawPanel(); }),
  on('media-level', (e) => media.level(e.payload)),
  on('call', (e) => call.receive(e.payload)),
  on('call-level', (e) => call.level(e.payload)),
  on('update', (e) => { update = e.payload; if (!settings) return; drawStatus(); if (open && !dragging && (view === 'main' || view === 'general')) drawPanel(); }),
  on('tray', (e) => { tray = e.payload; if (open && !dragging && view === 'main') drawPanel(); }),
  on('switcher', (e) => { if (!SUB) switcher.onEvent(e.payload); }),
]);
const first = await invoke('ready');
({ autostart, defaults, version } = first);
if (!heard.has('apps')) apps = first.apps;
preview.remember(apps);
if (!heard.has('tray')) tray = first.tray;
if (!heard.has('buds')) buds = first.buds;
settings = complete(first.settings);
notices.receive({ list: first.notices, fresh: [] });
if (!heard.has('call')) call.receive(first.call);

claudeLinked = first.claudeLinked;
if (!heard.has('update')) update = first.update;
if (!heard.has('accent')) accent = first.accent ?? accent;
if (!heard.has('glass')) glassReady = first.glass;
widgets.draw(forWidgets());
if (!heard.has('widgets')) widgets.setData(first.widgets);
if (!heard.has('media')) widgets.setMedia(first.media);
if (!heard.has('chzzk')) widgets.setChzzk({ state: first.chzzk, fresh: [] });
if (!heard.has('timer')) island.setTimer(first.timer);
apply();
runClock();
document.body.classList.add('ready');
enterBar();
loadStatus();
invoke('panel').then((p) => { info ??= p; }); // 첫 열기가 모니터 응답을 기다리지 않게 미리 읽는다.
addEventListener('resize', () => { syncHits(); if (open) placePanel(true); });
