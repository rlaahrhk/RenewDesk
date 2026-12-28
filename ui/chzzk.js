// 치지직 위젯: 바에는 로고만 두고, 팔로우한 스트리머가 방송을 켜면 카드가 튀어나왔다 숨는다. 로고를 누르면 방송 중과 오프라인 목록이 뜬다.
import { icons } from './icons.js';
import { morph } from './motion.js';
import { popover } from './popover.js';

const { invoke } = window.__TAURI__.core;
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const SHOW = 10000;
let state = { step: 'off', live: [], all: [] }, hooks, waiting = [];

/** changed: 카드 자리가 바뀜, top: 바가 위에 있는지, option: 설정 값, main: 주 모니터의 바인지. */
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
const about = (l) => `<span class="cz-about"><span class="cz-tag">${esc(l.category || '주제 없음')}</span>${l.viewers ? `<span class="cz-viewers" title="시청자 수">${icons.viewer}<b class="num">${l.viewers.toLocaleString('ko-KR')}</b>명</span>` : ''}</span>`;

/* ---------- 목록 카드 ---------- */
const liveRow = (l) => `<button class="cz-row live" data-id="${esc(l.id)}" data-href="https://chzzk.naver.com/live/${esc(l.id)}">${face(l)}<span class="cz-text"><span class="cz-top"><b>${esc(l.name)}</b><span class="sub num">${DOT}${lasted(l.since)}</span></span>
  <span class="cz-title">${esc(l.title || '제목 없음')}</span>${about(l)}</span></button>`;
const offRow = (c) => `<button class="cz-row off" data-id="${esc(c.id)}" data-href="https://chzzk.naver.com/${esc(c.id)}">${face(c)}<b>${esc(c.name)}</b></button>`;

function body() {
  if (state.step === 'off') return '<p class="sub">네이버에 로그인하면 팔로우한 스트리머의 방송을 보여 드립니다. 로그인할 때 ‘로그인 상태 유지’를 켜 주세요.</p><button class="gh-open" data-act="chzzk-connect">치지직 연결</button>';
  if (state.step === 'expired') return '<p class="sub">로그인이 풀렸습니다. 다시 로그인하면 이어서 보여 드립니다.</p><button class="gh-open" data-act="chzzk-connect">다시 로그인</button>';
  if (state.step === 'failed') return '<p class="sub">치지직에서 답을 받지 못했습니다. 잠시 뒤 다시 확인합니다.</p>';
  if (state.step === 'login') return '<p class="sub">로그인 창에서 로그인해 주세요.</p><button class="gh-open" data-act="chzzk-connect">로그인 창 앞으로 가져오기</button>';
  if (state.step !== 'ok') return '<p class="sub">팔로우한 스트리머를 불러오는 중…</p>';
  const on = new Set(state.live.map((l) => l.id)), live = [...state.live].sort((a, b) => b.since - a.since), off = state.all.filter((c) => !on.has(c.id)).sort((a, b) => byName(a.name, b.name));
  return `<section><h2>방송 중 <b class="num">${live.length}</b></h2>${live.map(liveRow).join('') || '<p class="sub">지금 방송 중인 스트리머가 없습니다.</p>'}</section>
    ${off.length ? `<section><h2>오프라인 <b class="num">${off.length}</b></h2>${off.map(offRow).join('')}</section>` : ''}`;
}
const draw = () => morph(card.root, `<header>치지직</header>${body()}`);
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
  const n = state.live.length;
  return [`<span class="cz-logo${n ? ' on' : ''}">${icons.chzzk}${n ? DOT : ''}</span>`, state.step === 'off' ? '눌러서 치지직 연결' : state.step === 'login' ? '치지직 로그인 창에서 로그인해 주세요' : state.step === 'expired' ? '치지직에 다시 로그인해 주세요' : n ? `치지직 · ${n}명 방송 중` : state.step === 'ok' ? '치지직 · 방송 중인 스트리머 없음' : '치지직'];
}

/* ---------- 방송을 켰을 때 튀어나오는 카드 ---------- */
const pop = $('#chzzk-live');
let hiding, closing;
function hide() {
  clearTimeout(hiding);
  if (!pop.classList.contains('open')) return;
  pop.classList.remove('open');
  hooks.changed();
  closing = setTimeout(() => { pop.hidden = true; hooks.changed(); next(); }, 340);
}
const later = () => { clearTimeout(hiding); hiding = setTimeout(hide, SHOW); };

function next() {
  clearTimeout(next.timer);
  if (!waiting.length || pop.classList.contains('open')) return;
  // 다른 카드를 보고 있으면 닫을 때까지 기다린다.
  if ($('.card.open')) { next.timer = setTimeout(next, 1000); return; }
  const now = waiting.splice(0, 3);
  clearTimeout(closing);
  pop.innerHTML = now.map((l) => `<button class="cz-row live" data-href="https://chzzk.naver.com/live/${esc(l.id)}">${face(l)}<span class="cz-text"><span class="cz-say">${DOT}<b>${esc(l.name)}</b> 님이 방송을 켰습니다</span>
    <span class="cz-title">${esc(l.title)}</span>${about(l)}</span></button>`).join('');
  pop.hidden = false;
  const own = $('#w-chzzk'), from = (own?.offsetWidth ? own : $('#island')).getBoundingClientRect(), w = pop.offsetWidth, mid = from.x + from.width / 2;
  const left = Math.max(10, Math.min(innerWidth - w - 10, mid - w / 2));
  pop.style.left = `${left}px`;
  // 로고 자리에서 커져 나온다.
  pop.style.setProperty('--from', `${mid - left}px`);
  pop.offsetWidth;
  pop.classList.add('open');
  hooks.changed();
  later();
}
pop.addEventListener('pointerenter', () => clearTimeout(hiding));
pop.addEventListener('pointerleave', () => { if (pop.classList.contains('open')) later(); });

/** 설정에서 모양을 미리 본다. 방송 중인 스트리머가 있으면 그 방송으로 보여 준다. */
export function preview() {
  waiting = [state.live[0] ?? { id: '', name: '스트리머', image: null, title: '방송 제목이 여기에 나옵니다', category: '저스트 채팅', since: Date.now(), viewers: 1234 }];
  next();
}

export function receive({ state: now, fresh }) {
  state = now ?? state;
  if (card.opened()) { if (state.step === 'off') card.close(); else draw(); }
  if (!hooks.main() || !hooks.option('chzzk_alert') || !fresh.length) return;
  waiting.push(...state.live.filter((l) => fresh.includes(l.id)));
  if (!card.opened()) next(); else waiting = [];
}

for (const root of [card.root, pop]) root.addEventListener('click', (e) => {
  const row = e.target.closest('[data-href]');
  if (!row) return;
  card.close();
  hide();
  if (!row.dataset.href.endsWith('/')) invoke('open_result', { kind: 'url', value: row.dataset.href });
});
