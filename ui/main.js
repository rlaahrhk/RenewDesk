import { icons } from './icons.js';
import * as switcher from './switcher.js';
import * as island from './island.js';
import * as widgets from './widgets.js';

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (s, root = document) => root.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const ZONE = 'Asia/Seoul';
const PANEL_WIDTH = 320;

let settings, autostart, apps = [], tint = [], status = {}, tray = [], buds = null, claudeLinked = false, info = null, view = 'main', open = false, notice = '';

/* ---------- 클릭 영역과 배경 색 ---------- */
let lastHits = '';
function syncHits() {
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
let lastGlass = '[]', still = 0, following = false;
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
  const shapes = [...all].map(glassShape).filter(Boolean), text = JSON.stringify(shapes);
  if (text === lastGlass) return false;
  lastGlass = text;
  invoke('set_glass', { shapes });
  return true;
}
function followGlass() {
  still = 0;
  if (following) return;
  following = true;
  const step = () => {
    still = sendGlass() ? 0 : still + 1;
    if (still < 5) requestAnimationFrame(step); else following = false;
  };
  step();
}
for (const type of ['pointerdown', 'pointerup']) addEventListener(type, () => requestAnimationFrame(followGlass));
const moved = () => { syncHits(); requestAnimationFrame(followGlass); };
const setGlass = (on) => { document.body.classList.toggle('glass', on); followGlass(); };

// 알약마다 배경색이 달라 보이지 않도록 배경화면 가장자리의 평균색 하나를 함께 쓴다.
function paintTint() {
  if (!tint.length) return;
  const mean = [0, 1, 2].map((c) => Math.round(tint.reduce((sum, t) => sum + t[c], 0) / tint.length));
  document.documentElement.style.setProperty('--tint', mean.join(' '));
}

