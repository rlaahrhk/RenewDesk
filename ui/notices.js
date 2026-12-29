// Windows 알림을 대신 띄우는 카드와 퀵패널의 알림 목록.
import { icons } from './icons.js';
import { appIcons, loadIcon } from './island.js';
import { play } from './motion.js';

const { invoke } = window.__TAURI__.core;
const root = document.querySelector('#toasts');
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const MAX = 3;
let list = [], hooks;
const timers = new Map();

/** changed: 카드 자리가 바뀜, option: 설정 값, draw: 퀵패널 다시 그리기, close: 퀵패널 닫기, fail: 오류 알리기. */
export const setup = (h) => { hooks = h; };
export const count = () => list.length;

export function ago(ms) {
  const m = Math.floor((Date.now() - ms) / 60000);
  if (m < 1) return '방금';
  if (m < 60) return `${m}분 전`;
  return m < 1440 ? `${Math.floor(m / 60)}시간 전` : `${Math.floor(m / 1440)}일 전`;
}
const picture = (n) => `<i class="n-icon" data-icon="${esc(n.app)}">${appIcons.get(n.app) ? `<img src="${appIcons.get(n.app)}" alt="">` : icons.bell}</i>`;

function content(n, hide) {
  return `<div class="n-head">${picture(n)}<span class="sub">${esc(n.name)} · ${ago(n.at)}</span><button class="n-x" data-do="remove" title="지우기">${icons.close}</button></div>
    <div class="n-main">${n.picture && !hide ? `<img class="n-photo" src="${n.picture}" alt="">` : ''}<div class="n-text"><b>${esc(hide ? '새 알림' : n.title)}</b>${n.body && !hide ? `<p>${esc(n.body)}</p>` : ''}</div></div>
    ${n.buttons.length && !hide ? `<div class="n-buttons">${n.buttons.map((b, i) => `<button data-do="press" data-at="${i}">${esc(b)}</button>`).join('')}</div>` : ''}`;
}
function fillIcons(box, items) {
  for (const id of new Set(items.map((n) => n.app))) {
    loadIcon(id)?.then(() => { for (const e of box.querySelectorAll('.n-icon')) if (e.dataset.icon === id && appIcons.get(id)) e.innerHTML = `<img src="${appIcons.get(id)}" alt="">`; });
  }
}

/* ---------- 떠오르는 카드 ---------- */
const side = () => (hooks.option('toast_side') === 'left' ? -40 : 40);

/** 열려 있는 카드와 겹치면 가까운 빈 옆자리로 비켜선다. 자리가 없으면 그대로 둔다. */
export function avoid() {
  if (!root.children.length) return;
  const moved = parseFloat(root.style.translate) || 0;
  // 옮기는 중이어도 원래 자리를 기준으로 고른다.
  const home = root.offsetLeft, w = root.offsetWidth, top = root.offsetTop, bottom = top + root.offsetHeight;
  const others = [...document.querySelectorAll('.card.open, #menu:not([hidden]), #island:is([data-view=search], [data-view=buds]), #w-chzzk.alert')].map((e) => e.getBoundingClientRect()).filter((r) => r.width && r.top < bottom && r.bottom > top);
  const free = (x) => x >= 12 && x + w <= innerWidth - 12 && others.every((r) => x + w + 8 <= r.left || x >= r.right + 8);
  const spots = [home, ...others.flatMap((r) => [Math.floor(r.left) - 10 - w, Math.ceil(r.right) + 10])].filter((x, i) => (i === 0 && !others.some((r) => x + w > r.left && x < r.right)) || free(x));
  const x = (spots.sort((a, b) => Math.abs(a - home) - Math.abs(b - home))[0] ?? home) - home;
  if (x !== moved) root.style.translate = `${x}px`;
}

