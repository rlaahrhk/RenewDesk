// 자체 시작 화면. 고정한 앱, 최근 파일, 모든 앱, 검색, 전원 단추를 바 위의 카드 하나에 담는다.
import { icons } from './icons.js';
import { find, resultRow, appIcons, loadIcon, typing } from './island.js';
import { ago } from './notices.js';
import { glide, morph, pop, rise, stagger } from './motion.js';

const { invoke } = window.__TAURI__.core;
const root = document.querySelector('#start'), $ = (s) => root.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const input = $('input'), body = $('.start-body');
const COLUMNS = 6, ROWS = 9;
let opened = false, view = 'home', shown = null, apps = [], recent = [], items = [], at = 0, drag = null, dropped = false, closing, hooks;

$('.start-find').insertAdjacentHTML('afterbegin', icons.search);

/** opened, changed, menu, option, save, engine, profile, settings, power: main.js가 맡는 일. */
export const setup = (h) => { hooks = h; };

/* ---------- 그리기 ---------- */
const picture = (id) => `<i data-icon="${esc(id)}">${appIcons.get(id) ? `<img src="${appIcons.get(id)}" alt="" draggable="false">` : ''}</i>`;
const pins = () => (hooks.option('start_pins') ?? []).map((id) => apps.find((a) => a.id === id)).filter(Boolean);
const title = (name, more = '') => `<div class="start-title"><h2>${name}</h2>${more}</div>`;

function home() {
  const list = pins(), files = hooks.option('start_recent') ? recent : [];
  const empty = apps.length && hooks.option('start_pins') ? '<p class="sub start-empty">모든 앱에서 오른쪽 단추를 눌러 고정해 보세요.</p>' : '';
  return `${title('고정한 앱', `<button data-start="all">모든 앱${icons.chevron}</button>`)}
    ${list.length ? `<div class="pins">${list.map((a) => `<button class="pin-app" data-id="${esc(a.id)}" title="${esc(a.name)}">${picture(a.id)}<span>${esc(a.name)}</span></button>`).join('')}</div>` : empty}
    ${files.length ? `${title('최근 파일')}<div class="files">${files.map((f, i) => `<button class="file" data-file="${i}" data-id="${esc(f.path)}" title="${esc(f.path)}"><i>${f.icon ? `<img src="${f.icon}" alt="" draggable="false">` : ''}</i><span><b>${esc(f.name)}</b><span class="sub">${ago(f.at)}</span></span></button>`).join('')}</div>` : ''}`;
}

const INITIALS = 'ㄱㄱㄴㄷㄷㄹㅁㅂㅂㅅㅅㅇㅈㅈㅊㅋㅌㅍㅎ';
/** 목록을 나눌 첫 글자. 한글은 초성(된소리는 예사소리), 숫자와 기호는 #. */
export function initial(name) {
  const c = name[0]?.toUpperCase() ?? '#', code = c.charCodeAt(0) - 0xac00;
  if (code >= 0 && code < 11172) return INITIALS[Math.floor(code / 588)];
  return /[A-Z]/.test(c) ? c : '#';
}

function all() {
  const groups = Map.groupBy([...apps].sort((a, b) => a.name.localeCompare(b.name, 'ko')), (a) => initial(a.name));
  return `${title(`<button class="round" data-start="home" title="뒤로">${icons.back}</button>모든 앱`)}${[...groups].map(([letter, list]) => `<h3>${letter}</h3><div class="files">${list.map((a) => `<button class="file" data-id="${esc(a.id)}" title="${esc(a.name)}">${picture(a.id)}<span><b>${esc(a.name)}</b></span></button>`).join('')}</div>`).join('')}`;
}

function draw() {
  if (!opened || drag) return;
  const now = input.value.trim() ? 'search' : view;
  const html = now === 'search' ? `<div class="results some" role="listbox" style="--at:${at}">${items.map((r, i) => resultRow(r, i, at)).join('')}</div>` : now === 'all' ? all() : home();
  if (now === shown) morph(body, html);
  else {
    const from = shown && now !== 'search' && shown !== 'search' ? (now === 'all' ? 26 : -26) : 0;
    body.innerHTML = html;
    body.scrollTop = 0;
    if (shown) stagger(body.children, (e, delay) => rise(e, delay, from ? 0 : 10, from), 16);
    shown = now;
  }
  const { user, avatar } = hooks.profile();
  morph($('.start-foot'), `<button data-start="settings" title="RenewDesk 설정">${avatar}<b>${esc(user)}</b></button><button class="round" data-start="power" title="전원">${icons.power}</button>`);
  for (const id of new Set([...body.querySelectorAll('[data-icon]')].map((e) => e.dataset.icon))) loadIcon(id)?.then(() => showIcon(id));
}
// 아이콘이 올 때마다 목록 전체를 다시 그리지 않고 그 자리만 채운다.
function showIcon(id) {
  for (const e of body.querySelectorAll('[data-icon]')) {
    if (e.dataset.icon !== id || e.firstChild || !appIcons.get(id)) continue;
    e.innerHTML = `<img src="${appIcons.get(id)}" alt="" draggable="false">`;
    pop(e.firstChild);
  }
}

