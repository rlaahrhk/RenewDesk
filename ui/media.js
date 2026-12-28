// 재생 중인 음악·영상 알약과 누르면 뜨는 카드. 멈춰 있을 때는 물결도 멈춘다.
import { icons } from './icons.js';
import * as lyrics from './lyrics.js';
import { morph, play, still } from './motion.js';
import { popover } from './popover.js';

const { invoke } = window.__TAURI__.core;
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const BARS = 5;
let media = null, wave = Array(3).fill(0), dragging = false, hooks;
// key: 가사를 찾은 곡, state: wait·ok·none·fail, line: 지금 줄, seen: 카드가 따라간 줄, held: 직접 넘겨 본 때
let song = { key: '', state: 'none', line: -1 }, seen, held = 0;
// 다음에 나올 곡. list는 카드의 목록, ahead는 끝나기 전에 미리 알아 둔 바로 다음 곡
let queue = { key: '', state: 'none', list: [], at: 0 }, ahead = { key: '', title: '', shown: false };

/** changed: 카드 자리가 바뀜, top: 바가 위에 있는지, option(key): 설정 값, redraw: 알약을 다시 그림. */
export const setup = (h) => { hooks = h; };

export function clock(ms) {
  const s = Math.max(0, Math.floor(ms / 1000)), two = (v) => String(v).padStart(2, '0');
  return s < 3600 ? `${Math.floor(s / 60)}:${two(s % 60)}` : `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
}
/** 받은 위치에서 흐른 시간만큼 이어서 센다. */
export const place = (m, now = Date.now()) => Math.min(m.duration, Math.max(0, m.position + (m.playing ? (now - m.at) * (m.rate ?? 1) : 0)));

/**
 * 보일 그림. 브라우저는 영상이 바뀌어도 앞 영상의 그림을 넘겨줄 때가 있어, YouTube는 영상 번호로 받고
 * 번호를 모르면 앞 영상과 똑같은 그림은 보이지 않는다.
 * 영상의 그림은 가로로 길고(film), 위아래에 검은 띠를 붙인 4:3으로 오기도 한다(boxed).
 */
let shape = { key: '', src: null, name: '' }, stale = null;
// SoundCloud는 앨범의 곡들이 같은 그림을 쓰므로 그대로 믿는다.
const given = () => (media.art && (media.art !== stale || media.soundcloud) ? media.art : null);
const shapeKey = () => `${media.video ?? ''} ${given() ?? ''}`;
const load = (src) => new Promise((done) => { const img = new Image(); img.onload = () => done(img); img.onerror = () => done(null); img.src = src; });
async function measure() {
  const key = media && shapeKey();
  if (!media || shape.key === key) return;
  const mine = shape = { key, src: null, name: '' }, { video } = media, art = given();
  for (const src of [...(video ? ['hq720', 'mqdefault'].map((size) => `https://i.ytimg.com/vi/${video}/${size}.jpg`) : []), art].filter(Boolean)) {
    const img = await load(src);
    if (shape !== mine) return;
    // 없는 크기를 물으면 작은 회색 그림이 온다.
    if (!img || (src !== art && img.naturalWidth <= 120)) continue;
    const ratio = img.naturalWidth / img.naturalHeight;
    Object.assign(mine, { src, name: ratio < 1.25 ? '' : ratio < 1.45 ? 'film boxed' : 'film' });
    changed();
    return;
  }
}
const ready = () => shape.key === shapeKey() && !!shape.src;
const film = () => (ready() ? shape.name : media.video ? 'film' : '');
const picture = () => (ready() ? shape.src : media.video ? null : given());
const cover = (name) => (picture() ? `<img class="${name} ${film()}" src="${picture()}" alt="">` : `<span class="${name} ${film()} blank">${icons.music}</span>`);
const button = (act, icon, title, on = true) => `<button class="m-${act}" data-act="media-${act}" title="${title}" ${on ? '' : 'disabled'}>${icon}</button>`;
const toggle = () => button('toggle', media.playing ? icons.pause : icons.play, media.playing ? '일시정지' : '재생');

