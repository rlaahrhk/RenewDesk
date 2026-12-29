// 홈페이지 첫 화면의 데모. 앱의 실제 화면 코드(app.js)에 Windows 대신 예시 값을 돌려주고, 커서를 움직여 써 보인다.
const on = {}, emit = (name, payload) => on[name]?.forEach((f) => f({ payload }));
const $ = (s) => document.querySelector(s);
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;

const media = { app: 'Spotify', icon: I('spotify'), ...songs[0], playing: true, position: 42000, at: now, prev: true, next: true, seek: true };
const status = { battery: { percent: 82, charging: false, minutes: 312 }, network: '우리집 Wi-Fi', wifi: true, volume: 46, muted: false, mic_muted: false };
const panel = { user: '치코', avatar: null, avatar_custom: false, dark: true, night: false, brightness: 72, wifi_on: true, bluetooth_on: true, bluetooth_device: null };
const defaults = { replace_taskbar: true, replace_alt_tab: true, alt_space: true, own_start: true, win_key: true, own_toast: true, position: 'bottom', slider_color: 'white', world_zone: 'Asia/Seoul', city: '서울', latitude: 37.5665, longitude: 126.978, search_engine: 'google', hide_on_fullscreen: true, timer_sound: 'Alarm01', timer_ring_seconds: 60, auto_update: true };
const settings = { ...defaults, glass: 56, clock_hint: false, media_added: true, toast_ms: 4200, buds_ms: 2200, switch_cols: 4, widget_layout: { left: ['system', 'ai'], right: ['media', 'github', 'chzzk'] }, start_pins: ['edge', 'explorer', 'discord', 'spotify', 'terminal', 'notepad', 'photos', 'outlook', 'calc', 'store', 'paint', 'settings'] };
let call = null, timer = null, menu = jumps();

