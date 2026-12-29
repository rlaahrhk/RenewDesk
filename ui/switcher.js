// Alt+Tab 창 전환기. 키 입력은 Rust 후크가 보내고, 고르는 일은 여기서 한다.
import { find, toHangul } from './hangul.js';
import { fade, rise, stagger, swap } from './motion.js';

const { invoke } = window.__TAURI__.core;
const PAD = 12, FOOT = 38;
/** 고른 크기 배율에 맞춘 카드. 그림이 주로 커지고 글자는 조금만 커진다. */
function sized(k) {
  const name = Math.round(38 + (k - 1) * 16), shot = Math.round(122 * k);
  return { k, name, shot, w: Math.round(202 * k) + 12, h: shot + name + 12, gap: 6 };
}
let CARD = sized(1);
const root = document.querySelector('#switcher'), list = document.querySelector('#switch-list');
const frame = document.querySelector('#switch-frame'), queryBox = document.querySelector('#switch-query');
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const thumbs = new Map(), cards = new Map();

let all = [], shown = [], at = 0, query = '', open = false, hooks = {}, timer, round = 0;

export const setup = (h) => { hooks = h; };

function card(w) {
  const e = document.createElement('div');
  e.className = 'win';
  e.dataset.hwnd = w.hwnd;
  e.innerHTML = `<div class="shot"><img class="thumb" alt="" hidden draggable="false">${w.icon ? `<img class="big" src="${w.icon}" alt="" draggable="false">` : ''}
    <b class="no"></b><button class="x" title="창 닫기">✕</button></div>
    <div class="name">${w.icon ? `<img src="${w.icon}" alt="" draggable="false">` : ''}<span><b>${esc(w.title)}</b><span class="sub">${esc(w.app)}${w.minimized ? ' · 최소화됨' : ''}</span></span></div>`;
  return e;
}

function paintThumb(hwnd) {
  const e = cards.get(hwnd), src = thumbs.get(hwnd);
  if (!e || !src) return;
  const img = e.querySelector('.thumb');
  const first = img.hidden;
  img.src = src;
  img.hidden = false;
  if (first && open) fade(img);
  e.querySelector('.big')?.remove();
}

function filter() {
  if (!query) { queryBox.textContent = '입력해서 창 찾기'; return all; }
  const hits = all.map((w) => [w, find(`${w.title} ${w.app}`, query)]).filter(([, how]) => how);
  const hangul = hits.length > 0 && hits.every(([, how]) => how === 'hangul');
  queryBox.textContent = hangul ? toHangul(query) : query;
  return hits.map(([w]) => w);
}

function draw() {
  const k = hooks.option('switch_size');
  if (CARD.k !== k || !root.style.getPropertyValue('--win-w')) {
    CARD = sized(k);
    for (const [name, v] of [['w', CARD.w], ['h', CARD.h], ['shot', CARD.shot], ['name', CARD.name], ['text', 12 + (k - 1) * 4], ['icon', 20 + (k - 1) * 12]]) root.style.setProperty(`--win-${name}`, `${v}px`);
  }
  queryBox.classList.toggle('typed', !!query);
  shown = filter();
  at = Math.max(0, Math.min(at, shown.length - 1));
  const limit = Math.max(2, Math.min(hooks.option('switch_cols'), Math.floor((innerWidth - 40 - PAD * 2) / (CARD.w + CARD.gap))));
  // 검색으로 줄어도 아래 안내가 들어갈 너비는 남긴다.
  const cols = Math.max(2, Math.min(limit, shown.length));
  const rows = Math.max(1, Math.ceil(shown.length / cols)), fit = Math.floor((innerHeight - 60 - PAD - FOOT + CARD.gap) / (CARD.h + CARD.gap)), seen = Math.max(1, Math.min(hooks.option('switch_rows'), rows, fit));
  const row = Math.floor(at / cols), first = Math.max(0, Math.min(rows - seen, row - seen + 1));
  const place = (e, i) => { e.style.translate = `${(i % cols) * (CARD.w + CARD.gap)}px ${(Math.floor(i / cols) - first) * (CARD.h + CARD.gap)}px`; };

  for (const [hwnd, e] of cards) e.classList.toggle('gone', !shown.some((w) => w.hwnd === hwnd));
  shown.forEach((w, i) => {
    const e = cards.get(w.hwnd);
    place(e, i);
    e.classList.toggle('on', i === at);
    e.querySelector('.no').textContent = i < 9 ? i + 1 : '';
  });
  frame.hidden = !shown.length;
  place(frame, at);
  const none = document.querySelector('#switch-empty');
  if (none.hidden === !shown.length) { none.hidden = shown.length > 0; if (!none.hidden) swap(none); }

  const width = cols * (CARD.w + CARD.gap) - CARD.gap + PAD * 2, listH = seen * (CARD.h + CARD.gap) - CARD.gap;
  list.style.height = `${listH}px`;
  Object.assign(root.style, { width: `${width}px`, height: `${listH + PAD + FOOT}px`, left: `${(innerWidth - width) / 2}px` });
  if (open) hooks.changed();
}

