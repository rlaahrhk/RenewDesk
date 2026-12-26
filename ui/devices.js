// 퀵패널 안쪽의 장치 화면: 네트워크, 블루투스, 소리, 전원. 보고 있는 동안에만 목록을 새로 읽는다.
import { icons } from './icons.js';
import { head, group, label, toggleRow } from './settings.js';

const { invoke } = window.__TAURI__.core;
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const TITLES = { net: '네트워크', bt: '블루투스', sound: '소리', power: '전원' };
const EVERY = { net: 6000, bt: 3000, sound: 2000, power: 5000 };

let hooks, now = null, timer, data = {}, busy = new Set(), found = null, pin = null, removing = null, asking = null, wifiError = '';

/** draw(): 다시 그리기, fail(글): 알림 띄우기, dragging(): 막대를 끄는 중인지 */
export const setup = (h) => { hooks = h; };
export const has = (view) => view in TITLES;

const action = (name, id = '', value = '') => invoke('device_action', { name, id, value: String(value) });
const read = (kind, scan = false) => invoke('devices', { kind, scan });

/* ---------- 읽기 ---------- */
async function load(scan = false) {
  clearTimeout(timer);
  const view = now;
  if (!view) return;
  try {
    const next = await read(view);
    if (view !== now) return;
    // 막대를 끄는 동안에는 옛 값이 손을 되돌리지 않게 둔다.
    if (!hooks.dragging()) data[view] = next;
    if (view === 'net' && hooks.info().wifi_on) {
      try {
        const list = await read('wifi', scan), typed = asking && data.wifi?.find((n) => n.ssid === asking);
        // 잠깐 안 잡힌 것뿐이어도 치고 있던 비밀번호 칸이 사라지지 않게 남겨 둔다.
        data.wifi = typed && !list.some((n) => n.ssid === asking) ? [...list, typed] : list;
        wifiError = '';
      } catch (e) { data.wifi = []; wifiError = String(e); }
    }
  } catch (e) { hooks.fail(String(e)); }
  if (view !== now) return;
  hooks.draw();
  clearTimeout(timer);
  timer = setTimeout(load, EVERY[view]);
}

/** 화면이 바뀔 때 부른다. 장치 화면이 아니면 읽기와 찾기를 멈춘다. */
export function enter(view) {
  const next = has(view) ? view : null;
  if (next === now) return;
  if (now === 'bt') { action('bt-stop'); if (pin?.confirm) action('bt-answer', '', 'no'); }
  now = next; removing = found = pin = null;
  stopAsking(false);
  load(true);
}
export const refresh = () => load();

export function onFound(e) { if (now === 'bt') { found = e; hooks.draw(); } }
export function onPin(e) { pin = now === 'bt' ? e : null; hooks.draw(); }

/** 막대로 바꾼 값을 화면 자료에도 적어 둔다. */
export function setLevel(kind, v) {
  if (kind === 'mic') Object.assign(data.sound, { mic: v, mic_muted: v === 0 });
  else { const app = data.sound?.apps.find((a) => `app:${a.id}` === kind); if (app) Object.assign(app, { volume: v, muted: v === 0 }); }
}

/* ---------- 누르기 ---------- */
async function run(id, job) {
  if (busy.has(id)) return;
  busy.add(id);
  hooks.fail('');
  hooks.draw();
  try { await job(); } catch (e) { hooks.fail(String(e)); }
  busy.delete(id);
  await load();
}

function stopAsking(restore) {
  if (!asking) return;
  asking = null;
  invoke('typing', { on: false, restore });
}

async function join(ssid, password = '') {
  await run(ssid, async () => { await action('wifi-connect', ssid, password); });
}

export async function click(t) {
  const { dev, id } = t.dataset;
  if (dev !== 'remove') removing = null;
  if (dev === 'connect' || dev === 'disconnect') await run(id, () => action(`bt-${dev}`, id));
  else if (dev === 'scan') { found = { devices: [], done: false }; hooks.draw(); action('bt-scan').catch((e) => hooks.fail(String(e))); }
  else if (dev === 'pair') await run(id, async () => { await action('bt-pair', id); found = null; });
  else if (dev === 'pin') { pin = null; action('bt-answer', '', id); hooks.draw(); }
  else if (dev === 'remove') {
    if (removing !== id) { removing = id; hooks.draw(); return; }
    removing = null;
    await run(id, () => action('bt-remove', id));
  } else if (dev === 'default') await run(id, () => action('sound-default', id));
  else if (dev === 'app-mute') await run(id, () => action('app-mute', id));
  else if (dev === 'power') await run(id, () => action('power', id));
  else if (dev === 'wifi-scan') load(true);
  else if (dev === 'leave') await run(id, () => action('wifi-disconnect'));
  else if (dev === 'join') {
    const w = data.wifi.find((n) => n.ssid === id);
    if (!w) return;
    if (w.known || !w.secured) { stopAsking(true); await join(id); return; }
    asking = id;
    hooks.draw();
    await invoke('typing', { on: true, restore: false });
    document.querySelector('#wifi-password')?.focus();
  } else if (dev === 'send') await send();
  else if (dev === 'cancel') { stopAsking(true); hooks.draw(); }
}