const setMedia = (next) => { Object.assign(media, next, { at: Date.now() }); emit('media', { ...media }); };
const setCall = (next) => emit('call', call = next && { ...next });
const spot = () => Math.min(media.duration, media.position + (media.playing ? Date.now() - media.at : 0));
function act({ name }) {
  if (name === 'media-toggle') setMedia({ position: spot(), playing: !media.playing });
  else if (name === 'media-next' || name === 'media-prev') setMedia({ ...songs[media.title === songs[0].title ? 1 : 0], position: 0, playing: true });
  else if (name.startsWith('media-seek:')) setMedia({ position: +name.slice(11) });
  else if (name === 'call-mic') setCall({ ...call, muted: !call.muted });
  else if (name === 'call-leave') setCall(null);
  else if (name === 'night') panel.night = !panel.night;
  else if (name === 'mic') status.mic_muted = !status.mic_muted;
}
/* 음악 창의 제목과 그림은 지금 재생 중인 곡을 따른다. */
const win = (i) => { const [id, title] = wins[i]; return { hwnd: i + 1, title: id === 'spotify' ? `${media.title} - ${media.artist}` : title, app: NAMES[id], icon: I(id), minimized: false }; };
const shot = (i) => wins[i][2].replace(encodeURIComponent(songs[0].art), encodeURIComponent(media.art));
const activate = (hwnd) => { for (const a of apps) a.active = a.windows.includes(hwnd); emit('apps', structuredClone(apps)); };
const answers = {
  act,
  ready: () => ({ settings, defaults, version: '', autostart: true, apps, accent: { color: [0, 120, 212], light: [96, 205, 255] }, glass: true, tray, timer, buds: null, widgets, notices: [], chzzk: chzzk(1), call, media: { ...media }, claudeLinked: true, update: { step: 'off' } }),
  status: () => structuredClone(status), panel: () => ({ ...panel }),
  set_brightness: ({ percent }) => { panel.brightness = percent; }, set_volume: ({ percent }) => { status.volume = percent; },
  installed_apps: () => Object.entries(NAMES).map(([id, name]) => ({ id, name })), app_icon: ({ id }) => I(id),
  recent_files: () => [rec('여행 계획.xlsx', 'notepad', 12), rec('발표 자료.pdf', 'edge', 48), rec('회의 메모.txt', 'notepad', 95)],
  app_windows: ({ id }) => wins.flatMap((w, i) => (w[0] === id ? [win(i)] : [])), window_shot: ({ hwnd }) => shot(hwnd - 1),
  window_action: ({ hwnd, action }) => { if (action !== 'close') activate(hwnd); },
  programs,
  open_windows: () => [], find_files: () => [], start_pins: () => settings.start_pins,
  timer_action: ({ action, ms }) => {
    const mine = timer = action === 'start' ? { end: Date.now() + ms, total: ms, paused: null, ringing: false } : null;
    emit('timer', timer);
    if (mine) setTimeout(() => { if (timer === mine) { mine.ringing = true; emit('timer', { ...mine }); } }, ms);
  },
  track_queue: () => songs.filter((s) => s.title !== media.title).map(({ title, artist }) => ({ title, artist })),
  app_menu: () => structuredClone(menu),
  app_menu_act: ({ action, key }) => {
    const [pinned, recent] = menu.groups, i = recent.items.findIndex((it) => it.key === key);
    if (action === 'pin' && i >= 0) pinned.items.push(...recent.items.splice(i, 1));
  },
  call_details: () => ({ channel: '작업실', server: '치코 스튜디오', connected: true, people: ['치코', '뿡댕이', '피엔나', '아르냥'], inputs: ['헤드셋 마이크'], outputs: ['헤드셋'], volume: 80, voice: 'd' }),
};
window.__TAURI__ = { core: { invoke: async (name, args) => answers[name]?.(args) ?? null }, event: { listen: async (name, f) => { (on[name] ??= []).push(f); return () => {}; } } };
// 날씨, 환율, 가사도 예시 값으로 답해 바깥에 접속하지 않는다.
// 가사는 지금 재생 중인 곡의 것으로 답해 언제나 맞는 가사가 나온다.
// 브라우저 확장 프로그램이 window.fetch를 바꿔도 영향이 없게, build.ps1이 앱의 fetch를 이 함수로 바꿔 묶는다.
window.demoFetch = async (url) => ({ ok: true, status: 200, headers: new Headers({ 'content-type': 'application/json' }), json: async () => (String(url).includes('lrclib') ? lyric(media.title, media.artist, media.duration / 1000) : String(url).includes('er-api') ? { result: 'success', rates: { USD: 1, KRW: 1400, EUR: .9, JPY: 150 }, time_last_update_unix: sec } : forecast) });
// 보고 있던 페이지의 초점과 스크롤을 빼앗지 않는다. 가짜 커서에는 실제 포인터가 없다.
// 앱이 곡이 바뀐 뒤 가사(1.5초)와 다음 트랙(0.7초)을 찾기 전에 기다리는 시간과, 방송 알림이 커져 있는 시간(3초)을 줄인다.
const later = window.setTimeout;
window.setTimeout = (f, ms, ...a) => later(f, ms === 1500 || ms === 700 ? 60 : ms === 3000 ? 1900 : ms, ...a);
HTMLElement.prototype.focus = () => {};
Element.prototype.setPointerCapture = () => {};

/* ---------- 멈추기 ---------- 바깥 페이지가 화면 밖이거나 멈춤 단추를 누르면 알려 준다. */
/** 데모 빠르기. 키우면 기다리는 시간과 커서 이동이 함께 짧아진다. */
const SPEED = 2.6;
let running = true;
const far = $('.caps').style;
addEventListener('message', ({ source, data }) => {
  if (source !== parent) return;
  // 바탕의 알약은 멀리 있는 것처럼 카메라가 다가가도 커지지 않는다.
  if (data.zoom) { far.transformOrigin = `${data.x}px 100%`; far.scale = 1 / Math.max(1, data.zoom); }
  else running = data !== 'pause';
});
const frame = () => new Promise(requestAnimationFrame);
async function wait(ms) {
  ms /= SPEED;
  for (let last = performance.now(); ms > 0 || !running;) {
    await frame();
    const t = performance.now();
    if (running) ms -= Math.min(100, t - last);
    last = t;
  }
}

