// 가운데 알약. 시계 ↔ 검색창 ↔ 타이머로 크기와 내용이 바뀐다.
import { icons } from './icons.js';
import { spin } from './buds3d.js';
import { toKeys, toHangul } from './hangul.js';
import { morph, pop, rise, digits, say, stagger } from './motion.js';
import { parseTimer, duration, clock, score } from './query.js';
import { answers } from './tools.js';

const { invoke } = window.__TAURI__.core;
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const box = $('#island'), input = $('#query'), results = $('#results');
const WIDTH = 480, ROW = 46, FOOT = 34;
// 검색 창 모양이 팝업이면 검색 칸을 알약 대신 화면 가운데 카드(#spot)로 옮겨 쓴다.
const spot = $('#spot'), HEAD = 58;
const popup = () => hooks.option?.('search_style') === 'popup';

let searching = false, voice = false, apps = [], items = [], at = 0, timer = null, buds = null, stopSpin = null, hooks = {}, round = 0;
export const appIcons = new Map();
const loading = new Map(), waiting = [];
let busy = 0;
// 한꺼번에 요청하면 그동안 앱 실행이나 닫기 같은 다른 명령이 밀리므로 세 개씩만 읽는다.
async function readIcons() {
  if (busy >= 3 || !waiting.length) return;
  busy++;
  const { id, done } = waiting.shift();
  appIcons.set(id, await invoke('app_icon', { id }).catch(() => null));
  loading.delete(id);
  busy--;
  done();
  readIcons();
}
/** 앱 아이콘을 한 번만 불러온다. 이미 있으면 null. */
export function loadIcon(id) {
  if (appIcons.has(id)) return null;
  if (!loading.has(id)) { loading.set(id, new Promise((done) => waiting.push({ id, done }))); readIcons(); }
  return loading.get(id);
}

// 검색과 시작 화면을 바로 오가도 켜고 끄는 순서가 뒤바뀌지 않게 차례로 보낸다.
let lastTyping = Promise.resolve();
export const typing = (on, restore = false) => (lastTyping = lastTyping.then(() => invoke('typing', { on, restore })).catch(console.error));

const view = () => (searching && !popup() ? 'search' : buds ? 'buds' : timer ? 'timer' : 'clock');
/** 시계가 가운데에 보이는지. 아니면 왼쪽 알약이 대신 보여준다. */
export const clockVisible = () => view() === 'clock';

/** 팝업의 자리. 입력 칸은 화면 위에서 28%쯤에 두고, 결과가 늘어도 움직이지 않게 아래로만 늘린다. */
function drawSpot() {
  const home = popup() ? spot : box, on = searching && popup();
  if ($('#search').parentElement !== home) home.append($('#search'));
  if (on) {
    const top = hooks.top(), full = HEAD + hooks.option('search_rows') * ROW + FOOT;
    const low = top ? 56 : 8, high = innerHeight - (top ? 10 : 60) - full, want = screen.height * .28 - (top ? 0 : screen.height - innerHeight);
    clearTimeout(drawSpot.timer);
    const first = spot.hidden;
    spot.hidden = false;
    spot.style.top = `${Math.round(Math.max(low, Math.min(high, want)))}px`;
    spot.style.height = `${HEAD + (items.length ? items.length * ROW + FOOT : 0)}px`;
    if (first) spot.offsetWidth;
  } else if (!spot.hidden && spot.classList.contains('open')) {
    drawSpot.timer = setTimeout(() => { spot.hidden = true; hooks.changed?.(); }, 200);
  }
  spot.classList.toggle('open', on);
}

export function layout() {
  const now = view();
  drawSpot();
  $('#search').classList.toggle('on', searching);
  for (const v of ['clock', 'timer', 'buds']) $(`#${v}`).classList.toggle('on', v === now);
  box.dataset.view = now;
  let width, height = 36;
  if (now === 'search') {
    width = WIDTH;
    height = 48 + (items.length ? items.length * ROW + FOOT : 0);
  } else if (now === 'buds') { width = 400; height = 146; }
  else width = now === 'timer' ? 210 : $('#clock').offsetWidth;
  box.style.width = `${width}px`;
  box.style.height = `${height}px`;
  hooks.changed?.();
}