async function send() {
  const ssid = asking, password = document.querySelector('#wifi-password').value;
  if (!password) return;
  stopAsking(true);
  await join(ssid, password);
}
document.addEventListener('keydown', (e) => { if (e.target.id === 'wifi-password' && e.key === 'Enter') send(); });

/* ---------- 그리기 ---------- */
const spin = '<span class="spin" role="status" aria-label="처리 중"></span>';
const button = (dev, id, text, main) => `<button data-dev="${dev}" data-id="${esc(id)}" class="${main ? 'primary' : ''}">${text}</button>`;
const text = (title, sub) => `<span class="grow">${label(esc(title), esc(sub))}</span>`;
const outside = (act, title) => group('', [`<button class="row" data-act="${act}">${label(title)}<span class="value">${icons.chevron}</span></button>`]);
const wait = `<div class="row">${label('불러오는 중')}${spin}</div>`;
/** "스피커(Realtek)"를 이름과 장치로 나눈다. */
const split = (name) => { const m = name.match(/^(.+?)\s*\((.+)\)\s*$/); return m ? [m[1], m[2].replace(/^\d+-\s*/, '').trim()] : [name, '']; };

function bluetooth(c) {
  const on = c.info.bluetooth_on, list = data.bt;
  const parts = [group('', [toggleRow('data-act="bluetooth"', '블루투스', on == null ? '이 PC에서 사용할 수 없습니다.' : '', on)])];
  if (!on) return parts;
  if (pin) parts.push(`<div class="group pin"><span class="sub">${pin.confirm ? '기기에 같은 번호가 보이나요?' : '기기에 이 번호를 입력하세요.'}</span><b class="num">${esc(pin.pin)}</b>${pin.confirm ? `<span class="buttons">${button('pin', 'no', '아니요')}${button('pin', 'yes', '맞습니다', true)}</span>` : ''}</div>`);
  const row = (d) => {
    const mine = c.buds && c.buds.name === d.name && c.levels;
    const sub = removing === d.id ? '한 번 더 누르면 이 PC에서 제거합니다.' : busy.has(d.id) ? '잠시만 기다려 주세요.' : d.connected ? mine || '연결됨' : d.kind === 'audio' ? '연결 안 됨' : '기기를 켜면 연결됩니다.';
    const act = busy.has(d.id) ? spin : d.connected ? button('disconnect', d.id, '연결 해제') : d.kind === 'audio' ? button('connect', d.id, '연결', true) : '';
    // 아이콘도 단추라, 파랗게 켜진 것을 누르면 연결이 끊긴다.
    const next = d.connected ? 'disconnect' : 'connect', can = !busy.has(d.id) && (d.connected || d.kind === 'audio');
    return `<div class="row device ${d.connected ? 'live' : ''}"><button class="link" data-id="${esc(d.id)}" ${can ? `data-dev="${next}" title="${d.connected ? '눌러서 연결 끊기' : '눌러서 연결'}"` : 'disabled'}>${d.kind === 'audio' ? icons.output : icons.bluetooth}</button>${text(d.name, sub)}<span class="buttons">${act}<button class="mini" data-dev="remove" data-id="${esc(d.id)}" title="기기 제거">${icons.close}</button></span></div>`;
  };
  parts.push(group('내 기기', !list ? [wait] : list.length ? list.map(row) : [`<div class="row">${label('페어링한 기기가 없습니다.')}</div>`]));
  const looking = found && !found.done;
  parts.push(group('새 기기', [
    `<button class="row" data-dev="scan" ${looking ? 'disabled' : ''}>${label(looking ? '주변 기기를 찾는 중' : '새 기기 찾기', '기기를 페어링 모드로 두세요.')}${looking ? spin : `<span class="value">${icons.search}</span>`}</button>`,
    ...(found?.devices ?? []).map((d) => `<div class="row device"><i>${icons.bluetooth}</i>${text(d.name, busy.has(d.id) ? '페어링하는 중' : '')}<span class="buttons">${busy.has(d.id) ? spin : button('pair', d.id, '페어링', true)}</span></div>`),
    ...(found?.done && !found.devices.length ? [`<div class="row">${label('찾은 기기가 없습니다.')}</div>`] : []),
  ]));
  parts.push(outside('open-bluetooth', 'Windows 블루투스 설정'));
  return parts;
}

