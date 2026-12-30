// 앱 아이콘에 커서를 올리면 뜨는 창 미리보기. Windows 작업 표시줄처럼 고르고, 닫고, 잠깐 비춰 본다.
import { fade, rise, stagger, swap } from './motion.js';

const { invoke } = window.__TAURI__.core;
const CARD = { w: 212, h: 158, gap: 4 }, PAD = 8, EDGE = 10;
const OPEN_MS = 400, MOVE_MS = 80, CLOSE_MS = 300, PEEK_MS = 500, SHOT_MS = 1000;
const root = document.querySelector('#preview'), box = document.querySelector('#preview > .card-body'), bar = document.querySelector('#apps');
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const cards = new Map(), thumbs = new Map(), order = new Map();

let hooks = {}, id = null, anchor = null, round = 0, peeking = false;
let opening, closing, peekTimer, hiding;

/** apps(): 바의 앱 목록, ready(): 지금 띄워도 되는지, option(key), changed(), calm() */
export const setup = (h) => { hooks = h; };

/** 창 순서는 쓸 때마다 바뀌므로 처음 본 순서로 둔다. */
export function remember(apps) {
  const now = new Set(apps.flatMap((a) => a.windows));
  for (const hwnd of order.keys()) if (!now.has(hwnd)) { order.delete(hwnd); thumbs.delete(hwnd); }
  for (const hwnd of now) if (!order.has(hwnd)) order.set(hwnd, (remember.next = (remember.next ?? 0) + 1));
}

function card(w) {
  const e = document.createElement('div');
  e.className = 'peek';
  e.dataset.hwnd = w.hwnd;
  e.innerHTML = `<div class="peek-head">${w.icon ? `<img src="${w.icon}" alt="" draggable="false">` : ''}<b></b><button class="x" title="닫기">✕</button></div>
    <button class="shot"><img class="thumb" alt="" hidden draggable="false">${w.icon ? `<img class="big" src="${w.icon}" alt="" draggable="false">` : ''}</button>`;
  return e;
}

function paint(hwnd) {
  const e = cards.get(hwnd), src = thumbs.get(hwnd);
  if (!e || !src) return;
  const img = e.querySelector('.thumb'), first = img.hidden;
  if (img.src !== src) img.src = src;
  if (!first) return;
  img.hidden = false;
  fade(img);
  e.querySelector('.big')?.remove();
}

function draw(list) {
  for (const [hwnd, e] of cards) if (!list.some((w) => w.hwnd === hwnd)) { e.remove(); cards.delete(hwnd); }
  for (const w of list) {
    let e = cards.get(w.hwnd);
    if (!e) { e = card(w); cards.set(w.hwnd, e); box.append(e); paint(w.hwnd); }
    const name = e.querySelector('b'), title = w.title || w.app, old = name.textContent;
    if (old !== title) { name.textContent = title; if (old) swap(name); }
    e.querySelector('.shot').setAttribute('aria-label', `${title}${w.minimized ? ' (최소화됨)' : ''}`);
    e.classList.toggle('min', w.minimized);
  }
  place(list.length);
}

function place(n) {
  if (!anchor?.isConnected) return;
  const cols = Math.max(1, Math.min(n, Math.floor((innerWidth - EDGE * 2 - PAD * 2 + CARD.gap) / (CARD.w + CARD.gap))));
  const width = cols * (CARD.w + CARD.gap) - CARD.gap + PAD * 2, a = anchor.getBoundingClientRect();
  Object.assign(root.style, { width: `${width}px`, left: `${Math.max(EDGE, Math.min(innerWidth - width - EDGE, a.x + a.width / 2 - width / 2))}px` });
  hooks.changed();
}

const load = async (app) => (await invoke('app_windows', { id: app })).sort((a, b) => (order.get(a.hwnd) ?? 1e9) - (order.get(b.hwnd) ?? 1e9));

