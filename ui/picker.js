// 날씨 지역과 세계 시각 도시를 고르는 카드: 검색 칸, 결과 목록, 고른 곳을 비추는 지구본.
import { icons } from './icons.js';
import { typing } from './island.js';
import { globe } from './globe.js';
import { morph, say } from './motion.js';
import { chosen, far, join, loadDongs, near, popular } from './places.js';
import { popover } from './popover.js';

const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const root = document.querySelector('#city'), $ = (s) => root.querySelector(s);
const input = $('input'), list = $('.results'), pin = $('.city-pin');
let hooks, kind = 'weather', items = [], at = 0, state = '', round = 0, world = null, picked = null, leaving, waiting, back = null;

/** changed, top: 카드 공통. settings(): 지금 설정, save(kind, 도시), calm(), tone(): 강조색. */
export const setup = (h) => { hooks = h; };
const card = popover(root, () => {}, '.start-find, .results, .city-globe', () => hooks);
export const opened = () => card.opened();

const timeAt = (zone) => { const h24 = hooks.settings().clock_24; return new Intl.DateTimeFormat('ko-KR', { timeZone: zone, hour: h24 ? '2-digit' : 'numeric', minute: '2-digit', hourCycle: h24 ? 'h23' : 'h12' }).format(new Date()); };
const dayAt = (zone) => new Intl.DateTimeFormat('ko-KR', { timeZone: zone, month: 'long', day: 'numeric', weekday: 'short' }).format(new Date());

function drawList() {
  const now = chosen(kind, hooks.settings()), on = (p) => p.name === now.name && Math.abs(p.lat - now.lat) < .02;
  morph(list, items.map((p, i) => `<button class="result ${i === at ? 'on' : ''}" data-id="${i}" role="option" aria-selected="${i === at}"><i class="${on(p) ? 'tint' : ''}">${on(p) ? icons.check : icons.pin}</i>
    <span><b>${esc(p.name)}</b><span class="sub">${esc(p.region)}</span></span>${kind === 'world' ? `<span class="dim num">${timeAt(p.zone)}</span>` : ''}</button>`).join('')
    + (state ? `<p class="sub city-state" role="status">${state}</p>` : ''));
  list.style.height = `${Math.min(4, items.length) * 46 + (state && items.length < 4 ? 42 : 0)}px`;
}
function caption(p) {
  say($('.city-name'), p.name);
  say($('.city-sub'), kind === 'world' ? [p.region, dayAt(p.zone)].filter(Boolean).join(' · ') : p.region);
  say($('.city-time'), kind === 'world' ? timeAt(p.zone) : '');
}
/** 고르기 전에도 가리킨 도시로 지구본이 돌아간다. */
function show(p, zoom) {
  if (!p) return;
  caption(p);
  world?.fly(p, zoom);
}
function choose(i, look = true) {
  if (picked || !items.length) return;
  at = Math.max(0, Math.min(items.length - 1, i));
  drawList();
  if (look) show(items[at]);
}

function update() {
  const q = input.value.trim(), mine = ++round;
  clearTimeout(waiting);
  picked = null; clearTimeout(leaving); root.classList.remove('picked');
  const close = q ? near(q) : popular(kind);
  Object.assign(list, { scrollTop: 0 });
  items = close; state = '';
  if (q && close.length < 4) {
    state = '더 찾는 중…';
    waiting = setTimeout(async () => {
      let more = [], failed = false;
      try { more = await far(q); } catch { failed = true; }
      if (mine !== round || !card.opened()) return;
      const had = items.length;
      items = join(close, more);
      state = failed ? '인터넷에 연결할 수 없어 저장된 곳만 보여 줍니다.' : items.length ? '' : '찾는 곳이 없습니다. 다른 이름으로도 찾아보세요.';
      drawList(); if (!had) show(items[0]);
    }, 350);
  }
  if (!q) at = Math.max(0, items.findIndex((p) => p.name === chosen(kind, hooks.settings()).name));
  else at = 0;
  drawList();
  if (q) show(items[0]);
}

