// CPU·GPU·메모리·디스크 사용률. 알약과, 누르면 뜨는 카드(네 가지의 그래프와 많이 쓰는 프로그램)를 그린다.
import { icons } from './icons.js';
import { glide, morph } from './motion.js';
import { popover } from './popover.js';

const { invoke } = window.__TAURI__.core;
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
// 그래프는 2초마다 온 값 60개, 최근 2분이다.
const EVERY = 2000, HISTORY = 60, GB = 1 << 30, MB = 1 << 20;
const past = { cpu: [], gpu: [], memory: [], disk: [] };
let now = null, top = null, reads = 0, hooks, timer;

/** changed: 카드 자리가 바뀜, top: 바가 위에 있는지. */
export const setup = (h) => { hooks = h; };

const names = () => ({ cpu: 'CPU', gpu: 'GPU', memory: 'RAM', disk: now?.ssd === false ? '디스크' : 'SSD' });
const percent = (v) => (v == null ? '–' : `${v}%`);

/* ---------- 알약 ---------- */
export function pill() {
  if (!now) return null;
  return [Object.entries(names()).map(([id, name]) => `<span class="u-item"><span class="dim">${name}</span><b class="num">${percent(now[id])}</b></span>`).join(''), '눌러서 그래프와 많이 쓰는 프로그램 보기'];
}

/* ---------- 카드 ---------- */
const gb = (v) => `${(v / GB).toFixed(v < 100 * GB ? 1 : 0)} GB`;
const size = (v) => (v >= GB ? gb(v) : v >= MB ? `${(v / MB).toFixed(v < 10 * MB ? 1 : 0)} MB` : `${Math.round(v / 1024)} KB`);
const share = (v) => `${v < 10 ? v.toFixed(1) : Math.round(v)}%`;
const WORTH = { cpu: share, gpu: share, memory: size, disk: (v) => `${size(v)}/s` };
const NOTE = {
  cpu: (t) => `스레드 ${t.cores}개`,
  gpu: () => '',
  memory: (t) => `${gb(t.memory_used)} / ${gb(t.memory_total)}`,
  disk: (t) => `${t.drive} ${gb(t.disk_free)} 남음`,
};

const root = $('#usage'), box = $('#usage > .card-body'), parts = {};
box.innerHTML = Object.keys(past).map((id) => `<section data-usage="${id}"><div class="u-top"></div><div class="u-list"></div></section>`).join('');
for (const e of box.children) parts[e.dataset.usage] = { head: e.children[0], list: e.children[1], rows: new Map() };

/** 0~100%를 그대로 높이로 쓴다. 값이 비는 동안에는 선을 긋지 않는다. */
function graph(values) {
  const w = 100, h = 40, from = HISTORY - values.length, points = values.flatMap((v, i) => (v == null ? [] : [[(from + i) * w / (HISTORY - 1), h - 1 - v / 100 * (h - 2)]]));
  const line = points.map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`).join(' ');
  return `<svg class="spark u-graph" viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" aria-hidden="true"><path d="M0 ${h / 2}H${w}"/><polygon points="${points.length ? `${points[0][0].toFixed(1)},${h} ${line} ${w},${h}` : ''}"/><polyline points="${line}"/></svg>`;
}

function row(id, p, most, key) {
  const { rows } = parts[id];
  let e = rows.get(key);
  if (!e) {
    e = Object.assign(document.createElement('div'), { className: 'u-row' });
    e.innerHTML = `${p.icon ? `<img src="${p.icon}" alt="" draggable="false">` : `<i>${icons.cpu}</i>`}<span class="u-name"></span><b class="num"></b>`;
    e.children[1].textContent = p.name;
    rows.set(key, e);
  }
  e.title = p.count > 1 ? `${p.name} · 프로세스 ${p.count}개` : p.name;
  e.children[2].textContent = WORTH[id](p.value);
  e.style.setProperty('--w', `${(100 * p.value / most).toFixed(1)}%`);
  return e;
}

/** 순위가 바뀌면 줄이 제자리로 미끄러진다. */
function drawList(id) {
  const { list, rows } = parts[id], found = top?.[id];
  if (!found?.length) {
    rows.clear();
    const why = !top || (id === 'gpu' && !found && reads < 4) ? '살펴보는 중…' : found ? '지금 쓰는 프로그램이 없습니다.' : 'GPU 사용률을 읽지 못했습니다.';
    if (list.textContent !== why) list.innerHTML = `<p class="sub">${why}</p>`;
    return;
  }
  glide(() => list.children, () => {
    // 이름이 같은 다른 프로그램도 있으므로 몇 번째인지로 나눈다.
    const times = {}, next = found.map((p) => row(id, p, found[0].value, `${p.name}|${times[p.name] = (times[p.name] ?? 0) + 1}`));
    for (const [key, e] of rows) if (!next.includes(e)) rows.delete(key);
    list.replaceChildren(...next);
  }, list);
}

function drawTop() {
  for (const [id, name] of Object.entries(names())) morph(parts[id].head, `<div class="u-title"><b>${name}</b><span class="sub num">${top ? esc(NOTE[id](top)) : ''}</span><b class="num u-now">${percent(now?.[id])}</b></div>${graph(past[id])}`);
}
const drawLists = () => { for (const id in parts) drawList(id); };
const card = popover(root, () => { drawTop(); drawLists(); }, 'section', () => hooks);

/** 카드를 보는 동안에만 프로그램별 값을 읽는다. */
async function read() {
  clearTimeout(timer);
  if (!card.opened()) return;
  try {
    const next = await invoke('programs');
    if (!card.opened()) return;
    top = next;
    reads++;
    drawTop();
    drawLists();
  } catch (e) { console.error(e); }
  clearTimeout(timer);
  timer = setTimeout(read, EVERY);
}

export function toggle(anchor) {
  if (!card.opened()) { top = null; reads = 0; }
  card.toggle(anchor);
  read();
}
export function close() { card.close(); }

export function receive(u) {
  now = u;
  for (const id in past) past[id] = [...past[id], u[id] ?? null].slice(-HISTORY);
  if (card.opened()) drawTop();
}