const ctx = { done: close, refresh: () => { if (opened && input.value) search(true); }, fill: (text) => { input.value = text; search(); input.focus(); } };
function search(keep = false) {
  items = find(input.value, apps, ROWS, ctx);
  at = keep ? Math.min(at, Math.max(0, items.length - 1)) : 0;
  draw();
}

/* ---------- 열고 닫기 ---------- */
export function toggle() { if (opened) close(true); else open(); }

async function open() {
  hooks.opened();
  opened = true;
  view = 'home'; shown = null; input.value = ''; items = [];
  clearTimeout(closing);
  draw();
  root.hidden = false;
  root.offsetWidth;
  root.classList.add('open');
  stagger(root.querySelectorAll('.start-find, .start-title, .start-foot'), rise, 40);
  stagger(root.querySelectorAll('.pin-app, .file'), (e, delay) => pop(e, 40 + delay), 18);
  hooks.changed();
  await typing(true);
  if (!opened) return;
  input.focus();
  // 새로 설치한 앱과 방금 연 파일도 나오도록 열 때마다 다시 읽는다. 먼저 끝난 것부터 보여 준다.
  invoke('recent_files').then((list) => { recent = list; draw(); });
  apps = await invoke('installed_apps');
  if (input.value) search(); else draw();
  if (!hooks.option('start_pins')) importPins().catch(console.error);
}

export function close(restore = false) {
  if (!opened) return;
  opened = false;
  drop();
  input.blur();
  root.classList.remove('open');
  hooks.changed();
  closing = setTimeout(() => { root.hidden = true; hooks.changed(); }, 200);
  return typing(false, restore);
}

/** Windows 시작 메뉴에 고정된 앱을 가져온다. */
export async function importPins() {
  await savePins(await invoke('start_pins'));
}
async function savePins(list) {
  await hooks.save(list);
  draw();
}

addEventListener('blur', () => setTimeout(() => { if (opened && !document.hasFocus()) close(false); }, 150));

/* ---------- 누르기 ---------- */
function launch(kind, value) {
  close(false);
  invoke('open_result', { kind, value });
}

// 빈 곳이나 단추를 눌러도 바로 글자를 칠 수 있게 입력 칸의 포커스를 지킨다.
root.addEventListener('mousedown', (e) => { if (e.target !== input) e.preventDefault(); });
root.addEventListener('click', (e) => {
  if (dropped) { dropped = false; return; }
  const b = e.target.closest('button');
  if (!b) return;
  const { start, file, id, result } = b.dataset;
  if (start === 'power') { e.stopPropagation(); hooks.power(b); }
  else if (start === 'settings') hooks.settings();
  else if (start) { view = start; draw(); input.focus(); }
  else if (result != null) items[result].run();
  else if (file != null) launch('file', recent[file].path);
  else if (id) launch('app', id);
});

/** 오른쪽 단추 메뉴: 앱을 고정하거나 뺀다. */
export function menu(target) {
  const b = target.closest('.pin-app, .file:not([data-file]), .result');
  const more = items[b?.dataset.result]?.more;
  if (more) { hooks.menu(b, [more]); return; }
  const id = b?.dataset.result != null ? items[b.dataset.result]?.app : b?.dataset.id;
  if (!id) return;
  const list = hooks.option('start_pins') ?? [], has = list.includes(id);
  hooks.menu(b, [['열기', () => launch('app', id)], has ? ['고정 해제', () => savePins(list.filter((x) => x !== id))] : ['시작 화면에 고정', () => savePins([...list, id])]]);
}

