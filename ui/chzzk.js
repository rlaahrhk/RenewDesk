// 치지직 위젯: 바에는 로고만 두고, 팔로우한 스트리머가 방송을 켜면 알약이 커져 알리고 돌아간다. 로고를 누르면 방송 중과 오프라인 목록이 뜬다.
import { icons } from './icons.js';
import { morph, still } from './motion.js';
import { popover } from './popover.js';

const { invoke } = window.__TAURI__.core;
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const SHOW = 3000, WIDTH = 320;
let state = { step: 'off', link: '', live: [], all: [] }, hooks, waiting = [];

/** changed: 카드 자리가 바뀜, top: 바가 위에 있는지, option: 설정 값, main: 주 모니터의 바인지, redraw: 알약 다시 그리기. */
export const setup = (h) => { hooks = h; };
export const current = () => state;

const face = (c) => (c.image ? `<img class="cz-face" src="${esc(c.image)}?type=f120_120_na" alt="" loading="lazy" draggable="false">` : `<span class="cz-face none">${esc([...c.name][0] ?? '?')}</span>`);

/** "3시간 12분째 방송 중" */
export function lasted(since, now = Date.now()) {
  if (!since) return '방송 중';
  const m = Math.max(0, Math.floor((now - since) / 60000)), h = Math.floor(m / 60);
  if (!m) return '방금 시작';
  return `${[h && `${h}시간`, m % 60 && `${m % 60}분`].filter(Boolean).join(' ')}째 방송 중`;
}
const byName = new Intl.Collator('ko-KR', { numeric: true }).compare;

/** 방송 중임을 알리는 빨간 점. 고리가 퍼져 나간다. */
const DOT = '<i class="cz-dot" aria-hidden="true"></i>';
// CSS 애니메이션으로 두면 이 작은 점 때문에 화면 전체를 주사율대로 계속 다시 그린다. 1.8초마다 퍼지는 모양을 열두 번에 나눠 그린다.
let beat = 0;
setInterval(() => {
  beat = (beat + 1) % 16;
  if (beat > 12 || still()) return;
  const p = 1 - (1 - beat / 12) ** 2;
  for (const e of document.querySelectorAll('.cz-dot')) {
    if (!e.offsetParent) continue;
    e.style.setProperty('--ring', (1 + 1.8 * p).toFixed(2));
    e.style.setProperty('--fade', (.7 * (1 - p)).toFixed(2));
  }
}, 112);
const viewers = (l) => (l.viewers ? `<span class="cz-viewers" title="시청자 수">${icons.viewer}<b class="num">${l.viewers.toLocaleString('ko-KR')}</b>명</span>` : '');
const tag = (l) => `<span class="cz-tag">${esc(l.category || '주제 없음')}</span>`;

/* ---------- 목록 카드 ---------- */
const liveRow = (l) => `<button class="cz-row live" data-id="${esc(l.id)}" data-href="https://chzzk.naver.com/live/${esc(l.id)}">${face(l)}<span class="cz-text"><span class="cz-top"><b>${esc(l.name)}</b><span class="sub num">${DOT}${lasted(l.since)}</span></span>
  <span class="cz-mid"><span class="cz-title">${esc(l.title || '제목 없음')}</span>${viewers(l)}</span><span class="cz-about">${tag(l)}</span></span></button>`;
const offRow = (c) => `<button class="cz-row off" data-id="${esc(c.id)}" data-href="https://chzzk.naver.com/${esc(c.id)}">${face(c)}<b>${esc(c.name)}</b></button>`;