function show() {
  if (!open) return;
  root.hidden = false;
  root.offsetWidth;
  root.classList.add('open');
  // 카드 자리는 translate가 정하므로 안쪽만 움직인다.
  stagger(shown.map((w) => cards.get(w.hwnd).firstElementChild), (e, delay) => rise(e, delay, 16), 18);
  hooks.changed();
}

function start(windows, reverse, id) {
  round = id;
  if (!hooks.option('switch_minimized')) windows = windows.filter((w) => !w.minimized);
  clearTimeout(timer);
  open = true; query = ''; all = windows;
  at = reverse ? windows.length - 1 : Math.min(1, windows.length - 1);
  list.querySelectorAll('.win').forEach((e) => e.remove());
  cards.clear();
  for (const hwnd of thumbs.keys()) if (!windows.some((w) => w.hwnd === hwnd)) thumbs.delete(hwnd);
  for (const w of windows) { const e = card(w); cards.set(w.hwnd, e); list.append(e); paintThumb(w.hwnd); }
  root.classList.remove('open');
  draw();
  hooks.opened();
  // 짧게 눌러 바로 바꿀 때는 화면을 띄우지 않는다.
  timer = setTimeout(show, 70);
}

function finish(hwnd) {
  if (!open) return;
  open = false;
  clearTimeout(timer);
  invoke('window_action', { hwnd: hwnd ?? 0, action: hwnd ? 'switch' : 'end', round });
  root.classList.remove('open');
  hooks.changed();
  timer = setTimeout(() => { root.hidden = true; hooks.changed(); }, 160);
}
export const cancel = () => finish(null);

function remove(hwnd) {
  invoke('window_action', { hwnd, action: 'close' });
  all = all.filter((w) => w.hwnd !== hwnd);
  draw();
}

function key(name, shift) {
  const n = shown.length, step = (d) => { if (n) at = (at + d + n) % n; };
  const cols = Math.round((root.offsetWidth - PAD * 2 + CARD.gap) / (CARD.w + CARD.gap)) || 1;
  if (name === 'Tab') step(shift ? -1 : 1);
  else if (name === 'ArrowRight') step(1);
  else if (name === 'ArrowLeft') step(-1);
  else if (name === 'ArrowDown') { if (at + cols < n) at += cols; }
  else if (name === 'ArrowUp') { if (at >= cols) at -= cols; }
  else if (name === 'Enter') return finish(shown[at]?.hwnd);
  else if (name === 'Delete') { if (n) remove(shown[at].hwnd); return; }
  else if (/^[1-9]$/.test(name)) { if (shown[name - 1]) finish(shown[name - 1].hwnd); return; }
  else if (name === 'Backspace') { query = query.slice(0, -1); at = 0; }
  else if (name.length === 1 && !(name === ' ' && !query)) { query += shift ? name : name.toLowerCase(); at = 0; }
  draw();
}

export function onEvent(e) {
  if (e.type === 'open') start(e.windows, e.reverse, e.round);
  else if (e.type === 'thumb') { if (e.image) { thumbs.set(e.hwnd, e.image); paintThumb(e.hwnd); } }
  else if (!open) return;
  else if (e.type === 'key') key(e.key, e.shift);
  else if (e.type === 'release') finish(shown[at]?.hwnd);
  else cancel();
}

root.addEventListener('click', (e) => {
  const hwnd = Number(e.target.closest('.win')?.dataset.hwnd);
  if (!hwnd) return;
  if (e.target.closest('.x')) remove(hwnd); else finish(hwnd);
});
addEventListener('resize', () => { if (open) draw(); });