/* ---------- 키보드 ---------- */
input.addEventListener('input', () => search());
root.addEventListener('keydown', (e) => {
  if (e.isComposing && e.key !== 'Enter') return;
  if (e.key === 'Escape') { close(true); return; }
  const typed = e.target === input, step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
  if (typed && shown === 'search') {
    if (step) { e.preventDefault(); at = (at + step + items.length) % items.length; draw(); $('.result.on')?.scrollIntoView({ block: 'nearest' }); }
    // 마지막 한글 글자의 조합이 끝난 뒤의 값으로 실행한다.
    else if (e.key === 'Enter') { e.preventDefault(); setTimeout(() => { if (opened) items[at]?.run(); }); }
    return;
  }
  if (e.key.startsWith('Arrow') && !(typed && !step)) { e.preventDefault(); move(e.key, typed); }
  else if (!typed && e.key.length === 1 && e.key !== ' ' && !e.ctrlKey && !e.altKey) input.focus();
});

/** 화살표 방향으로 가장 가까운 단추에 포커스를 옮긴다. 맨 위에서 더 올라가면 입력 칸으로 돌아간다. */
function move(key, fromInput) {
  const list = [...body.querySelectorAll('.pin-app, .file')];
  if (fromInput) { if (key === 'ArrowDown') list[0]?.focus(); return; }
  const now = document.activeElement.getBoundingClientRect(), level = key === 'ArrowLeft' || key === 'ArrowRight', sign = key === 'ArrowRight' || key === 'ArrowDown' ? 1 : -1;
  let best = null, least = Infinity;
  for (const e of list) {
    const r = e.getBoundingClientRect(), x = r.x + r.width / 2 - now.x - now.width / 2, y = r.y + r.height / 2 - now.y - now.height / 2;
    const ahead = (level ? x : y) * sign, aside = Math.abs(level ? y : x);
    if (ahead < 5 || (level && aside > 5)) continue;
    if (ahead * 3 + aside < least) { least = ahead * 3 + aside; best = e; }
  }
  if (best) best.focus(); else if (key === 'ArrowUp') input.focus();
}

body.addEventListener('pointermove', (e) => {
  const i = e.target.closest('[data-result]')?.dataset.result;
  if (i != null && Number(i) !== at) { at = Number(i); draw(); }
});

/* ---------- 끌어서 순서 바꾸기 ---------- */
root.addEventListener('pointerdown', (e) => {
  dropped = false;
  const item = e.target.closest('.pin-app');
  if (item && !e.button) drag = { item, x: e.clientX, y: e.clientY, id: e.pointerId, ghost: null };
});
root.addEventListener('pointermove', (e) => {
  if (!drag) return;
  const { item } = drag, grid = item.parentElement;
  if (!drag.ghost) {
    if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 6) return;
    root.setPointerCapture(drag.id);
    const r = item.getBoundingClientRect();
    drag.dx = drag.x - r.x; drag.dy = drag.y - r.y;
    drag.ghost = item.cloneNode(true);
    drag.ghost.classList.add('ghost');
    drag.ghost.style.width = `${r.width}px`;
    document.body.append(drag.ghost);
    item.classList.add('lifted');
  }
  drag.ghost.style.translate = `${e.clientX - drag.dx}px ${e.clientY - drag.dy}px`;
  // 미끄러지는 중인 단추가 아니라 격자 칸으로 자리를 정해야 앞뒤로 흔들리지 않는다.
  const g = grid.getBoundingClientRect(), list = [...grid.children], limit = (v, max) => Math.max(0, Math.min(max, Math.floor(v)));
  const col = limit((e.clientX - g.x) / (g.width / COLUMNS), COLUMNS - 1), row = limit((e.clientY - g.y) / (g.height / Math.ceil(list.length / COLUMNS)), 99);
  const to = Math.min(row * COLUMNS + col, list.length - 1), from = list.indexOf(item);
  if (to !== from) glide(() => grid.children, () => list[to][to > from ? 'after' : 'before'](item), grid);
});
function drop() {
  if (!drag) return;
  const { item, ghost } = drag;
  drag = null;
  if (!ghost) return;
  dropped = true;
  ghost.remove();
  item.classList.remove('lifted');
  pop(item.firstElementChild);
  // 지금 목록에 없어 보이지 않는 앱의 고정은 지우지 않고 뒤에 남긴다.
  const seen = [...item.parentElement.children].map((b) => b.dataset.id);
  savePins([...seen, ...(hooks.option('start_pins') ?? []).filter((id) => !seen.includes(id))]);
}
root.addEventListener('pointerup', drop);
root.addEventListener('pointercancel', drop);
