// 통화하는 동안 왼쪽 구석에 나오는 알약: 앱, 통화 시간, 내 목소리 물결, 통화 앱의 단추.
import { icons } from './icons.js';
import { morph, pop } from './motion.js';

const { invoke } = window.__TAURI__.core;
const root = document.querySelector('#call');
const $ = (s) => root.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const BARS = 7, MIDDLE = 3;
let call = null, shown = false, dismissed = false, closing, wave = Array(MIDDLE + 1).fill(0), theirs = 0, hooks;

/** changed: 알약 자리가 바뀜, on: 설정에서 켰는지, settings: 설정 열기, fail: 오류 알리기. */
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

export function draw() {
  const show = !!call && !dismissed && hooks.on();
  if (show) {
    morph(root, `<button class="call-main" data-call="open" title="${esc(call.app)} 열기"><i class="call-icon">${call.icon ? `<img src="${call.icon}" alt="">` : icons.phone}</i><b>${esc(call.app)}</b><span class="num call-time">${time()}</span>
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
  if (!next) { dismissed = false; wave = wave.map(() => 0); theirs = 0; }
  const turned = shown && next && call ? [['mic', 'muted'], ['deaf', 'deaf']].filter(([, key]) => next[key] !== call[key]).map(([name]) => name) : [];
  call = next ?? null;
  draw();
  for (const name of turned) { const e = $(`[data-call=${name}] svg`); if (e) pop(e); }
}

/** 가운데 막대가 지금 소리이고, 바깥 막대는 조금 전 소리라 말할 때마다 물결이 퍼져 나간다. */
function paint() {
  root.querySelectorAll('.wave i').forEach((e, i) => { const far = Math.abs(i - MIDDLE); e.style.scale = `1 ${(.16 + .84 * wave[far] * (1 - far * .14)).toFixed(2)}`; });
  $('.call-icon').style.setProperty('--voice', theirs.toFixed(2));
}
/** 1초에 서른 번쯤 온다. [상대 소리, 내 소리] 0~1 */
export function level([other, mine]) {
  if (!shown) return;
  wave = [mine, ...wave.slice(0, -1)];
  theirs = other;
  paint();
}

export const menu = () => [
  [`${esc(call?.app)} 열기`, () => act('call-open')],
  ...(call?.muted != null ? [[call.muted ? '마이크 켜기' : '마이크 끄기', () => act('call-mic')]] : []),
  ...(call?.deaf != null ? [[call.deaf ? '헤드셋 켜기' : '헤드셋 끄기', () => act('call-deaf')]] : []),
  ...(call?.leave ? [['통화방 나가기', () => act('call-leave')]] : []),
  ['이번 통화 동안 숨기기', () => { dismissed = true; draw(); }], ['통화 알약 설정', hooks.settings],
];

setInterval(() => { const e = shown && $('.call-time'); if (e && e.textContent !== time()) e.textContent = time(); }, 500);
root.addEventListener('click', (e) => {
  const name = e.target.closest('[data-call]')?.dataset.call;
  if (name) act(`call-${name}`);
});