function wait(card) {
  clearTimeout(timers.get(card));
  timers.set(card, setTimeout(() => hide(card), hooks.option('toast_ms')));
}
function hide(card) {
  clearTimeout(timers.get(card));
  if (!timers.delete(card)) return;
  card.classList.remove('hit');
  const gone = play(card, [{ opacity: 1, translate: '0px' }, { opacity: 0, translate: `${side()}px` }], 200, 'ease-in', { fill: 'forwards' });
  const end = () => {
    const rest = [...root.children].filter((c) => c !== card), before = rest.map((c) => c.getBoundingClientRect().y);
    card.remove();
    rest.forEach((c, i) => { const y = before[i] - c.getBoundingClientRect().y; if (y) play(c, [{ translate: `0px ${y}px` }, { translate: '0px 0px' }], 260); });
    hooks.changed();
  };
  if (gone) gone.onfinish = end; else end();
}

function show(n) {
  root.querySelectorAll('.toast').forEach((c) => { if (c.dataset.notice === String(n.id)) hide(c); });
  const live = [...timers.keys()];
  if (live.length >= MAX) hide(live[0]);
  const card = document.createElement('article');
  card.className = 'toast card hit';
  card.dataset.notice = n.id;
  card.innerHTML = content(n, !hooks.option('toast_text'));
  card.addEventListener('pointerenter', () => clearTimeout(timers.get(card)));
  card.addEventListener('pointerleave', () => { if (timers.has(card)) wait(card); });
  root.append(card);
  // 처음 뜨는 카드는 미끄러지지 않고 빈자리에서 바로 나타난다.
  if (root.children.length === 1) { root.style.transition = 'none'; avoid(); root.offsetWidth; root.style.transition = ''; }
  fillIcons(card, [n]);
  wait(card);
  play(card, [{ opacity: 0, translate: `${side()}px`, scale: .94 }, { opacity: 1, translate: '0px', scale: 1 }], 420, 'cubic-bezier(.3, 1.28, .45, 1)');
  hooks.changed();
}

/** Rust가 보낸 목록. fresh는 방금 온 알림의 번호. panel이 열려 목록이 보이고 있으면 카드는 띄우지 않는다. */
export function receive({ list: next, fresh }, visible) {
  list = next;
  for (const card of [...timers.keys()]) if (!list.some((n) => String(n.id) === card.dataset.notice)) hide(card);
  if (!visible) for (const n of fresh.slice(0, MAX).reverse().map((id) => list.find((n) => n.id === id))) if (n) show(n);
}

/* ---------- 누르기 ---------- */
async function press(id, name, button = null) {
  try { await invoke('notice_action', { name, id, button }); } catch (e) { hooks.fail(String(e)); }
}
function click(e) {
  const box = e.target.closest('[data-notice]');
  if (!box) return;
  e.stopPropagation();
  const b = e.target.closest('[data-do]'), id = Number(box.dataset.notice);
  if (b?.dataset.do === 'remove') {
    press(id, 'remove');
    list = list.filter((n) => n.id !== id);
  } else {
    press(id, 'open', b ? Number(b.dataset.at) : null);
    hooks.close();
  }
  if (timers.has(box)) hide(box); else hooks.draw();
}
root.addEventListener('click', click);
document.querySelector('#panel').addEventListener('click', click);
export function clear() { list = []; press(0, 'clear'); hooks.draw(); }

/* ---------- 퀵패널 화면 ---------- */
export function render(head, notice) {
  const items = list.slice(0, 40);
  queueMicrotask(() => fillIcons(document.querySelector('#panel-body'), items));
  return `${head}${notice}<div class="scroll">${items.length ? `${items.map((n) => `<div class="notice-row" data-notice="${n.id}" data-id="${n.id}">${content(n)}</div>`).join('')}<div class="group"><button class="row" data-act="clear-notices"><span>모두 지우기</span></button></div>` : '<p class="sub n-empty">새 알림이 없습니다.</p>'}<div class="group"><button class="row" data-act="open-notifications"><span>Windows 알림 설정</span></button></div></div>`;
}