function sound(c) {
  const s = data.sound, { status, slider } = c;
  if (!s) return [group('', [wait])];
  const pickers = (list, none) => (list.length ? list.map((d) => {
    const [name, device] = split(d.name);
    return `<button class="row" role="radio" aria-checked="${d.current}" data-dev="default" data-id="${esc(d.id)}">${text(name, device)}${busy.has(d.id) ? spin : d.current ? icons.check : ''}</button>`;
  }) : [`<div class="row">${label(none)}</div>`]);
  const parts = [];
  parts.push(`<h2>출력</h2>${status.volume == null ? '' : slider('volume', status.muted || !status.volume ? icons.muted : icons.volume, status.muted ? 0 : status.volume, '소리')}`, group('', pickers(s.outputs, '출력 장치가 없습니다.')));
  parts.push(`<h2>입력</h2>${s.mic == null ? '' : slider('mic', s.mic_muted ? icons.micOff : icons.mic, s.mic_muted ? 0 : s.mic, '마이크', 'data-act="mic" title="마이크 음소거"')}`, group('', pickers(s.inputs, '마이크가 없습니다.')));
  if (s.apps.length) parts.push(`<h2>앱별 소리</h2>${s.apps.map((a) => `<div class="mix"><span class="mix-name">${esc(a.name)}</span>${slider(`app:${esc(a.id)}`, a.icon ? `<img src="${a.icon}" alt="" draggable="false">` : icons.volume, a.muted ? 0 : a.volume, a.name, `data-dev="app-mute" data-id="${esc(a.id)}" title="${esc(a.name)} 음소거"`)}</div>`).join('')}`);
  parts.push(outside('open-sound', 'Windows 소리 설정'));
  return parts;
}

const bars = (n) => `<span class="bars" aria-label="신호 ${n}칸">${[1, 2, 3, 4].map((i) => `<i class="${i <= n ? 'on' : ''}"></i>`).join('')}</span>`;

function network(c) {
  const n = data.net, wifi = c.info.wifi_on;
  const parts = [];
  if (!n) parts.push(group('', [wait]));
  else if (n.name) {
    const speed = n.mbps ? (n.mbps >= 1000 ? `${n.mbps / 1000} Gbps` : `${n.mbps} Mbps`) : '';
    parts.push(group('지금 연결', [
      `<div class="row device live"><i>${n.wifi ? icons.wifi : icons.ethernet}</i>${text(n.name, n.internet ? '인터넷에 연결됨' : '인터넷에 연결되지 않음')}</div>`,
      ...(n.address ? [`<div class="row">${label('IP 주소')}<span class="value num">${esc(n.address)}</span></div>`] : []),
      ...(speed ? [`<div class="row">${label('연결 속도')}<span class="value num">${speed}</span></div>`] : []),
    ]));
  } else parts.push(group('지금 연결', [`<div class="row">${label('연결된 네트워크가 없습니다.')}</div>`]));
  if (wifi == null) parts.push(group('Wi-Fi', [`<div class="row">${label('Wi-Fi 장치가 없습니다.', '무선 랜 어댑터를 꽂으면 목록이 나옵니다.')}</div>`]));
  else {
    const rows = [toggleRow('data-act="wifi"', 'Wi-Fi', '', wifi)];
    if (wifi && wifiError) rows.push(`<div class="row">${label(esc(wifiError))}</div>`);
    else if (wifi && !data.wifi) rows.push(wait);
    else if (wifi) for (const w of data.wifi) {
      const sub = busy.has(w.ssid) ? '연결하는 중' : w.connected ? '연결됨' : w.known ? '저장됨' : w.secured ? '비밀번호 필요' : '보안 없음';
      const end = busy.has(w.ssid) ? spin : w.connected ? `<span class="buttons">${button('leave', w.ssid, '연결 끊기')}</span>` : bars(w.bars);
      rows.push(w.connected ? `<div class="row device live">${text(w.ssid, sub)}${end}</div>` : `<button class="row" data-dev="join" data-id="${esc(w.ssid)}">${text(w.ssid, sub)}${end}</button>`);
      if (asking === w.ssid) rows.push(`<div class="row password"><input id="wifi-password" type="password" placeholder="비밀번호" aria-label="${esc(w.ssid)} 비밀번호" autocomplete="off"><span class="buttons">${button('cancel', '', '취소')}${button('send', '', '연결', true)}</span></div>`);
    }
    parts.push(group('Wi-Fi', rows));
  }
  parts.push(outside('open-network', 'Windows 네트워크 설정'));
  return parts;
}

const MODES = [['saver', '절전', '전기를 덜 쓰고 조용합니다.'], ['balanced', '균형', '필요할 때만 성능을 높입니다.'], ['best', '최고 성능', '전기를 더 쓰고 가장 빠릅니다.']];
function power(c) {
  const parts = [], b = c.status.battery;
  if (b) parts.push(group('배터리', [`<div class="row">${label(`${b.percent}%`, b.charging ? '충전 중' : '배터리 사용 중')}</div>`]));
  parts.push(group('전원 모드', MODES.map(([id, name, sub]) => `<button class="row" role="radio" aria-checked="${data.power === id}" data-dev="power" data-id="${id}">${text(name, sub)}${busy.has(id) ? spin : data.power === id ? icons.check : ''}</button>`)));
  parts.push(outside('open-power', 'Windows 전원 설정'));
  return parts;
}

const VIEWS = { net: network, bt: bluetooth, sound, power };
export function render(view, c) {
  const note = c.notice ? `<div class="notice" role="alert">${esc(c.notice)}</div>` : '';
  return `${head('main', TITLES[view])}${note}<div class="scroll">${VIEWS[view](c).join('')}</div>`;
}