export function pill() {
  if (!media) return null;
  const lines = hooks.option('lyrics') === 'all' && timed(), missing = lacking();
  const words = ahead.shown ? `다음 트랙: ${ahead.title}` : lines ? media.playing && lines[song.line]?.text : missing && song.tell && missing;
  // 가사나 안내로 바뀔 때 알약 너비가 달라지면 옆 위젯이 흔들리므로, 가사를 찾는 곡은 처음부터 너비를 고정한다. 긴 제목은 안에서 오간다(sweep).
  return [`${cover('m-thumb')}<b class="m-title${hooks.option('lyrics') === 'all' && wanted() || ahead.shown ? ' fixed' : ''}${words ? ' sung' : ''}" data-line="${esc(words || media.title)}"></b><span class="wave" aria-hidden="true">${'<i></i>'.repeat(BARS)}</span>${toggle()}`, [media.title, media.artist].filter(Boolean).join(' - ')];
}

const card = popover(document.querySelector('#media'), draw, '.m-top, .m-seek, .m-keys, .m-queue, .m-side', () => hooks);
export const { close } = card;
export const open = (anchor) => { if (media) { card.toggle(anchor); held = 0; mark(true); upcoming(); } };

function draw() {
  if (!media) return;
  const bar = media.duration ? `<div class="m-seek"><input type="range" min="0" max="${media.duration}" step="500" aria-label="재생 위치" ${media.seek ? '' : 'disabled'}><div><span class="num"></span><span class="num">${clock(media.duration)}</span></div></div>` : '';
  const side = lyricsBox();
  card.root.classList.toggle('wide', !!side);
  morph(card.root, `<div class="m-main"><div class="m-top ${film()}">${cover('m-art')}<div class="m-text"><button class="m-app" data-act="media-open" title="${esc(media.app)} 열기">${media.icon ? `<img src="${media.icon}" alt="">` : ''}<span>${esc(media.app)}</span></button><b>${esc(media.title)}</b><p class="sub">${esc([media.artist, media.album].filter(Boolean).join(' · '))}</p></div></div>
    ${bar}<div class="m-keys">${button('prev', icons.prev, '이전', media.prev)}${toggle()}${button('next', icons.next, '다음', media.next)}</div>${nextBox()}</div>${side && `<div class="m-side">${side}</div>`}`);
  // 넓어진 카드가 화면 밖으로 나가지 않게 한다.
  if (card.opened()) card.root.style.left = `${Math.max(10, Math.min(innerWidth - card.root.offsetWidth - 10, card.root.offsetLeft))}px`;
  tick();
  mark();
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
card.root.addEventListener('change', (e) => { dragging = false; jumpTo(Number(e.target.value)); });
// 끌다가 원래 자리에 놓으면 change가 오지 않는다.
for (const type of ['pointerup', 'pointercancel', 'focusout']) card.root.addEventListener(type, () => setTimeout(() => { dragging = false; }));
async function jumpTo(to) {
  if (!media) return;
  Object.assign(media, { position: to, at: Date.now() });
  tick();
  await invoke('act', { name: `media-seek:${to}` }).catch(() => {});
}

/* ---------- 가사 ---------- */
const LEAD = 350; // 다음 줄이 올라오는 데 걸리는 시간만큼 미리 넘긴다(ms).
const NOTE = { wait: '가사를 찾는 중…', none: '가사를 찾을 수 없습니다.', fail: '가사 서버가 답하지 않아 잠시 뒤 다시 찾습니다.' };
const keyOf = (m) => [m.title, m.artist, m.album].join('\n');
/** 광고처럼 가수나 길이가 없으면 묻지 않는다. */
const spotify = () => !!media && /spotify/i.test(media.app) && !!media.artist && media.duration > 0;
const BROWSER = /edge|chrome|chromium|firefox|whale|brave|opera|vivaldi|arc|웨일|크롬/i;
/** 브라우저에서는 SoundCloud 곡과 노래로 보이는 영상만 찾는다. 다른 영상의 제목을 가사 서버에 보내지 않기 위해서다. 그림이 가로로 길면 SoundCloud 곡이 아니다. */
const video = (m) => m.duration >= (m.soundcloud ? 30000 : 60000) && m.duration <= 720000 && ((m.soundcloud && !film()) || / - topic$|vevo$/i.test(m.artist) || lyrics.isSong(m.title));
const songLike = () => spotify() || (hooks.option('lyrics_from') === 'all' && !!media?.artist && media.duration > 0 && (!BROWSER.test(media.app) || video(media)));
/** 켜 둔 가사 소스를 정한 차례로. */
const sources = () => lyrics.order(hooks.option('lyrics_order')).filter((id) => !(hooks.option('lyrics_off') ?? []).includes(id));
const wanted = () => songLike() && (hooks.option('lyrics') ?? 'off') !== 'off';
const timed = () => (wanted() && song.key === keyOf(media) && song.lines?.length ? song.lines : null);

/** 이용자가 맞춘 싱크. 이 PC에만 곡마다 적어 둔다. */
const SYNC = 'lyric-sync', syncs = () => { try { return JSON.parse(localStorage.getItem(SYNC)) ?? {}; } catch { return {}; } };
const syncKey = () => [song.key, song.data.from, song.data.lines[0]?.at].join('\n');
let picking = false;
function retime(change) {
  const all = syncs(), key = syncKey();
  if (change !== undefined) {
    delete all[key];
    if (change) all[key] = change;
    // 오래된 것부터 지워 삼백 곡까지만 남긴다.
    localStorage.setItem(SYNC, JSON.stringify(Object.fromEntries(Object.entries(all).slice(-300))));
  }
  song.sync = all[key];
  song.lines = lyrics.tune(song.data.lines, song.sync);
  song.line = -2;
}

/** 바에 가사를 보이는데 곡에 가사가 없으면 알릴 말. 움직임을 줄였거나 멈춰 있으면 알리지 않는다. */
function lacking() {
  if (hooks.option('lyrics') !== 'all' || still() || !wanted() || !media.playing || song.key !== keyOf(media)) return '';
  if (song.state === 'none') return '가사를 찾을 수 없습니다.';
  return song.data?.instrumental && !song.data.lines.length ? '가사가 없는 연주곡입니다.' : '';
}

function follow() {
  announce();
  sweep();
  if (!wanted()) {
    if (song.key) { song = { key: '', state: 'none', line: -1 }; changed(); }
    return;
  }
  const key = keyOf(media);
  if (song.key !== key || song.from !== sources().join() || (song.state === 'fail' && Date.now() - song.at > 60000)
    // 광고가 끝나는 등 길이가 뒤늦게 바로잡히면 다시 찾는다.
    || (song.state !== 'wait' && Math.abs(song.long - media.duration) > 2000)) look(key);
  // 곡 이름을 3초 보인 뒤 한 번만 알린다.
  if (lacking()) song.lack ??= Date.now();
  const passed = Date.now() - song.lack, tell = !!lacking() && passed >= 3000 && passed < 5500;
  if (tell !== !!song.tell) { song.tell = tell; hooks.redraw(); }
  const lines = timed(), line = lines ? lyrics.indexAt(lines, place(media) + LEAD) : -1;
  if (line === song.line) return;
  song.line = line;
  if (!ahead.shown) { hooks.redraw(); slideLine(); }
  mark();
}
setInterval(follow, 90);

/** 끝나기 10초 전부터 바에 다음 곡을 알린다. 읽는 데 시간이 걸려 25초 전에 미리 알아 둔다. */
function announce() {
  const left = media ? media.duration - place(media) : 0, key = media && keyOf(media);
  const soon = spotify() && hooks.option('next_track') && media.playing && !media.looping && media.duration > 30000 && left <= 25000;
  if (soon && ahead.key !== key) {
    const mine = ahead = { key, title: '', shown: false };
    invoke('track_queue', { one: true }).then(([t]) => { mine.title = t?.title ?? ''; }).catch(() => {}).finally(() => { if (!mine.title && queue.key === key) mine.title = queue.list[0]?.title ?? ''; });
  }
  const shown = !!soon && left <= 10000 && ahead.key === key && !!ahead.title;
  if (shown === ahead.shown) return;
  ahead.shown = shown;
  hooks.redraw();
  slideLine();
}

/** 카드를 열거나, 열어 둔 채 곡이 바뀌면 다음 곡들을 읽는다. */
async function upcoming() {
  if (!card.opened() || !spotify()) return;
  const key = keyOf(media);
  if (queue.key === key && (queue.state === 'wait' || Date.now() - queue.at < 15000)) return;
  // 목록의 첫 곡으로 넘어갔으면 한 칸 당겨 쓴다. Spotify 화면을 그때마다 여닫지 않는다.
  if (queue.key !== key && queue.list.length > 5 && queue.list[0].title === media.title) {
    queue = { ...queue, key, list: queue.list.slice(1) };
    draw();
    hooks.changed();
    return;
  }
  const mine = queue = { key, state: 'wait', list: queue.list, at: 0 };
  // Spotify 화면이 새 곡으로 바뀔 틈을 준다.
  await new Promise((done) => setTimeout(done, 700));
  try { Object.assign(mine, { list: await invoke('track_queue', { one: false }), state: 'ok' }); } catch { Object.assign(mine, { list: [], state: 'fail' }); }
  mine.at = Date.now();
  if (queue !== mine || !card.opened()) return;
  draw();
  hooks.changed();
}
function nextBox() {
  if (!spotify()) return '';
  const rows = queue.list.map((t, i) => `<li data-id="${esc(t.title)}"><span class="num">${i + 1}</span><div><b>${esc(t.title)}</b><span class="sub">${esc(t.artist)}</span></div></li>`).join('');
  const note = { wait: '다음 트랙을 읽는 중…', fail: 'Spotify에서 다음 트랙을 읽지 못했습니다.' }[queue.state] ?? '다음 트랙이 없습니다.';
  return `<div class="m-queue"><h3>다음 트랙</h3>${rows ? `<ol>${rows}</ol>` : `<p class="sub">${note}</p>`}</div>`;
}

/** 곡이 바뀐 직후에는 길이가 앞 곡의 것일 수 있어 잠깐 기다렸다 찾는다. 빨리 넘긴 곡은 묻지 않는다. */
async function look(key) {
  const mine = song = { key, state: 'wait', line: -1, from: sources().join() };
  changed();
  await new Promise((done) => setTimeout(done, 1500));
  if (song !== mine || !media) return;
  mine.long = media.duration;
  try {
    mine.data = await lyrics.find(media, sources());
    mine.state = mine.data ? 'ok' : 'none';
    if (song === mine && mine.data) { picking = false; retime(); }
  } catch { mine.state = 'fail'; }
  mine.at = Date.now();
  if (song === mine) changed();
}
function changed() {
  hooks.redraw();
  if (card.opened() && media) { draw(); mark(true); hooks.changed(); }
}

function lyricsBox() {
  if (!wanted() || song.key !== keyOf(media)) return '';
  const { data, state } = song, note = data?.instrumental && !data.lines.length ? '가사가 없는 연주곡입니다.' : NOTE[state];
  if (note) return `<p class="m-note sub">${note}</p>`;
  const body = data.lines.length
    ? data.lines.map((l, i) => `<button class="m-line" data-at="${i}" ${media.seek || picking ? '' : 'disabled'}>${esc(l.text) || '♪'}</button>`).join('')
    : `<p class="m-plain">${esc(data.plain)}</p>`;
  const sync = data.lines.length ? `<div class="m-sync"><button data-sync="-500" title="가사가 늦을 때: 0.5초 당기기">빨리</button><button data-sync="pick" aria-pressed="${picking}" title="누른 뒤 지금 부르는 줄을 고르면 그 줄에 맞춥니다. 두 군데서 맞추면 사이도 맞춰집니다.">${picking ? '지금 부르는 줄을 고르세요' : '지금 줄에 맞추기'}</button><button data-sync="500" title="가사가 이를 때: 0.5초 미루기">늦게</button>${song.sync ? '<button data-sync="reset" title="맞춘 것 지우기">처음대로</button>' : ''}</div>` : '';
  return `<div class="m-lyrics ${picking ? 'picking' : ''}" data-id="${esc(song.key)}"><div>${body}</div></div><div class="m-from sub">${sync}${lyrics.credit(data.from)}${data.guess ? ' · 시각은 어림한 값' : ''}</div>`;
}
/** 지금 줄을 밝히고 가운데로 데려온다. 직접 넘겨 보는 동안에는 따라가지 않는다. */
function mark(jump = false) {
  const box = card.root.querySelector('.m-lyrics');
  if (!card.opened() || !box || !timed()) return;
  const now = box.querySelector(`[data-at="${song.line}"]`);
  if (!now?.classList.contains('now')) { box.querySelector('.now')?.classList.remove('now'); now?.classList.add('now'); }
  if (!jump && (seen === song.line || Date.now() - held < 4000)) return;
  seen = song.line;
  box.scrollTo({ top: now ? now.offsetTop - (box.clientHeight - now.offsetHeight) / 2 : 0, behavior: jump || still() ? 'auto' : 'smooth' });
}
const lineOf = (box) => box?.querySelector('.roll-line:not(.gone) > span');
/** 알약보다 긴 줄은 다음 줄이 나오기 전까지 옆으로 흘려 끝까지 보여 준다. */
function slideLine() {
  const box = document.querySelector('#w-media .m-title.sung'), e = lineOf(box), lines = timed();
  if (!e || !(lines || ahead.shown)) return;
  e.getAnimations().filter((a) => a.id === 'slide').forEach((a) => a.cancel());
  const over = e.offsetWidth - box.clientWidth, left = (ahead.shown ? media.duration : lines[song.line + 1]?.at ?? media.duration) - place(media);
  if (over > 12 && left > 1200) play(e, [{ translate: '0px' }, { translate: `${-over}px` }], Math.min(left - 900, over * 40), 'linear', { delay: 500, fill: 'both', id: 'slide' });
}
/** 알약보다 긴 제목은 너비를 늘리지 않고, 양 끝에서 잠깐씩 쉬며 안에서 오가게 한다. */
let swept = { text: '', by: 0 };
function sweep() {
  const box = document.querySelector('#w-media .m-title'), e = lineOf(box);
  if (!e) return;
  const old = e.getAnimations().find((a) => a.id === 'sweep'), rest = box.classList.contains('sung') || still();
  const text = rest ? '' : e.textContent, over = rest ? 0 : e.offsetWidth - (box.classList.contains('long') ? 6 : 0) - box.clientWidth, by = over > 1 ? over + 14 : 0;
  box.classList.toggle('long', by > 0);
  if (swept.e === e && swept.text === text && swept.by === by && !!old === by > 0) return;
  swept = { e, text, by };
  old?.cancel();
  if (!by) return;
  const run = by * 32, wait = 1600, all = run + wait * 2;
  play(e, [{ translate: '0px' }, { translate: '0px', offset: wait / all, easing: 'ease-in-out' }, { translate: `${-by}px`, offset: 1 - wait / all }, { translate: `${-by}px` }], all, 'linear', { iterations: Infinity, direction: 'alternate', id: 'sweep' });
}
card.root.addEventListener('wheel', (e) => { if (e.target.closest('.m-lyrics')) held = Date.now(); }, { passive: true });
card.root.addEventListener('click', (e) => {
  const sync = e.target.closest('[data-sync]')?.dataset.sync;
  if (sync && song.data?.lines.length) {
    if (sync === 'pick') picking = !picking;
    else { picking = false; retime(sync === 'reset' ? null : lyrics.nudge(song.sync, Number(sync))); }
    held = 0;
    // 누른 단추가 바로 없어지면 카드 밖을 누른 것으로 보여 카드가 닫힌다.
    setTimeout(draw);
    return;
  }
  const line = e.target.closest('.m-line');
  if (!line || !timed()) return;
  held = 0;
  if (picking) {
    picking = false;
    retime(lyrics.pin(song.sync, song.data.lines[line.dataset.at].at, Math.round(place(media))));
    draw();
    return;
  }
  jumpTo(timed()[line.dataset.at].at);
});

export function receive(next) {
  if (next && media && keyOf(next) !== keyOf(media)) stale = BROWSER.test(next.app) && next.app === media.app ? media.art : null;
  media = next ?? null;
  measure();
  if (!media) { dragging = false; card.close(); } else if (card.opened()) { draw(); upcoming(); }
}

/** 1초에 스무 번쯤 온다. 가운데 막대가 지금 소리이고 바깥은 조금 전 소리다. */
export function level(v) {
  wave = [v, ...wave.slice(0, -1)];
  document.querySelectorAll('#w-media .wave i').forEach((e, i) => { const far = Math.abs(i - 2); e.style.scale = `1 ${(.16 + .84 * wave[far] * (1 - far * .15)).toFixed(2)}`; });
}