/** 고르면 가까이 다가가 보여 준 뒤 닫는다. */
async function pick(i) {
  const p = items[i];
  if (!p || picked) return;
  choose(i, false);
  picked = p;
  root.classList.add('picked');
  show(p, 1.35);
  await hooks.save(kind, p);
  drawList();
  leaving = setTimeout(() => { const next = back; close(true); next?.(); }, hooks.calm() ? 700 : 1500);
}

function start() {
  if (world) return;
  const canvas = $('canvas');
  try {
    world = globe(canvas, { calm: hooks.calm, tone: hooks.tone, moved: ({ x, y, seen }) => { pin.style.translate = `${x}px ${y}px`; pin.classList.toggle('seen', seen); } });
  } catch (e) { console.error(e); }
  root.classList.toggle('flat', !world);
  let last;
  canvas.addEventListener('pointerdown', (e) => { last = e; canvas.setPointerCapture(e.pointerId); });
  canvas.addEventListener('pointermove', (e) => { if (last) { world?.drag(e.clientX - last.clientX, e.clientY - last.clientY); last = e; } });
  for (const type of ['pointerup', 'pointercancel']) canvas.addEventListener(type, () => { last = null; });
}

/** then: 고른 뒤 돌아갈 화면을 여는 함수 */
export async function open(next, anchor, then = null) {
  if (card.opened()) { const again = kind === next; close(again); if (again) return; }
  kind = next; back = then;
  input.value = '';
  input.placeholder = kind === 'world' ? '세계 시각 도시 검색' : '도시나 동네 검색 (예: 역삼동)';
  root.setAttribute('aria-label', kind === 'world' ? '세계 시각 도시' : '날씨 지역');
  update();
  loadDongs().then(() => { if (card.opened() && input.value) update(); });
  card.toggle(anchor);
  start();
  const now = chosen(kind, hooks.settings());
  // 반 바퀴 가까이 돌아 들어온다.
  world?.jump(now.lon - 130, now.lat * .3, .8);
  show(now);
  list.querySelector('.on')?.scrollIntoView({ block: 'nearest' });
  await typing(true);
  if (card.opened()) input.focus();
}
export function close(restore = false) {
  if (!card.opened()) return;
  round++; picked = null; back = null;
  clearTimeout(waiting); clearTimeout(leaving);
  root.classList.remove('picked');
  input.blur();
  card.close();
  typing(false, restore);
}

input.addEventListener('input', update);
input.addEventListener('keydown', (e) => {
  if (e.isComposing && e.key !== 'Enter') return;
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    if (items.length) choose((at + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length);
    list.querySelector('.on')?.scrollIntoView({ block: 'nearest' });
  } else if (e.key === 'Enter') {
    e.preventDefault();
    // 마지막 한글 글자의 조합이 끝난 뒤의 값으로 고른다.
    setTimeout(() => pick(at));
  } else if (e.key === 'Escape') close(true);
});
// 목록이 커서 아래에서 바뀐 것만으로 고른 줄이 옮겨 가지 않게, 커서가 실제로 움직일 때만 따른다.
list.addEventListener('pointermove', (e) => { const i = e.target.closest('[data-id]')?.dataset.id; if (i != null && +i !== at) choose(+i); });
list.addEventListener('click', (e) => { const i = e.target.closest('[data-id]')?.dataset.id; if (i != null) pick(+i); });
// 목록이나 지구본을 눌러도 바로 글자를 칠 수 있게 입력 칸의 포커스를 지킨다.
root.addEventListener('mousedown', (e) => { if (e.target !== input) e.preventDefault(); });
addEventListener('blur', () => setTimeout(() => { if (card.opened() && !document.hasFocus()) close(false); }, 150));
setInterval(() => { if (card.opened() && kind === 'world') { drawList(); caption(picked ?? (input.value ? items[at] : null) ?? items[at] ?? chosen(kind, hooks.settings())); } }, 20000);