/** 브라우저에서 팔로우 목록을 가져오는 동안 할 일. 설정 화면에도 쓴다. */
export const LINKING = {
  open: '인터넷 창에 연 치지직 화면에서 팔로우 목록을 읽는 중입니다. 잠시 그대로 두세요.',
  login: '인터넷 창에서 네이버에 로그인해 주세요. 로그인하면 이어서 가져옵니다.',
  late: '팔로우 목록을 가져오지 못했습니다. 다시 눌러 주세요.',
};
const link = (name) => `<button class="gh-open" data-act="chzzk-connect">${name}</button>`;
function body() {
  if (state.link && !state.all.length) return `<p class="sub">${LINKING[state.link]}</p>${link('다시 열기')}`;
  if (state.step === 'off') return `<p class="sub">이미 로그인한 인터넷 창에서 팔로우 목록만 가져옵니다. 앱에서 따로 로그인하지 않습니다.</p>${link('치지직 연결')}`;
  if (state.step === 'failed') return '<p class="sub">치지직에서 답을 받지 못했습니다. 잠시 뒤 다시 확인합니다.</p>';
  if (state.step !== 'ok') return '<p class="sub">팔로우한 스트리머를 불러오는 중…</p>';
  const on = new Set(state.live.map((l) => l.id)), live = [...state.live].sort((a, b) => (b.viewers || 0) - (a.viewers || 0) || b.since - a.since), off = state.all.filter((c) => !on.has(c.id)).sort((a, b) => byName(a.name, b.name));
  return `<section><h2>방송 중 <b class="num">${live.length}</b></h2>${live.map(liveRow).join('') || '<p class="sub">지금 방송 중인 스트리머가 없습니다.</p>'}</section>
    ${off.length ? `<section><h2>오프라인 <b class="num">${off.length}</b></h2>${off.map(offRow).join('')}</section>` : ''}`;
}
const draw = () => morph(card.body, `<header>치지직</header>${body()}`);
export const card = popover($('#chzzk'), draw, 'header, h2, .cz-row.live, section > p', () => hooks);
setInterval(() => { if (card.opened()) draw(); }, 30000);

export function toggle(anchor) {
  if (!card.opened()) { hide(); invoke('act', { name: 'chzzk' }).catch(() => {}); }
  card.toggle(anchor);
}
export function close() { card.close(); }

/* ---------- 알약 ---------- */
/** 연결하기 전에도 로고를 보여, 눌러서 연결할 수 있게 한다. 아무도 방송하지 않으면 로고가 흐려진다. */
export function pill() {
  // 커져 있는 동안에는 다시 그리지 않게 같은 내용을 준다.
  if (grown) return rest;
  const n = state.live.length;
  return rest = [`<span class="cz-logo${n ? ' on' : ''}">${icons.chzzk}${n ? DOT : ''}</span>`, state.step === 'off' ? '눌러서 치지직 연결' : n ? `치지직 · ${n}명 방송 중` : state.step === 'ok' ? '치지직 · 방송 중인 스트리머 없음' : '치지직'];
}

/* ---------- 방송을 켰을 때 ---------- */
// 알약이 그대로 커져서 보여 준다. 알약이 바에 없거나 커질 자리가 없으면 따로 카드(pop)를 띄운다.
const pop = $('#chzzk-live');
let hiding, closing, grown = null, rest = null, over = false;
const later = (ms = SHOW) => { clearTimeout(hiding); hiding = setTimeout(hide, ms); };

function grow(own, html) {
  const small = { width: own.offsetWidth, height: own.offsetHeight }, spare = innerWidth - 20 - ($('#bar').offsetWidth - small.width), width = Math.min(WIDTH, spare);
  if (width < 240) return false;
  const box = Object.assign(document.createElement('div'), { className: 'cz-alert', innerHTML: html });
  box.style.width = `${width}px`;
  own.append(box);
  grown = { own, box, small };
  Object.assign(own.style, { width: `${small.width}px`, height: `${small.height}px` });
  own.offsetWidth;
  own.classList.add('alert');
  Object.assign(own.style, { width: `${width}px`, height: `${box.offsetHeight}px` });
  return true;
}
function shrink() {
  const { own, box, small } = grown;
  own.classList.add('leaving');
  Object.assign(own.style, { width: `${small.width}px`, height: `${small.height}px` });
  closing = setTimeout(() => {
    box.remove();
    own.classList.remove('alert', 'leaving');
    own.style.width = own.style.height = '';
    grown = null;
    hooks.redraw();
    hooks.changed();
    next();
  }, 460);
}

