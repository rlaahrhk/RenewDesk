// CPU·GPU·메모리·디스크 사용률. 알약과, 누르면 뜨는 카드(많이 쓰는 프로그램 순위)를 그린다.
import { icons } from './icons.js';
import { glide, morph } from './motion.js';
import { popover } from './popover.js';

const { invoke } = window.__TAURI__.core;
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const EVERY = 2000, GB = 1 << 30, MB = 1 << 20;
let now = null, top = null, kind = 'cpu', hooks, timer;

/** changed: 카드 자리가 바뀜, top: 바가 위에 있는지. */
export const setup = (h) => { hooks = h; };

const names = () => ({ cpu: 'CPU', gpu: 'GPU', memory: 'RAM', disk: now?.ssd === false ? '디스크' : 'SSD' });
const percent = (v) => (v == null ? '–' : `${v}%`);

/* ---------- 알약 ---------- */
export function pill() {
  if (!now) return null;
  return [Object.entries(names()).map(([id, name]) => `<span class="u-item"><span class="dim">${name}</span><b class="num">${percent(now[id])}</b></span>`).join(''), '눌러서 많이 쓰는 프로그램 보기'];
}

/* ---------- 카드 ---------- */
const gb = (v) => `${(v / GB).toFixed(v < 100 * GB ? 1 : 0)} GB`;
const size = (v) => (v >= GB ? gb(v) : v >= MB ? `${(v / MB).toFixed(v < 10 * MB ? 1 : 0)} MB` : `${Math.round(v / 1024)} KB`);
const share = (v) => `${v < 10 ? v.toFixed(1) : Math.round(v)}%`;
const WORTH = { cpu: share, gpu: share, memory: size, disk: (v) => `${size(v)}/s` };
const NOTE = {
  cpu: (t) => `논리 프로세서 ${t.cores}개`,
  gpu: () => '가장 바쁜 엔진 기준',
  memory: (t) => `${gb(t.memory_total)} 중 ${gb(t.memory_used)} 사용`,
  disk: (t) => `${t.drive} 드라이브 ${gb(t.disk_total)} 중 ${gb(t.disk_free)} 남음`,
};

const root = $('#usage');
root.innerHTML = '<div class="u-tabs" role="tablist"></div><div class="u-head"></div><div class="u-list"></div>';
const [tabs, head, list] = root.children;
const rows = new Map();

function row(p, most) {
  let e = rows.get(p.name);
  if (!e) {
    e = Object.assign(document.createElement('div'), { className: 'u-row' });
    e.innerHTML = `${p.icon ? `<img src="${p.icon}" alt="" draggable="false">` : `<i>${icons.cpu}</i>`}<span class="u-name"></span><span class="sub num"></span><b class="num"></b>`;
    e.children[1].textContent = e.title = p.name;
    rows.set(p.name, e);
  }
  e.children[2].textContent = p.count > 1 ? `${p.count}개` : '';
  e.children[2].title = '이 프로그램의 프로세스 수';
  e.children[3].textContent = WORTH[kind](p.value);
  e.style.setProperty('--w', `${(100 * p.value / most).toFixed(1)}%`);
  return e;
}

/** 순위가 바뀌면 줄이 제자리로 미끄러진다. */
function drawList() {
  const found = top?.[kind];
  if (!found?.length) {
    rows.clear();
    list.innerHTML = `<p class="sub">${!top ? '프로그램을 살펴보는 중…' : found ? '지금 쓰는 프로그램이 없습니다.' : now?.gpu == null ? 'GPU 사용률을 읽지 못했습니다.' : 'GPU를 재는 중…'}</p>`;
    return;
  }
  glide(() => list.children, () => {
    const next = found.map((p) => row(p, found[0].value));
    for (const [name, e] of rows) if (!next.includes(e)) rows.delete(name);
    list.replaceChildren(...next);
  }, list);
}

function drawTop() {
  morph(tabs, Object.entries(names()).map(([id, name]) => `<button role="tab" data-usage="${id}" data-id="${id}" aria-selected="${id === kind}"><span class="sub">${name}</span><b class="num">${percent(now?.[id])}</b><span class="meter"><i style="width:${now?.[id] ?? 0}%"></i></span></button>`).join(''));
  morph(head, `<b>${kind === 'disk' ? '많이 읽고 쓰는 프로그램' : '많이 쓰는 프로그램'}</b><span class="sub num">${top ? esc(NOTE[kind](top)) : ''}</span>`);
}
const draw = () => { drawTop(); drawList(); };
const card = popover(root, draw, '.u-tabs > button, .u-head', () => hooks);

/** 카드를 보는 동안에만 프로그램별 값을 읽는다. */
async function read() {
  clearTimeout(timer);
  if (!card.opened()) return;
  try {
    const next = await invoke('programs');
    if (!card.opened()) return;
    top = next;
    draw();
  } catch (e) { console.error(e); }
  clearTimeout(timer);
  timer = setTimeout(read, EVERY);
}

let from = null;
export function toggle(which, anchor) {
  // 다른 사용률 알약으로 열어 둔 카드면 닫지 않고 고른 것만 바꾼다.
  if (card.opened() && from !== anchor) { from = anchor; kind = which; draw(); return; }
  if (!card.opened()) { kind = which; top = null; rows.clear(); }
  from = anchor;
  card.toggle(anchor);
  read();
}
export function close() { card.close(); }

export function receive(u) {
  now = u;
  if (card.opened()) drawTop();
}

root.addEventListener('click', (e) => {
  const tab = e.target.closest('[data-usage]');
  if (!tab || tab.dataset.usage === kind) return;
  kind = tab.dataset.usage;
  rows.clear();
  list.replaceChildren();
  draw();
});