/* ---------- 가짜 커서 ---------- */
const cursor = $('#cursor');
let x = innerWidth * .62, y = innerHeight * .72;
const put = () => { cursor.style.translate = `${x}px ${y}px`; };
const ease = (t) => (t < .5 ? 4 * t ** 3 : 1 - (2 - 2 * t) ** 3 / 2);
const at = (e, px = .5, py = .5) => { const r = e.getBoundingClientRect(); return [r.x + r.width * px, r.y + r.height * py]; };
const fire = (e, Type, name) => e.dispatchEvent(new Type(name, { bubbles: true, cancelable: true, composed: true, detail: 1, pointerId: 1, clientX: x, clientY: y }));
async function glide([tx, ty], each) {
  const [fx, fy] = [x, y], ms = Math.min(900, 320 + Math.hypot(tx - fx, ty - fy) * .7) / SPEED;
  for (let t = 0; t < ms;) {
    const before = performance.now();
    await wait(1);
    t += Math.min(50, performance.now() - before);
    const k = ease(Math.min(1, t / ms));
    x = fx + (tx - fx) * k; y = fy + (ty - fy) * k;
    put(); each?.();
  }
}
let hovered;
function hover(e) {
  const pill = e?.closest('.pill:not([data-view=search])') ?? null;
  if (pill === hovered) return;
  hovered?.classList.remove('try'); pill?.classList.add('try'); hovered = pill;
}
const seen = (e) => !!e && e.getClientRects().length > 0;
async function go(e, ...p) { await glide(at(e, ...p)); hover(e); await wait(140); }
async function press(name, target, ...p) {
  const e = typeof target === 'string' ? $(target) : target;
  if (!seen(e)) return false;
  await go(e, ...p);
  await wait(110);
  if (e.isConnected) fire(e, MouseEvent, name);
  return true;
}
const click = (...a) => press('click', ...a), rightClick = (...a) => press('contextmenu', ...a);
async function type(input, text) {
  for (const c of text) { input.value += c; input.dispatchEvent(new Event('input', { bubbles: true })); await wait(110); }
}

/* ---------- 카메라가 볼 자리 ---------- 열린 카드가 있으면 그 카드에서 쓰는 자리를, 없으면 커서 둘레를 본다. 움직임은 바깥의 site.js가 맡는다. */
const look = { key: '', x: 0, y: 0, moved: true };
function watch() {
  const cards = [...document.querySelectorAll('.card, .toast, #island:is([data-view=search], [data-view=buds], .ringing), #w-chzzk.alert')].filter((e) => e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && (e.id !== 'panel' || e.classList.contains('open')));
  const boxes = cards.map((e) => e.getBoundingClientRect()).filter((r) => r.width > 40 && r.height > 20);
  const key = cards.map((e) => e.id || 'toast').join();
  // 막 열린 카드는 위쪽부터 보여 주고, 커서가 움직이면 커서를 따라간다.
  if (key !== look.key) Object.assign(look, { key, x, y, moved: false });
  if (Math.hypot(x - look.x, y - look.y) > 40) look.moved = true;
  const box = boxes.length ? [Math.min(...boxes.map((r) => r.left)), innerHeight - Math.min(...boxes.map((r) => r.top)), Math.max(...boxes.map((r) => r.right))] : [x - 330, 200, x + 330];
  parent.postMessage({ box, focus: look.moved || !boxes.length ? innerHeight - y : box[1] }, '*');
}

