// 재생 중인 음악·영상 알약과 누르면 뜨는 카드. 멈춰 있을 때는 물결도 멈춘다.
import { icons } from './icons.js';
import { morph } from './motion.js';
import { popover } from './popover.js';

const { invoke } = window.__TAURI__.core;
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const BARS = 5;
let media = null, wave = Array(3).fill(0), dragging = false, hooks;

/** changed: 카드 자리가 바뀜, top: 바가 위에 있는지. */
export const setup = (h) => { hooks = h; };

export function clock(ms) {
  const s = Math.max(0, Math.floor(ms / 1000)), two = (v) => String(v).padStart(2, '0');
  return s < 3600 ? `${Math.floor(s / 60)}:${two(s % 60)}` : `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
}
/** 받은 위치에서 흐른 시간만큼 이어서 센다. */
export const place = (m, now = Date.now()) => Math.min(m.duration, Math.max(0, m.position + (m.playing ? now - m.at : 0)));

const cover = (name) => (media.art ? `<img class="${name}" src="${media.art}" alt="">` : `<span class="${name} blank">${icons.music}</span>`);
const button = (act, icon, title, on = true) => `<button class="m-${act}" data-act="media-${act}" title="${title}" ${on ? '' : 'disabled'}>${icon}</button>`;
const toggle = () => button('toggle', media.playing ? icons.pause : icons.play, media.playing ? '일시정지' : '재생');

export function pill() {
  if (!media) return null;
  return [`${cover('m-thumb')}<b class="m-title">${esc(media.title)}</b><span class="wave" aria-hidden="true">${'<i></i>'.repeat(BARS)}</span>${toggle()}`, [media.title, media.artist].filter(Boolean).join(' - ')];
}

const card = popover(document.querySelector('#media'), draw, '.m-top, .m-seek, .m-keys', () => hooks);
export const { close } = card;
export const open = (anchor) => { if (media) card.toggle(anchor); };

function draw() {
  if (!media) return;
  const seek = media.duration ? `<div class="m-seek"><input type="range" min="0" max="${media.duration}" step="500" aria-label="재생 위치" ${media.seek ? '' : 'disabled'}><div><span class="num"></span><span class="num">${clock(media.duration)}</span></div></div>` : '';
  morph(card.root, `<div class="m-top">${cover('m-art')}<div class="m-text"><button class="m-app" data-act="media-open" title="${esc(media.app)} 열기">${media.icon ? `<img src="${media.icon}" alt="">` : ''}<span>${esc(media.app)}</span></button><b>${esc(media.title)}</b><p class="sub">${esc([media.artist, media.album].filter(Boolean).join(' · '))}</p></div></div>
    ${seek}<div class="m-keys">${button('prev', icons.prev, '이전', media.prev)}${toggle()}${button('next', icons.next, '다음', media.next)}</div>`);
  tick();
}

/** 끄는 동안에는 손을 따르고, 놓으면 그 자리로 옮긴다. */
function tick() {
  const bar = card.root.querySelector('.m-seek input');
  if (!bar || !media) return;
  if (!dragging) bar.value = place(media);
  bar.style.setProperty('--at', `${100 * bar.value / (media.duration || 1)}%`);
  card.root.querySelector('.m-seek .num').textContent = clock(bar.value);
}
setInterval(() => { if (card.opened() && media?.playing) tick(); }, 500);
card.root.addEventListener('input', () => { dragging = true; tick(); });
card.root.addEventListener('change', async (e) => {
  const to = Number(e.target.value);
  Object.assign(media, { position: to, at: Date.now() });
  dragging = false;
  tick();
  await invoke('act', { name: `media-seek:${to}` }).catch(() => {});
});

export function receive(next) {
  media = next ?? null;
  if (!media) { dragging = false; card.close(); } else if (card.opened()) draw();
}

/** 1초에 스무 번쯤 온다. 가운데 막대가 지금 소리이고 바깥은 조금 전 소리다. */
export function level(v) {
  wave = [v, ...wave.slice(0, -1)];
  document.querySelectorAll('#w-media .wave i').forEach((e, i) => { const far = Math.abs(i - 2); e.style.scale = `1 ${(.16 + .84 * wave[far] * (1 - far * .15)).toFixed(2)}`; });
}