function hide() {
  clearTimeout(hiding);
  if (grown) { if (!grown.own.classList.contains('leaving')) { shrink(); hooks.changed(); } return; }
  if (!pop.classList.contains('open')) return;
  pop.classList.remove('open');
  hooks.changed();
  closing = setTimeout(() => { pop.hidden = true; hooks.changed(); next(); }, 340);
}

function next() {
  clearTimeout(next.timer);
  if (!waiting.length || grown || pop.classList.contains('open')) return;
  // 다른 카드를 보고 있으면 닫을 때까지 기다린다.
  if ($('.card.open')) { next.timer = setTimeout(next, 1000); return; }
  const now = waiting.splice(0, 3), own = $('#w-chzzk');
  clearTimeout(closing);
  const html = now.map((l) => l.done ? `<p class="cz-done"><b>팔로우한 스트리머 <span class="num">${l.done}</span>명을 가져왔습니다</b><span class="sub">인터넷 창에 열린 치지직 화면은 닫아도 됩니다.</span></p>` : `<div class="cz-row live" role="button" data-href="https://chzzk.naver.com/live/${esc(l.id)}">${face(l)}<span class="cz-text"><span class="cz-say">${DOT}<b>${esc(l.name)}</b> 님이 방송을 켰습니다</span>
    <span class="cz-title">${esc(l.title)}</span><span class="cz-about">${tag(l)}${viewers(l)}</span></span></div>`).join('');
  over = false;
  if (!own?.offsetWidth || !grow(own, html)) {
    pop.innerHTML = html;
    pop.hidden = false;
    const from = (own?.offsetWidth ? own : $('#island')).getBoundingClientRect(), w = pop.offsetWidth, mid = from.x + from.width / 2;
    const left = Math.max(10, Math.min(innerWidth - w - 10, mid - w / 2));
    pop.style.left = `${left}px`;
    pop.style.setProperty('--from', `${mid - left}px`);
    pop.offsetWidth;
    pop.classList.add('open');
  }
  hooks.changed();
  // 연결을 마쳤다는 안내는 읽을 거리가 더 많다.
  later(now[0].done ? SHOW * 2 : SHOW);
}
// 커서를 올려 두면 읽는 동안 기다린다.
document.addEventListener('pointerover', (e) => {
  const inside = !!e.target.closest?.('#chzzk-live, #w-chzzk.alert');
  if (inside === over || !(grown || pop.classList.contains('open'))) return;
  over = inside;
  if (inside) clearTimeout(hiding); else later(1000);
});
document.documentElement.addEventListener('pointerleave', () => { if (over) { over = false; later(1000); } });
// 커져 있을 때 누르면 목록 카드 대신 그 방송을 연다.
document.addEventListener('click', (e) => {
  if (!grown || !e.target.closest('#w-chzzk')) return;
  e.stopImmediatePropagation();
  visit(e.target.closest('[data-href]'));
}, true);

/** 설정에서 모양을 미리 본다. 방송 중인 스트리머가 있으면 그 방송으로 보여 준다. */
export function preview() {
  waiting = [state.live[0] ?? { id: '', name: '스트리머', image: null, title: '방송 제목이 여기에 나옵니다', category: '저스트 채팅', since: Date.now(), viewers: 1234 }];
  next();
}

export function receive({ state: now, fresh }) {
  const linking = state.link;
  state = now ?? state;
  if (card.opened()) { if (state.step === 'off') card.close(); else draw(); }
  if (hooks.main() && linking && !state.link && state.all.length) { waiting.push({ done: state.all.length }); next(); }
  if (!hooks.main() || !hooks.option('chzzk_alert') || !fresh.length) return;
  waiting.push(...state.live.filter((l) => fresh.includes(l.id)));
  if (!card.opened()) next(); else waiting = [];
}

function visit(row) {
  if (!row) return;
  card.close();
  hide();
  if (!row.dataset.href.endsWith('/')) invoke('open_result', { kind: 'url', value: row.dataset.href });
}
for (const root of [card.root, pop]) root.addEventListener('click', (e) => visit(e.target.closest('[data-href]')));