/** 열려 있는 동안 창 그림과 제목을 새로 고친다. 창이 무거우면 그만큼 쉬어 간다. */
async function follow(mine, list) {
  while (mine === round) {
    const from = performance.now();
    await Promise.all(list.filter((w) => !w.minimized).map(async (w) => {
      const image = await invoke('window_shot', { hwnd: w.hwnd }).catch(() => null);
      if (image && mine === round) { thumbs.set(w.hwnd, image); paint(w.hwnd); }
    }));
    await new Promise((r) => setTimeout(r, Math.max(SHOT_MS, (performance.now() - from) * 4)));
    if (mine !== round) return;
    list = await load(id).catch(() => []);
    if (mine !== round) return;
    if (!list.length) { close(); return; }
    draw(list);
  }
}

async function show(button) {
  const mine = ++round, app = button.dataset.app;
  const list = await load(app).catch(() => []);
  // 목록을 기다리는 사이 커서가 떠났거나 다른 것이 열렸으면 그만둔다.
  if (mine !== round || !hooks.ready()) return;
  if (!list.length) { close(); return; }
  const fresh = id === null;
  endPeek();
  clearTimeout(hiding);
  id = app; anchor = button;
  cards.clear();
  box.replaceChildren();
  // 처음 뜰 때는 옆에서 미끄러지지 않고 제자리에서 올라온다.
  if (fresh) root.style.transition = 'none';
  root.hidden = false;
  draw(list);
  root.offsetWidth;
  root.style.transition = '';
  root.classList.add('open');
  stagger(box.children, (e, delay) => rise(e, delay, fresh ? 10 : 0), 18);
  hooks.changed();
  follow(mine, list);
}

export function close() {
  clearTimeout(opening); clearTimeout(closing);
  round++;
  endPeek();
  if (id === null) return;
  id = null; anchor = null;
  root.classList.remove('open');
  hooks.changed();
  hiding = setTimeout(() => { root.hidden = true; box.replaceChildren(); cards.clear(); hooks.changed(); }, hooks.calm() ? 0 : 180);
}

const leaveSoon = () => { clearTimeout(closing); closing = setTimeout(close, CLOSE_MS); };

function endPeek() {
  clearTimeout(peekTimer);
  if (peeking) { peeking = false; invoke('peek_window', { hwnd: 0 }); }
}
function peek(hwnd) {
  clearTimeout(peekTimer);
  if (!hooks.option('preview_peek')) return;
  // 한 번 비추기 시작하면 옆 창으로 옮길 때는 바로 바뀐다.
  peekTimer = setTimeout(() => { peeking = true; invoke('peek_window', { hwnd }); }, peeking ? 0 : PEEK_MS);
}

bar.addEventListener('pointerover', (e) => {
  const button = e.target.closest('.app');
  if (!button || button.contains(e.relatedTarget)) return;
  clearTimeout(opening);
  const app = hooks.apps().find((a) => a.id === button.dataset.app);
  if (!app?.windows.length || !hooks.option('app_preview') || !hooks.ready()) { if (id !== null) leaveSoon(); return; }
  clearTimeout(closing);
  if (id !== app.id) opening = setTimeout(() => show(button), id === null ? OPEN_MS : MOVE_MS);
});
bar.addEventListener('pointerleave', () => { clearTimeout(opening); if (id === null) round++; else leaveSoon(); });
root.addEventListener('pointerenter', () => { clearTimeout(opening); clearTimeout(closing); });
root.addEventListener('pointerleave', () => { endPeek(); if (id !== null) leaveSoon(); });
root.addEventListener('pointerover', (e) => {
  const one = e.target.closest('.peek');
  if (one && !one.contains(e.relatedTarget)) peek(Number(one.dataset.hwnd));
});

async function shut(one) {
  endPeek();
  await invoke('window_action', { hwnd: Number(one.dataset.hwnd), action: 'close' });
  // 저장할지 묻느라 닫히지 않는 창도 있으므로, 실제로 닫힌 것만 뺀다.
  setTimeout(async () => {
    if (id === null) return;
    const mine = round, list = await load(id).catch(() => []);
    if (mine !== round) return;
    if (list.length) draw(list); else close();
  }, 250);
}
root.addEventListener('click', (e) => {
  const one = e.target.closest('.peek');
  if (!one) return;
  if (e.target.closest('.x')) { shut(one); return; }
  close();
  invoke('window_action', { hwnd: Number(one.dataset.hwnd), action: 'switch' });
});
root.addEventListener('auxclick', (e) => {
  const one = e.target.closest('.peek');
  if (one && e.button === 1) shut(one);
});