/* ---------- 검색 ---------- */
/** 검색 결과. ctx.done(restore)은 고른 뒤 화면을 닫고(true면 쓰던 창으로), refresh는 결과를 다시 그리고, fill은 검색어를 채운다. */
export function find(text, apps, rows, ctx) {
  const { done } = ctx;
  const q = text.trim();
  if (!q) return [];
  const more = answers(q, ctx);
  if (more.only) return more.only.slice(0, Math.max(rows, 12));
  const list = [], seconds = parseTimer(q) ?? parseTimer(toKeys(q)) ?? parseTimer(toHangul(q)); // 한/영이 반대여도 알아듣는다
  if (seconds) {
    list.push({ icon: icons.timer, tint: true, title: `${duration(seconds)} 타이머 시작`, sub: timer && !timer.ringing ? '지금 타이머를 대신합니다' : '타이머', verb: '시작',
      run: () => { invoke('timer_action', { action: 'start', ms: seconds * 1000 }); done(true); } });
  }
  list.push(...more.first);
  const hits = apps.map((a) => [score(a.name, q), { app: a.id, title: a.name, sub: '앱', verb: '열기', run: () => { done(false); invoke('open_result', { kind: 'app', value: a.id }); } }]).filter(([s]) => s >= 0);
  const ranked = [...hits, ...more.ranked].sort((a, b) => a[0] - b[0]).map(([, r]) => r);
  // 앱과 명령이 많이 나와도 창과 파일이 두 줄은 보이게 한다.
  const room = Math.max(0, rows - 1 - list.length), kept = Math.min(more.last.length, 2);
  list.push(...ranked.slice(0, Math.max(0, room - kept)));
  list.push(...more.last.slice(0, Math.max(0, rows - 1 - list.length)));
  list.push({ icon: icons.search, title: `웹에서 “${q}” 검색`, sub: hooks.engine(), verb: '검색', run: () => { done(false); invoke('open_result', { kind: 'web', value: q }); } });
  return list;
}

export function resultRow(r, i, at) {
  const src = r.app ? appIcons.get(r.app) : r.image, picture = !!(r.app || r.image), icon = src ? `<img src="${src}" alt="">` : r.app ? '' : r.icon;
  return `<button class="result ${i === at ? 'on' : ''} ${r.big ? 'big' : ''}" data-result="${i}" role="option" aria-selected="${i === at}"><i class="${r.tint ? 'tint' : ''} ${picture ? 'app-icon' : ''}"${r.app ? ` data-icon="${esc(r.app)}"` : ''}>${icon}</i>
    <span><b>${esc(r.title)}</b><span class="sub">${esc(r.sub)}</span></span><span class="verb">${r.verb ? `${r.verb} ↵` : ''}</span></button>`;
}

let names = [];
function drawResults() {
  morph(results, items.map((r, i) => resultRow(r, i, at)).join(''));
  // 고른 줄의 바탕은 하나를 두고 옮긴다. 새로 나온 줄만 차례로 올라온다.
  results.style.setProperty('--at', at);
  results.classList.toggle('some', items.length > 0);
  const now = items.map((r) => r.app ?? r.verb);
  stagger([...results.children].filter((_, i) => !names.includes(now[i])));
  names = now;
}

const ctx = { done: close, refresh: () => { if (searching) update(true); }, fill: (text) => { input.value = text; update(); input.focus(); } };
/** 늦게 온 결과를 더할 때(keep)는 고른 줄을 그대로 둔다. */
function update(keep = false) {
  items = find(input.value, apps, hooks.option('search_rows'), ctx);
  at = keep ? Math.min(at, Math.max(0, items.length - 1)) : 0;
  drawResults();
  layout();
  const mine = ++round;
  for (const { app } of items) {
    if (app) loadIcon(app)?.then(() => { if (mine === round) drawResults(); });
  }
}

export async function openSearch() {
  if (searching) { close(true); return; }
  hooks.opened();
  searching = true; voice = false;
  input.value = '';
  drawSpot();
  pop($('#search-icon'), 90);
  rise($('#query'), 60, 0, -14);
  update();
  await typing(true);
  if (!searching) return;
  input.focus();
  // 새로 설치한 앱도 나오도록 열 때마다 뒤에서 다시 읽는다.
  apps = await invoke('installed_apps');
  if (searching && input.value) update();
}

export function close(restore) {
  if (!searching) return;
  searching = false;
  input.blur();
  typing(false, restore);
  layout();
}

