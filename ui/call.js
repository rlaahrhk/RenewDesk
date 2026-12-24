// 통화하는 동안 왼쪽 구석에 나오는 알약: 앱, 통화 시간, 상대 소리 물결, 마이크 단추.
import { icons } from './icons.js';
import { morph, pop } from './motion.js';

const { invoke } = window.__TAURI__.core;
const root = document.querySelector('#call');
const $ = (s) => root.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const BARS = 5;
let call = null, shown = false, dismissed = false, closing, wave = Array(BARS).fill(0), voice = 0, hooks;

/** changed: 알약 자리가 바뀜, on: 설정에서 켰는지, settings: 설정 열기, fail: 오류 알리기. */
export const setup = (h) => { hooks = h; };
const act = (name) => invoke('act', { name }).catch((e) => hooks.fail(String(e)));

/** 1시간이 넘으면 시간까지 적는다. */
export function length(ms) {
  const s = Math.max(0, Math.floor(ms / 1000)), two = (v) => String(v).padStart(2, '0');
  return s < 3600 ? `${Math.floor(s / 60)}:${two(s % 60)}` : `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
}
const time = () => (call.since ? length(Date.now() - call.since) : '통화 중');

export function draw() {
  const show = !!call && !dismissed && hooks.on();
  if (show) {
    morph(root, `<button class="call-main" data-call="open" title="${esc(call.app)} 열기">${call.icon ? `<img src="${call.icon}" alt="">` : icons.phone}<b>${esc(call.app)}</b><span class="num call-time">${time()}</span>
      <span class="wave" aria-hidden="true">${'<i></i>'.repeat(BARS)}</span></button><button class="call-mic ${call.muted ? 'off' : ''}" data-call="mic" title="${call.muted ? '마이크 켜기' : '마이크 끄기'}" aria-pressed="${call.muted}">${call.muted ? icons.micOff : icons.mic}</button>`);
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
  if (!next) { dismissed = false; wave = wave.map(() => 0); voice = 0; }
  const turned = shown && next && call && next.muted !== call.muted;
  call = next ?? null;
  draw();
  if (turned) pop($('.call-mic svg'));
}

function paint() {
  root.querySelectorAll('.wave i').forEach((e, i) => { e.style.scale = `1 ${(.18 + .82 * wave[i]).toFixed(2)}`; });
  $('.call-mic').style.setProperty('--voice', voice.toFixed(2));
}
/** 소리는 작을 때의 차이가 잘 보이도록 제곱근으로 키운다. */
export function level([theirs, mine]) {
  if (!shown) return;
  wave = [...wave.slice(1), Math.sqrt(theirs)];
  voice = Math.sqrt(mine);
  paint();
}

export const menu = () => [[`${esc(call?.app)} 열기`, () => act('call-open')], [call?.muted ? '마이크 켜기' : '마이크 끄기', () => act('call-mic')], ['이번 통화 동안 숨기기', () => { dismissed = true; draw(); }], ['통화 알약 설정', hooks.settings]];

setInterval(() => { const e = shown && $('.call-time'); if (e && e.textContent !== time()) e.textContent = time(); }, 500);
root.addEventListener('click', (e) => {
  const name = e.target.closest('[data-call]')?.dataset.call;
  if (name) act(`call-${name}`);
});