/* ---------- 써 보이기 ---------- */

const scenes = {
  async call() {
    if (innerWidth < 1851) return;
    setCall({ app: 'Discord', icon: I('discord'), since: Date.now() - 754000, muted: false, deaf: false, leave: true }); await wait(800);
    await click('#call .call-main', .3); await wait(2000);
    await click('#call-card [data-call=mic]'); await wait(1000);
    await click('#call-card [data-call=mic]'); await wait(800);
    await click('#call-card [data-call=leave]'); await wait(500);
  },
  async search() {
    await click('#clock');
    await wait(600);
    await type($('#query'), '100달러'); await wait(4200);
    $('#query').value = '';
    await type($('#query'), '타이머 5초'); await wait(500);
    await click('#results [data-result]', .3); await wait(1000);
  },
  async preview() {
    const icons = $('#apps'), icon = (id) => $(`#apps [data-app=${id}]`), over = async (id, ms) => { if (!seen(icon(id))) return; await go(icon(id)); fire(icon(id), PointerEvent, 'pointerover'); await wait(ms); };
    await over('edge', 2900);
    await over('terminal', 1500);
    await over('discord', 1500);
    await over('edge', 1100);
    const card = [...document.querySelectorAll('#preview .shot')].at(-1);
    fire(icons, PointerEvent, 'pointerleave');
    if (!card) return;
    fire($('#preview'), PointerEvent, 'pointerenter');
    await click(card); await wait(500);
  },
  /* 창 미리보기를 보는 사이 5초가 지나 타이머가 울리면 눌러서 끈다. */
  async timer() {
    while (timer && !timer.ringing) await wait(50);
    if (!timer) return;
    await wait(2600);
    await click('#timer'); await wait(700);
  },
  async media() {
    if (!await click('#w-media .m-title')) return;
    await wait(3600);
    // 두 줄 앞의 가사를 눌러 그 부분으로 옮긴다.
    const line = $('#media .m-line.now');
    await click(line?.previousElementSibling?.previousElementSibling, .3); await wait(3000);
    await click('#media .m-next'); await wait(5000);
    await click('#w-media .m-title');
  },
  async weather() {
    if (!await click('#weather')) return;
    await wait(1700);
    const card = $('#sky'), end = card.scrollHeight - card.clientHeight;
    if (end > 0) {
      await glide(at(card, .6, .6));
      for (let i = 1; i <= 30; i++) { card.scrollTop = end * ease(i / 30); await wait(28); }
      await wait(1400);
    }
    await click('#weather');
  },
  async panel() {
    await click('#status'); await wait(1100);
    for (const [id, to] of [['brightness', .92], ['volume', .68]]) {
      const track = $(`[data-slider=${id}]`), fill = track.firstElementChild;
      await go(track, .5, 1 - parseFloat(fill.style.height) / 100);
      fire(track, PointerEvent, 'pointerdown');
      await glide(at(track, .5, 1 - to), () => fire(track, PointerEvent, 'pointermove'));
      fire(track, PointerEvent, 'pointerup');
      await wait(450);
    }
    await click('#panel [data-act=night]'); await wait(1000);
    await click('#panel [data-act=night]'); await wait(300);
    await click('#status');
    panel.brightness = 72; status.volume = 46;
  },
  async toasts() {
    const list = [N(1, 'outlook', '주간 회의 일정', '오후 2시로 옮겼습니다. 회의실은 그대로예요.', 0, ['일정 보기', '답장']), N(2, 'discord', '뿡댕이', '디자인 시안 올렸어요. 시간 될 때 봐 주세요!', 0, [], face)];
    emit('notices', { list: [list[1]], fresh: [2] }); await wait(900);
    emit('notices', { list, fresh: [1] }); await wait(1500);
    await click('.toast[data-notice="1"] [data-do=press]'); await wait(700);
    emit('notices', { list: [], fresh: [] });
  },
  async menu() {
    if (!await rightClick('[data-app=edge]')) return;
    await wait(1700);
    await rightClick('#menu [data-at="1.1"] > button', .3); await wait(900);
    await click('#menu [data-do^=pin]', .3); await wait(1300);
    await click('#menu [data-do=more]', .3); await wait(2000);
    await click('#menu [data-do=back]', .3); await wait(500);
  },
  async system() { if (await click('#w-system')) { await wait(4600); await click('#w-system'); } },
  /* 방송을 켜면 알리고, 알림이 사라진 뒤 로고를 누르면 목록이 뜬다. 바에 자리가 없어 알약이 커지는 대신 카드가 나온다. */
  async chzzk() {
    if (!seen($('#w-chzzk'))) return;
    await go($('#w-github'));
    emit('chzzk', { state: chzzk(2), fresh: ['c1'] }); await wait(7000);
    await click('#w-chzzk'); await wait(3000);
    await click('#w-chzzk');
  },
  async github() { if (await click('#w-github')) { await wait(2200); await click('#w-github'); } },
  async ai() { if (await click('#w-ai')) { await wait(2200); await click('#w-ai'); } },
  async buds() { emit('buds', { device: buds, fresh: true }); await wait(4300); emit('buds', { device: null }); },
  async start() {
    await click('[data-act=start]'); await wait(1600);
    await type($('#start input'), '사진'); await wait(1300);
    await click('[data-act=start]');
  },
  async switcher() {
    emit('switcher', { type: 'open', reverse: false, windows: wins.slice(0, 6).map((_, i) => win(i)) });
    wins.slice(0, 6).forEach((_, i) => emit('switcher', { type: 'thumb', hwnd: i + 1, image: shot(i) }));
    await wait(1100);
    for (let i = 0; i < 4; i++) { emit('switcher', { type: 'key', key: 'Tab' }); await wait(480); }
    await wait(400); emit('switcher', { type: 'release' });
  },
};