// 색 위 글자는 흰색을 우선하고, 대비가 4.5보다 낮으면 검정을 쓴다.
function textOn(color) {
  const [r, g, b] = color.map((v) => ((v /= 255) <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4));
  return .2126 * r + .7152 * g + .0722 * b > 1.05 / 4.5 - .05 ? '#000' : '#fff';
}
let accent = { color: [0, 120, 212], light: [96, 205, 255] };
const SLIDER_COLORS = [['white', '흰색'], ['accent', 'Windows 강조색'], ['#b5f56a', '연두'], ['#f4d94a', '노랑'], ['#ff9ecb', '분홍'], ['#c3b1ff', '보라']];
const sliderRgb = (name) => (name === 'accent' ? accent.color : /^#[0-9a-f]{6}$/i.test(name) ? [1, 3, 5].map((i) => parseInt(name.slice(i, i + 2), 16)) : [255, 255, 255]);
function paintAccent(a) {
  accent = a ?? accent;
  const slider = sliderRgb(settings?.slider_color);
  const s = document.documentElement.style;
  s.setProperty('--accent', `rgb(${accent.color})`);
  s.setProperty('--accent-light', `rgb(${accent.light})`);
  s.setProperty('--on-accent', textOn(accent.color));
  s.setProperty('--slider', `rgb(${slider})`);
  s.setProperty('--on-slider', textOn(slider));
}

/* ---------- 바 ---------- */
function drawClock() {
  const now = new Date();
  const f = (o) => new Intl.DateTimeFormat('ko-KR', { timeZone: ZONE, ...o }).format(now);
  const date = f({ day: 'numeric', weekday: 'short' }).replace(/[()]/g, ''), time = f({ hour: 'numeric', minute: '2-digit' });
  if (date + time !== drawClock.last) {
    drawClock.last = date + time;
    $('#clock .date').textContent = date;
    $('#clock .time').textContent = time;
    drawClock.html = `<span class="date">${date}</span><b class="num">${time}</b>`;
    widgets.draw();
    island.layout();
  }
  setTimeout(drawClock, 1000 - (Date.now() % 1000));
}

function weatherIcon(code, day) {
  if (code <= 1) return day ? icons.sun : icons.moon;
  if (code >= 95) return icons.storm;
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return icons.snow;
  return code >= 51 ? icons.rain : icons.cloud;
}

let weather = null;
async function loadWeather() {
  let retry = 15 * 60e3;
  try {
    const q = `latitude=${settings.latitude}&longitude=${settings.longitude}&current=temperature_2m,weather_code,is_day`;
    const res = await fetch(`https://api.open-meteo.com/v1/forecast?${q}`);
    if (!res.ok) throw new Error(res.status);
    weather = (await res.json()).current;
  } catch { retry = 60e3; }
  drawWeather();
  clearTimeout(loadWeather.timer);
  loadWeather.timer = setTimeout(loadWeather, retry);
}

function drawWeather() {
  // 가운데가 검색이나 타이머로 바뀌면 시계가 이쪽으로 옮겨온다.
  const parts = island.clockVisible() ? [] : [drawClock.html];
  if (weather) parts.push(weatherIcon(weather.weather_code, weather.is_day), `<b class="num">${Math.round(weather.temperature_2m)}°</b>`);
  if (status.battery) parts.push(`<b class="num">${status.battery.percent}</b><span class="battery"><i style="width:${status.battery.percent}%"></i></span>`);
  const html = parts.join('');
  if (html !== drawWeather.last) $('#weather').innerHTML = drawWeather.last = html;
  $('#weather').hidden = !parts.length;
  $('#weather').title = `${settings.city} 날씨 · 눌러서 지역 바꾸기`;
}

// 누르는 도중에 버튼이 바뀌면 클릭이 사라지므로 기존 버튼을 재사용한다.
function drawApps() {
  const box = $('#apps');
  if (!box.firstChild) box.innerHTML = `<button class="app" data-act="start" title="시작">${icons.start}</button>`;
  const old = new Map([...box.querySelectorAll('[data-app]')].map((b) => [b.dataset.app, b]));
  apps.forEach((a, i) => {
    let b = old.get(a.id);
    old.delete(a.id);
    if (!b) {
      b = document.createElement('button');
      b.dataset.app = a.id;
      b.innerHTML = a.icon ? `<img src="${a.icon}" alt="" draggable="false">` : `<b>${esc(a.name[0])}</b>`;
    }
    b.title = a.name;
    b.className = `app ${a.windows.length ? 'running' : ''} ${a.active ? 'active' : ''}`;
    if (box.children[i + 1] !== b) box.insertBefore(b, box.children[i + 1] ?? null);
  });
  old.forEach((b) => b.remove());
  requestAnimationFrame(syncHits);
}

const networkIcon = () => (!status.network ? icons.offline : status.wifi ? icons.wifi : icons.ethernet);
const volumeIcon = () => (status.muted || !status.volume ? icons.muted : icons.volume);

async function loadStatus() {
  try {
    const next = await invoke('status');
    if (dragging === 'volume') next.volume = status.volume;
    if (JSON.stringify(next) !== JSON.stringify(status)) {
      status = next;
      $('#status').innerHTML = networkIcon() + volumeIcon();
      drawWeather();
      if (open && !dragging) drawPanel();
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
  <button class="main" data-act="${act}" title="${title}${sub ? `&#10;${esc(sub)}` : ''}" aria-pressed="${!!on}"><i>${icon}</i><span><b>${title}</b>${sub ? `<span class="sub">${esc(sub)}</span>` : ''}</span></button>
  <button class="go" data-act="${go}" title="${title} 설정">${icons.chevron}</button></div>`;

const slider = (id, icon, value, label) => `<div class="slider">
  <div class="track ${value < 12 ? 'low' : ''}" data-slider="${id}"><i style="width:${value}%"></i>
  <button ${id === 'volume' ? 'data-act="mute" title="음소거"' : `tabindex="-1" title="${label}"`}>${icon}</button></div>
  <span class="num">${value}</span></div>`;

const quick = (act, icon, label, on) => `<button data-act="${act}" class="${on ? 'on' : ''}">${icon}<span>${label}</span></button>`;

function remaining(b) {
  if (b.charging) return '충전 중';
  if (b.minutes == null) return '사용 중';
  return `${Math.floor(b.minutes / 60)}시간 ${b.minutes % 60}분 남음`;
}

function mainView() {
  const date = new Intl.DateTimeFormat('ko-KR', { timeZone: ZONE, month: 'long', day: 'numeric', weekday: 'long' }).format(new Date());
  const wifi = info.wifi_on != null;
  const net = wifi
    ? tile('wifi', 'open-network', icons.wifi, 'Wi-Fi', status.wifi ? status.network : info.wifi_on ? '연결 안 됨' : '꺼짐', info.wifi_on)
    : tile('open-network', 'open-network', networkIcon(), '이더넷', status.network === '이더넷' ? '연결됨' : status.network ?? '연결 안 됨', !!status.network);
  const levels = buds && [['L', buds.left], ['R', buds.right], ['케이스', buds.case], ['잔량', buds.single]].filter(([, v]) => v != null).map(([n, v]) => `${n} ${v}`).join(' · ');
  const bt = tile('bluetooth', 'open-bluetooth', icons.bluetooth, esc(info.bluetooth_on && buds ? buds.name : 'Bluetooth'),
    info.bluetooth_on == null ? '사용할 수 없음' : !info.bluetooth_on ? '꺼짐' : buds ? levels || '연결됨' : info.bluetooth_device, info.bluetooth_on);
  const b = status.battery;
  return `<div class="head"><button class="avatar" data-view="settings" title="프로필 사진 바꾸기">${avatar()}</button><div class="who"><b>${esc(info.user)}</b><span>${date}</span></div>
      <button class="round ${info.dark ? 'on' : ''}" data-act="dark" title="Windows 다크 모드">${icons.moon}</button>
      <button class="round" data-view="settings" title="설정">${icons.gear}</button></div>
    <div class="tiles">${net}${bt}</div>
    ${info.brightness == null ? '' : slider('brightness', icons.sun, info.brightness, '밝기')}
    ${status.volume == null ? '' : slider('volume', volumeIcon(), status.muted ? 0 : status.volume, '소리')}
    ${b ? `<div class="power"><div class="text"><b>${b.percent}%</b><span class="sub">${remaining(b)}</span></div>
      <div class="meter"><i style="width:${b.percent}%"></i></div><button data-act="open-battery">${icons.leaf}절약</button></div>` : ''}
    <div class="quick">${quick('mic', status.mic_muted ? icons.micOff : icons.mic, '마이크', false)}${quick('snip', icons.snip, '캡처')}
      ${quick('night', icons.moon, '야간', info.night)}${quick('open-sound', icons.output, '출력')}${quick('lock', icons.lock, '잠금')}</div>
    ${tray.length ? `<div class="tray"><span class="sub">트레이</span><div>${tray.map((t) => `<button data-tray="${esc(t.id)}" title="${esc(t.tip)}"><img src="${t.image}" alt="${esc(t.tip)}" draggable="false"></button>`).join('')}</div></div>` : ''}
    ${notice ? `<div class="notice" role="alert">${esc(notice)}</div>` : ''}`;
}

const setView = () => ({ main: mainView, settings: settingsView, widgets: widgetsView })[view]();

const toggle = (key, title, sub, on) => `<button class="row" role="switch" aria-checked="${on}" data-set="${key}"><span>${title}${sub ? `<span class="sub">${sub}</span>` : ''}</span><span class="switch"><i></i></span></button>`;

function settingsView() {
  return `<div class="head"><button class="round" data-view="main" title="뒤로">${icons.back}</button><div class="who"><b>RenewDesk 설정</b></div></div>
    <div class="row"><span class="profile">${avatar()}<span>프로필 사진<span class="sub">${info.avatar_custom ? '직접 고른 사진' : info.avatar ? 'Windows 계정 사진' : '기본 캐릭터'}</span></span></span>
      <span class="buttons">${info.avatar_custom ? '<button data-act="avatar-reset" title="Windows 계정 사진으로 되돌리기">되돌리기</button>' : ''}<button data-act="avatar-pick">선택</button></span></div>
    ${toggle('replace_taskbar', '작업 표시줄 대체', '끄면 Windows 작업 표시줄이 돌아옵니다.', settings.replace_taskbar)}
    ${toggle('replace_alt_tab', 'Alt+Tab 창 미리보기', '', settings.replace_alt_tab)}
    ${toggle('alt_space', 'Alt+Space 검색', '', settings.alt_space)}
    ${toggle('position', '화면 위쪽에 두기', '', settings.position === 'top')}
    <div class="row"><span>밝기·소리 막대 색</span><span class="swatches">${SLIDER_COLORS.map(([c, n]) => `<button data-color="${c}" title="${n}" aria-pressed="${settings.slider_color === c}" style="background:rgb(${sliderRgb(c)})"></button>`).join('')}</span></div>
    ${toggle('autostart', 'Windows 시작 시 실행', '', autostart)}
    <button class="row" data-view="widgets"><span>위젯</span>${icons.chevron}</button>
    <button class="row" data-act="peek"><span>작업 표시줄 10초 동안 보기<span class="sub">원래 작업 표시줄이 필요할 때 씁니다.</span></span></button>
    <button class="row" data-act="open-settings">Windows 설정 열기</button>
    <button class="row" data-act="quit">RenewDesk 종료</button>
    ${notice ? `<div class="notice" role="alert">${esc(notice)}</div>` : ''}`;
}

function widgetsView() {
  return `<div class="head"><button class="round" data-view="settings" title="뒤로">${icons.back}</button><div class="who"><b>위젯</b></div></div>
    ${widgets.WIDGETS.map(([id, name]) => toggle(`widget:${id}`, name, '', !settings.hidden_widgets.includes(id))).join('')}
    ${toggle('claude', 'Claude 사용률 연결', 'Claude Code 설정에 명령을 추가합니다.', claudeLinked)}
    ${notice ? `<div class="notice" role="alert">${esc(notice)}</div>` : ''}`;
}

const isTop = () => settings.position === 'top';

function placePanel(expanded) {
  requestAnimationFrame(followGlass);
  const p = $('#panel').style, from = $('#status').getBoundingClientRect();
  if (!expanded) {
    Object.assign(p, { left: `${from.x}px`, top: `${from.y}px`, width: `${from.width}px`, height: `${from.height}px` });
    return;
  }
  const h = $('#panel-body').offsetHeight;
  const left = Math.min(innerWidth - PANEL_WIDTH - 10, Math.max(10, from.x + from.width / 2 - PANEL_WIDTH / 2));
  Object.assign(p, { left: `${left}px`, top: `${isTop() ? from.bottom + 8 : from.y - 8 - h}px`, width: `${PANEL_WIDTH}px`, height: `${h}px` });
}

function drawPanel() {
  if (!info) return;
  $('#panel-body').innerHTML = setView();
  if (open) placePanel(true);
}

async function openPanel(next = 'main') {
  island.close(false);
  hideMenu();
  view = next; notice = '';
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
  open = false;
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
  try { await invoke(kind === 'volume' ? 'set_volume' : 'set_brightness', { percent }); }
  catch (e) { notice = String(e); }
  const { next } = pending[kind];
  pending[kind] = null;
  if (next !== undefined) send(kind, next);
}

const calm = matchMedia('(prefers-reduced-motion: reduce)');
$('#panel').addEventListener('pointerdown', (e) => {
  const track = e.target.closest('.track');
  if (!track || e.target.closest('[data-act]')) return;
  const kind = track.dataset.slider, fill = $('i', track), rect = track.getBoundingClientRect();
  let x = parseFloat(fill.style.width), v = 0, target = x, held = true, last = performance.now();
  dragging = kind;
  track.setPointerCapture(e.pointerId);
  track.classList.add('grab');

  const move = (ev) => {
    const at = (ev.clientX - rect.x) / rect.width;
    target = Math.round(Math.max(0, Math.min(1, at)) * 100);
    // 끝을 넘겨 끌수록 점점 덜 늘어난다.
    const over = at < 0 ? -at : Math.max(0, at - 1);
    const stretch = calm.matches ? 0 : .045 * (1 - 1 / (1 + over * 2.5));
    track.style.transformOrigin = at < 0 ? 'right' : 'left';
    track.style.transform = `scale(${1 + stretch}, ${1 - stretch * 2.5})`;
    track.nextElementSibling.textContent = target;
    if (kind === 'volume') { status.volume = target; status.muted = target === 0; } else info.brightness = target;
    send(kind, target);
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
    if (still || calm.matches) { x = target; v = 0; }
    fill.style.width = `${Math.max(0, x)}%`;
    track.classList.toggle('low', x < 12);
    if (held || !(still || calm.matches)) requestAnimationFrame(step);
    else if (dragging === kind) dragging = null;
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
function showMenu(anchor, items) {
  const m = $('#menu');
  m.innerHTML = items.map(([label, , now], i) => `<button role="menuitem" data-item="${i}" class="${now ? 'now' : ''}">${label}</button>`).join('');
  m.onclick = (e) => { const i = e.target.closest('[data-item]')?.dataset.item; if (i != null) { hideMenu(); items[i][1](); } };
  m.hidden = false;
  const a = anchor.getBoundingClientRect(), r = { w: m.offsetWidth, h: m.offsetHeight };
  m.style.left = `${Math.max(10, Math.min(innerWidth - r.w - 10, a.x + a.width / 2 - r.w / 2))}px`;
  m.style.top = `${isTop() ? a.bottom + 8 : a.y - 8 - r.h}px`;
  moved();
}
function hideMenu() { $('#menu').hidden = true; moved(); }

document.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  const icon = e.target.closest('[data-tray]');
  if (icon) { invoke('tray_click', { id: icon.dataset.tray, button: 'right' }); return; }
  const button = e.target.closest('[data-app]');
  if (button) {
    const app = apps.find((a) => a.id === button.dataset.app);
    const run = (action) => () => invoke('app_action', { id: app.id, action });
    closePanel();
    showMenu(button, [[app.windows.length ? '새 창 열기' : '열기', run('new')], ...(app.windows.length ? [[app.windows.length > 1 ? '모든 창 닫기' : '창 닫기', run('close')]] : [])]);
  } else if (e.target.closest('.pill') && !e.target.closest('#search')) {
    closePanel();
    showMenu(e.target.closest('.pill'), [['알림 센터', () => act('notifications')], ['RenewDesk 설정', () => openPanel('settings')], ['작업 표시줄 10초 동안 보기', () => act('peek')], ['RenewDesk 종료', () => act('quit')]]);
  }
});

/* ---------- 동작 ---------- */
const CLOSES = /^(open-|snip|lock|peek|quit)/;
async function act(name) {
  notice = '';
  if (CLOSES.test(name)) closePanel();
  try { await invoke('act', { name }); } catch (e) { notice = String(e); }
  // 파일 선택 창을 누르는 동안 패널이 닫히므로 다시 연다.
  if (name === 'avatar-pick' && !open) { const error = notice; await openPanel('settings'); notice = error; drawPanel(); return; }
  if (!open) return;
  info = await invoke('panel');
  await loadStatus();
  drawPanel();
}

async function save(key, value) {
  const next = { ...settings };
  let auto = autostart;
  notice = '';
  if (key === 'claude') {
    try { await invoke('link_claude', { on: !claudeLinked }); claudeLinked = !claudeLinked; } catch (e) { notice = String(e); }
    drawPanel();
    return;
  }
  if (key === 'autostart') auto = !auto;
  else if (key.startsWith('widget:')) {
    const id = key.slice(7), hidden = settings.hidden_widgets;
    next.hidden_widgets = hidden.includes(id) ? hidden.filter((x) => x !== id) : [...hidden, id];
  } else if (key === 'city') [next.city, next.latitude, next.longitude] = value;
  else if (key === 'position') next.position = isTop() ? 'bottom' : 'top';
  else next[key] = value ?? !next[key];
  notice = '';
  try {
    await invoke('save_settings', { value: next, autostart: auto });
    settings = next; autostart = auto;
    paintAccent();
    widgets.draw(settings);
    if (key === 'city') { weather = null; loadWeather(); }
    if (key === 'position') { closePanel(); applyPosition(); return; }
  } catch (e) { notice = String(e); }
  drawPanel();
}

const applyPosition = () => document.documentElement.classList.toggle('top', isTop());

document.addEventListener('dblclick', (e) => {
  const icon = e.target.closest('[data-tray]');
  if (icon) invoke('tray_click', { id: icon.dataset.tray, button: 'double' });
});

document.addEventListener('click', (e) => {
  if (!e.target.closest('#menu')) hideMenu();
  const t = e.target.closest('[data-app], [data-act], [data-view], [data-set], [data-color], [data-tray], #status, #clock, #weather, #w-world');
  if (!t) return;
  if (t.dataset.app) { closePanel(); invoke('app_action', { id: t.dataset.app, action: 'activate' }); }
  else if (t.dataset.tray) { if (e.detail < 2) invoke('tray_click', { id: t.dataset.tray, button: 'left' }); }
  else if (t.dataset.act) act(t.dataset.act);
  else if (t.dataset.view) { view = t.dataset.view; notice = ''; drawPanel(); }
  else if (t.dataset.set) save(t.dataset.set);
  else if (t.dataset.color) save('slider_color', t.dataset.color);
  else if (t.id === 'status') open ? closePanel() : openPanel();
  else if (t.id === 'clock') island.openSearch();
  else if (t.id === 'weather') showMenu(t, widgets.CITIES.map((c) => [c[0], () => save('city', c), c[0] === settings.city]));
  else if (t.id === 'w-world') showMenu(t, widgets.ZONES.map(([zone, name]) => [name, () => save('world_zone', zone), zone === settings.world_zone]));
});

/* ---------- 시작 ---------- */
switcher.setup({ opened: () => { hideMenu(); closePanel(); island.close(false); }, changed: moved });
island.setup({ opened: () => { hideMenu(); closePanel(); }, changed: () => { if (settings) drawWeather(); moved(); }, menu: showMenu, glow: () => accent.light });
for (const [id, icon] of [['#search-icon', 'search'], ['#voice', 'mic'], ['#timer-icon', 'timer']]) $(id).innerHTML = icons[icon];
$('#switch-icon').innerHTML = icons.search;
await Promise.all([
  listen('apps', (e) => { apps = e.payload; drawApps(); }),
  listen('tint', (e) => { tint = e.payload; paintTint(); }),
  listen('glass', (e) => setGlass(e.payload)),
  listen('accent', (e) => paintAccent(e.payload)),
  listen('dismiss', (e) => { hideMenu(); closePanel(); switcher.cancel(); island.close(e.payload); }),
  listen('search', () => island.openSearch()),
  listen('timer', (e) => island.setTimer(e.payload)),
  listen('usage', (e) => { if (widgets.setUsage(e.payload)) syncHits(); }),
  listen('widgets', (e) => { if (widgets.setData(e.payload)) syncHits(); }),
  listen('buds', (e) => {
    buds = e.payload.device;
    if (!buds) island.hideBuds(); else if (e.payload.fresh) island.showBuds(buds);
    if (open && !dragging && view === 'main') drawPanel();
  }),
  listen('tray', (e) => { tray = e.payload; if (open && !dragging && view === 'main') drawPanel(); }),
  listen('switcher', (e) => switcher.onEvent(e.payload)),
]);
const first = await invoke('ready');
({ settings, autostart, apps, tray, buds } = first);
claudeLinked = first.claudeLinked;
widgets.draw(settings);
widgets.setData(first.widgets);
island.setTimer(first.timer);
paintAccent(first.accent);
setGlass(first.glass);
applyPosition();
drawApps();
drawClock();
document.body.classList.add('ready');
loadStatus();
loadWeather();
invoke('panel').then((p) => { info ??= p; }); // 첫 열기가 모니터 응답을 기다리지 않게 미리 읽는다.
addEventListener('resize', () => { syncHits(); if (open) placePanel(true); });
