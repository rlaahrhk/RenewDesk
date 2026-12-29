// 바 양쪽의 작은 위젯. 자료가 없거나 숨긴 위젯은 자리도 차지하지 않는다.
import { icons } from './icons.js';
import * as ai from './ai.js';
import * as chzzk from './chzzk.js';
import * as github from './github.js';
import * as media from './media.js';
import * as system from './usage.js';
import { LAYOUT, WIDGETS, clean, nameOf, unused } from './defaults.js';
import { chosen, timeAt } from './places.js';
import { fit, glide, morph, digits } from './motion.js';

const $ = (s) => document.querySelector(s);
const HISTORY = 24;
let usage = null, data = {}, cpu = [], settings, last = {};

export { LAYOUT, WIDGETS, clean, nameOf, unused };

/** 바에 놓인 알약 모두. */
export const pills = () => document.querySelectorAll('#bar .pill');

const meter = (v) => `<span class="meter"><i style="width:${v}%"></i></span>`;

function line(values) {
  const w = 34, h = 14, step = w / (HISTORY - 1), from = HISTORY - values.length;
  const points = values.map((v, i) => `${((from + i) * step).toFixed(1)},${(h - 1.5 - (v / 100) * (h - 3)).toFixed(1)}`).join(' ');
  return `<svg class="spark" viewBox="0 0 ${w} ${h}" aria-hidden="true"><polyline points="${points}"/></svg>`;
}

const views = {
  media: () => media.pill(),
  system: () => system.pill(),
  memory: () => usage && [`${icons.memory}<b class="num">${usage.memory}%</b>${settings.memory_gb ? `<span class="dim num">${usage.gb.toFixed(1)} GB</span>` : ''}${settings.memory_bar ? meter(usage.memory) : ''}`, '메모리, 눌러서 많이 쓰는 프로그램 보기'],
  cpu: () => usage && [`${icons.cpu}<b class="num">${usage.cpu}%</b>${settings.cpu_graph ? line(cpu) : ''}`, 'CPU, 눌러서 많이 쓰는 프로그램 보기'],
  ai: () => ai.pill(data),
  github: () => github.activityPill(settings.github_days),
  pulls: () => github.pullsPill(),
  chzzk: () => chzzk.pill(),
  world: () => {
    const { zone, name } = chosen('world', settings);
    return [timeAt(zone, settings.clock_24), `${name} 시각, 눌러서 시차와 날씨 보기`];
  },
};

/** 자료가 없어 바에 보이지 않는 위젯인지. */
export const empty = (id) => !views[id]();

const placed = (layout) => ['left', 'right'].every((side) => [...$(`.side.${side}`).children].map((e) => e.id).join() === layout[side].map((id) => `w-${id}`).join());

function place(layout) {
  for (const side of ['left', 'right']) {
    const box = $(`.side.${side}`), now = layout[side].map((id) => `w-${id}`);
    if ([...box.children].map((e) => e.id).join() === now.join()) continue;
    box.replaceChildren(...now.map((id) => {
      const e = document.getElementById(id) ?? document.createElement(id === 'w-media' ? 'div' : 'button');
      if (!e.id) { Object.assign(e, { id, className: 'pill hit widget', hidden: true }); delete last[id.slice(2)]; }
      return e;
    }));
  }
}

/** 바뀐 위젯만 다시 그린다. 하나라도 나타나거나 사라졌으면 true. */
export function draw(next = settings) {
  settings = next;
  if (!settings) return false;
  const layout = settings.widget_layout, list = [...layout.left, ...layout.right].map((id) => [id, views[id]()]);
  const moved = !placed(layout) || list.some(([id, view]) => $(`#w-${id}`).hidden !== !view);
  const paint = () => {
    for (const [id, view] of list) {
      const e = $(`#w-${id}`);
      e.hidden = !view;
      if (!view || last[id] === view.join()) continue;
      last[id] = view.join();
      e.title = view[1];
      fit(e, () => (id === 'world' ? digits(e.firstElementChild ?? e.appendChild(Object.assign(document.createElement('b'), { className: 'num' })), view[0]) : morph(e, view[0])));
    }
  };
  if (moved) glide(pills, () => { place(layout); paint(); }); else paint();
  return moved;
}

export function setUsage(u) { usage = u; system.receive(u); cpu = [...cpu, u.cpu].slice(-HISTORY); return draw(); }
export function setData(d) { data = d; github.receive(d.github); return draw(); }
/** 설정 화면에 보일 연결 상태. */
export const links = () => data;
export function setChzzk(c) { chzzk.receive(c); return draw(); }
export function setMedia(m) { media.receive(m); return draw(); }