setInterval(() => {
  if (!running || still) return;
  const t = performance.now() / 1000, beat = Math.abs(Math.sin(t * 6.8)) * .6 + Math.random() * .4;
  emit('media-level', media.playing ? beat : 0);
  if (call) emit('call-level', [Math.max(0, Math.sin(t * 1.3)) * Math.random(), call.muted ? 0 : Math.max(0, -Math.sin(t * 1.3)) * Math.random()]);
}, 60);
const usage = (t) => emit('usage', { memory: 47 + Math.round(Math.sin(t / 9) * 2), gb: 15.1, cpu: Math.round(18 + 9 * Math.sin(t / 2.1) + 6 * Math.sin(t * 1.7)), gpu: Math.round(14 + 8 * Math.sin(t / 3.3) + 4 * Math.sin(t * 1.3)), disk: Math.max(1, Math.round(5 + 9 * Math.sin(t / 1.6) * Math.sin(t * .7))), ssd: true });

(async () => {
  while (!document.body.classList.contains('ready')) await frame();
  for (let t = 0; t < 24; t++) usage(t);
  put();
  if (still) { cursor.hidden = true; emit('start'); return; }
  let t = 24;
  setInterval(() => { if (running) usage(t++); }, 1200);
  document.body.classList.add('fly');
  parent.postMessage('demo-ready', '*');
  setInterval(() => { if (running) watch(); }, 60);
  await wait(900);
  for (;;) {
    for (const [name, scene] of Object.entries(scenes)) {
      try { await scene(); } catch (e) { console.error(name, e); }
      hover(null);
      await wait(450);
      emit('dismiss', false);
    }
    // 다시 돌기 전에 처음 상태로 돌려놓는다.
    timer = null; emit('timer', null);
    menu = jumps();
    activate(1);
    setMedia({ ...songs[0], position: 42000, playing: true });
    emit('chzzk', { state: chzzk(1), fresh: [] });
  }
})();