input.addEventListener('input', () => update());
input.addEventListener('keydown', (e) => {
  if (e.isComposing && e.key !== 'Enter') return;
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    if (items.length) at = (at + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
    drawResults();
  } else if (e.key === 'Enter') {
    e.preventDefault();
    // 마지막 한글 글자의 조합이 끝난 뒤의 값으로 실행한다.
    setTimeout(() => { if (searching) items[at]?.run(); });
  } else if (e.key === 'Escape') close(true);
});
results.addEventListener('click', (e) => { const i = e.target.closest('[data-result]')?.dataset.result; if (i != null) items[i].run(); });
results.addEventListener('pointermove', (e) => {
  const i = Number(e.target.closest('[data-result]')?.dataset.result ?? at);
  if (i !== at) { at = i; drawResults(); }
});
/** 파일 결과의 오른쪽 단추 메뉴. 없으면 null. */
export const moreOf = (target) => items[target.closest('#results [data-result]')?.dataset.result]?.more ?? null;
$('#voice').addEventListener('click', () => { voice = true; input.focus(); invoke('act', { name: 'voice' }); });
$('#search-close').addEventListener('click', () => close(true));
addEventListener('resize', () => { if (searching) layout(); });
addEventListener('blur', () => setTimeout(() => { if (searching && !voice && !document.hasFocus()) close(false); }, 150));

/* ---------- 시계의 안내 글씨 ---------- 시계와 "클릭하여 검색"을 3초씩 번갈아 보여 준다. AI 사용률 알약의 글자도 함께 바뀐다. */
(function hint(on) {
  document.body.classList.toggle('flip', on);
  $('#clock').classList.toggle('hinting', on && !!hooks.option?.('clock_hint') && !hooks.calm());
  setTimeout(hint, 3000, !on);
}(false));

/* ---------- 타이머 ---------- */
export function setTimer(next) {
  timer = next;
  box.classList.toggle('ringing', !!timer?.ringing);
  box.classList.toggle('paused', timer?.paused != null);
  tick();
  layout();
}

function tick() {
  clearTimeout(tick.id);
  if (!timer) return;
  const left = timer.ringing ? 0 : timer.paused ?? Math.max(0, timer.end - Date.now());
  say($('#timer-name'), timer.ringing ? '타이머 끝' : timer.paused != null ? '일시정지' : '타이머');
  digits($('#timer-left'), timer.ringing ? '끄기' : clock(left));
  box.style.setProperty('--p', timer.ringing ? 1 : left / timer.total);
  if (!timer.ringing && timer.paused == null) tick.id = setTimeout(tick, 200);
}

const timerAct = (action, ms = 0) => () => invoke('timer_action', { action, ms });
$('#timer').addEventListener('click', (e) => {
  e.stopPropagation(); // 바깥 클릭으로 처리되면 방금 연 메뉴가 닫힌다.
  if (timer?.ringing) { timerAct('cancel')(); return; }
  hooks.menu(box, [
    timer.paused != null ? ['계속', timerAct('resume')] : ['일시정지', timerAct('pause')],
    ['1분 추가', timerAct('add', 60000)], ['타이머 취소', timerAct('cancel')], ['검색 열기', openSearch]]);
});

/* ---------- 이어버드 연결 카드 ---------- */
const battery = (name, v) => (v == null ? '' : `<span class="cell"><span class="sub">${name}</span><span class="battery"><i style="width:${v}%"></i></span><b class="num">${v}%</b></span>`);

export function showBuds(device) {
  const cells = [battery('L', device.left), battery('R', device.right), battery('잔량', device.single)].join('');
  morph($('#buds-text'), `<span class="state">연결됨</span><b class="device">${esc(device.name)}</b><span class="cells">${cells}</span><span class="cells">${battery('케이스', device.case)}</span>`);
  if (!buds) {
    try { stopSpin = spin($('#buds canvas'), hooks.glow(), hooks.calm()); }
    catch (e) { console.error(e); }
  }
  buds = device;
  clearTimeout(showBuds.id);
  // 잔량이 늦게 도착하면 그때부터 다시 센다.
  showBuds.id = setTimeout(hideBuds, hooks.option('buds_ms'));
  layout();
}

export function hideBuds() {
  if (!buds) return;
  clearTimeout(showBuds.id);
  buds = null;
  // 접히는 동안에도 계속 돌게 두었다가 멈춘다.
  const stop = stopSpin;
  setTimeout(() => stop?.(), 400);
  layout();
}
$('#buds').addEventListener('click', hideBuds);

export const setup = (h) => { hooks = h; };
