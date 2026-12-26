// 통화하는 동안 왼쪽 구석에 나오는 알약과, 누르면 뜨는 자세한 카드(채널, 참가자, 소리, 장치).
import { icons } from './icons.js';
import { morph, pop } from './motion.js';
import { popover } from './popover.js';

const { invoke } = window.__TAURI__.core;
const root = document.querySelector('#call');
const $ = (s) => root.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const BARS = 7, MIDDLE = 3;
let call = null, shown = false, dismissed = false, closing, wave = Array(MIDDLE + 1).fill(0), theirs = 0, mine = 0, details = null, asking = 0, setting = false, hooks;

/** changed: 알약 자리가 바뀜, on: 설정에서 켰는지, settings: 설정 열기, fail: 오류 알리기, top: 바가 위인지, before: 카드를 열기 전에 다른 화면 닫기. */
export const setup = (h) => { hooks = h; };
const act = (name) => invoke('act', { name }).catch((e) => hooks.fail(String(e)));

/** 1시간이 넘으면 시간까지 적는다. */
export function length(ms) {
  const s = Math.max(0, Math.floor(ms / 1000)), two = (v) => String(v).padStart(2, '0');
  return s < 3600 ? `${Math.floor(s / 60)}:${two(s % 60)}` : `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
}
const time = () => (call.since ? length(Date.now() - call.since) : '통화 중');

const button = (name, off, icon, title) => `<button class="call-button ${off ? 'off' : ''}" data-call="${name}" title="${title}"${name === 'leave' ? '' : ` aria-pressed="${off}"`}>${icon}</button>`;
/** 앱에서 찾은 단추만 보여 준다. */
const buttons = () => [
  call.muted != null && button('mic', call.muted, call.muted ? icons.micOff : icons.mic, call.muted ? '마이크 켜기' : '마이크 끄기'),
  call.deaf != null && button('deaf', call.deaf, call.deaf ? icons.outputOff : icons.output, call.deaf ? '헤드셋 켜기' : '헤드셋 끄기'),
  call.leave && button('leave', false, icons.hangup, '통화방 나가기'),
].filter(Boolean).join('');

/* ---------- 자세한 카드 ---------- */
const card = popover(document.querySelector('#call-card'), drawCard, '.c-top, .c-people, .c-voice, .c-rows, .c-keys', () => hooks);
const c$ = (s) => card.root.querySelector(s);
export const { close } = card;
const startedAt = () => new Intl.DateTimeFormat('ko-KR', { timeZone: 'Asia/Seoul', hour: 'numeric', minute: '2-digit' }).format(call.since);
const key = (name, off, icon, title) => `<button class="c-key ${name} ${off ? 'off' : ''}" data-call="${name}"${name === 'leave' ? '' : ` aria-pressed="${off}"`}><i>${icon}</i><span>${title}</span></button>`;

function people(list) {
  if (!list?.length) return details?.channel ? '<p class="sub c-people">Discord에서 이 통화방이 있는 서버를 열어 두면 참가자가 보입니다.</p>' : '';
  return `<div class="c-people"><h2>참가자 ${list.length}명</h2><div>${list.map((n) => `<span class="c-person" title="${esc(n)}"><i style="--hue:${[...n].reduce((h, c) => (h * 31 + c.codePointAt(0)) % 360, 7)}">${esc([...n][0])}</i>${esc(n)}</span>`).join('')}</div></div>`;
}
function drawCard() {
  if (!call) return;
  const d = details, row = (name, value) => (value ? `<div><span class="sub">${name}</span><span>${esc(value)}</span></div>` : '');
  const state = d?.channel && !d.connected ? '연결 중' : '통화 중';
  const keys = [
    call.muted != null && key('mic', call.muted, call.muted ? icons.micOff : icons.mic, call.muted ? '마이크 켜기' : '마이크 끄기'),
    call.deaf != null && key('deaf', call.deaf, call.deaf ? icons.outputOff : icons.output, call.deaf ? '헤드셋 켜기' : '헤드셋 끄기'),
    call.leave && key('leave', false, icons.hangup, '나가기'),
  ].filter(Boolean).join('');
  morph(card.root, `<div class="c-top"><i class="call-icon">${call.icon ? `<img src="${call.icon}" alt="">` : icons.phone}</i>
      <div class="c-room"><b>${esc(d?.channel || call.app)}</b><span class="sub">${esc(d?.channel ? [d.server, call.app].filter(Boolean).join(' · ') : state)}</span></div>
      <button class="c-open" data-call="open">${esc(call.app)} 열기</button></div>
    <div class="c-time"><b class="num call-time">${time()}</b><span class="sub">${[d?.channel && state, call.since && `${startedAt()} 시작`].filter(Boolean).join(' · ')}</span></div>
    ${people(d?.people)}
    <div class="c-voice"><div><span class="sub">내 목소리</span><span class="c-meter mine"><i></i></span></div><div><span class="sub">상대 소리</span><span class="c-meter"><i></i></span></div></div>
    <div class="c-rows">${row('마이크', d?.inputs?.join(', '))}${row('스피커', d?.outputs?.join(', '))}
      ${d?.volume != null ? `<label><span class="sub">${esc(call.app)} 음량</span><input type="range" min="0" max="100" aria-label="${esc(call.app)} 음량"><b class="num"></b></label>` : ''}</div>
    ${keys ? `<div class="c-keys">${keys}</div>` : ''}`);
  const bar = c$('input');
  if (bar) { if (!setting) bar.value = d.volume; showVolume(bar); }
  meters();
}
function showVolume(bar) { bar.style.setProperty('--at', `${bar.value}%`); bar.nextElementSibling.textContent = `${bar.value}%`; }
function meters() {
  const [a, b] = card.root.querySelectorAll('.c-meter i');
  if (a) { a.style.scale = `${call?.muted ? 0 : mine} 1`; b.style.scale = `${theirs} 1`; }
}
/** 카드가 열려 있는 동안에만 통화 앱의 창을 읽는다. */
async function look() {
  const turn = ++asking, next = await invoke('call_details').catch(() => null);
  if (turn !== asking || !card.opened()) return;
  if (!setting) { details = next; drawCard(); hooks.changed(); }
  setTimeout(() => { if (turn === asking && card.opened()) look(); }, 2500);
}
function toggle() {
  if (!card.opened()) hooks.before();
  card.toggle(root);
  if (card.opened()) look();
}
card.root.addEventListener('input', (e) => { setting = true; showVolume(e.target); });
// 끌다가 원래 자리에 놓으면 change가 오지 않는다.
for (const type of ['pointerup', 'pointercancel', 'focusout']) card.root.addEventListener(type, () => setTimeout(() => { setting = false; }));
card.root.addEventListener('change', (e) => {
  setting = false;
  if (!details) return;
  details.volume = Number(e.target.value);
  invoke('device_action', { name: 'level', id: `app:${details.voice}`, value: e.target.value }).catch((x) => hooks.fail(String(x)));
});

export function draw() {
  const show = !!call && !dismissed && hooks.on();
  if (show) {
    morph(root, `<button class="call-main" data-call="card" title="통화 정보 보기"><i class="call-icon">${call.icon ? `<img src="${call.icon}" alt="">` : icons.phone}</i><b>${esc(call.app)}</b><span class="num call-time">${time()}</span>
      <span class="wave" aria-hidden="true">${'<i></i>'.repeat(BARS)}</span></button><span class="call-buttons">${buttons()}</span>`);
    paint();
  }
  if (show === shown) { if (show) hooks.changed(); return; }
  shown = show;
  clearTimeout(closing);
  if (show) { root.hidden = false; root.offsetWidth; } else closing = setTimeout(() => { root.hidden = true; hooks.changed(); }, 300);
  root.classList.toggle('open', show);
  hooks.changed();
}

export function receive(next) {
  if (next?.app !== call?.app) details = null;
  if (!next) { dismissed = false; wave = wave.map(() => 0); theirs = 0; mine = 0; }
  const turned = shown && next && call ? [['mic', 'muted'], ['deaf', 'deaf']].filter(([, key]) => next[key] !== call[key]).map(([name]) => name) : [];
  call = next ?? null;
  draw();
  if (!shown) card.close(); else if (card.opened()) drawCard();
  for (const name of turned) { const e = $(`[data-call=${name}] svg`); if (e) pop(e); }
}

/** 가운데 막대가 지금 소리이고, 바깥 막대는 조금 전 소리라 말할 때마다 물결이 퍼져 나간다. */
function paint() {
  root.querySelectorAll('.wave i').forEach((e, i) => { const far = Math.abs(i - MIDDLE); e.style.scale = `1 ${(.16 + .84 * wave[far] * (1 - far * .14)).toFixed(2)}`; });
  $('.call-icon').style.setProperty('--voice', theirs.toFixed(2));
}
/** 1초에 서른 번쯤 온다. [상대 소리, 내 소리] 0~1 */
export function level([other, me]) {
  if (!shown) return;
  mine = me;
  wave = [me, ...wave.slice(0, -1)];
  theirs = other;
  paint();
  if (card.opened()) meters();
}

export const menu = () => [
  ['통화 정보 보기', toggle],
  [`${esc(call?.app)} 열기`, () => act('call-open')],
  ...(call?.muted != null ? [[call.muted ? '마이크 켜기' : '마이크 끄기', () => act('call-mic')]] : []),
  ...(call?.deaf != null ? [[call.deaf ? '헤드셋 켜기' : '헤드셋 끄기', () => act('call-deaf')]] : []),
  ...(call?.leave ? [['통화방 나가기', () => act('call-leave')]] : []),
  ['이번 통화 동안 숨기기', () => { dismissed = true; card.close(); draw(); }], ['통화 알약 설정', hooks.settings],
];

setInterval(() => {
  if (!shown) return;
  for (const e of [$('.call-time'), card.opened() && c$('.call-time')]) if (e && e.textContent !== time()) e.textContent = time();
}, 500);
for (const box of [root, card.root]) {
  box.addEventListener('click', (e) => {
    const name = e.target.closest('[data-call]')?.dataset.call;
    if (name === 'card') toggle();
    else if (name) { act(`call-${name}`); if (name === 'open') card.close(); }
  });
}
