// 바 양쪽의 작은 위젯. 자료가 없거나 숨긴 위젯은 자리도 차지하지 않는다.
import { icons } from './icons.js';
import { fit, glide, morph, roll } from './motion.js';

const $ = (s) => document.querySelector(s);
const HISTORY = 24;
let usage = null, data = {}, cpu = [], settings, last = {};

export const WIDGETS = [['memory', '메모리'], ['cpu', 'CPU'], ['ai', 'Claude·Codex 사용률'], ['github', 'GitHub 기여'], ['world', '세계 시각']];
export const ZONES = [['Asia/Seoul', '서울'], ['Asia/Tokyo', '도쿄'], ['Asia/Shanghai', '베이징'], ['Asia/Singapore', '싱가포르'], ['Asia/Dubai', '두바이'], ['Europe/Paris', '파리'], ['Europe/London', '런던'], ['America/New_York', '뉴욕'], ['America/Los_Angeles', '로스앤젤레스'], ['Australia/Sydney', '시드니']];
export const CITIES = [['서울', 37.5665, 126.978], ['부산', 35.1796, 129.0756], ['인천', 37.4563, 126.7052], ['대구', 35.8714, 128.6014], ['대전', 36.3504, 127.3845], ['광주', 35.1595, 126.8526], ['울산', 35.5384, 129.3114], ['수원', 37.2636, 127.0286], ['강릉', 37.7519, 128.8761], ['제주', 33.4996, 126.5312]];

/** 바에 놓인 알약 모두. */
export const pills = () => document.querySelectorAll('#bar .pill');

const meter = (v) => `<span class="meter"><i style="width:${v}%"></i></span>`;

function line(values) {
  const w = 34, h = 14, step = w / (HISTORY - 1), from = HISTORY - values.length;
  const points = values.map((v, i) => `${((from + i) * step).toFixed(1)},${(h - 1.5 - (v / 100) * (h - 3)).toFixed(1)}`).join(' ');
  return `<svg class="spark" viewBox="0 0 ${w} ${h}" aria-hidden="true"><polyline points="${points}"/></svg>`;
}

function ring(icon, limit) {
  const p = Math.round(limit.percent), r = 6.5, around = 2 * Math.PI * r;
  return `${icon}<svg class="ring" viewBox="0 0 18 18" aria-hidden="true"><circle cx="9" cy="9" r="${r}"/><circle class="used" cx="9" cy="9" r="${r}" stroke-dasharray="${(around * Math.min(100, p)) / 100} ${around}"/></svg><b class="num">${p}%</b>`;
}

const when = (s) => new Intl.DateTimeFormat('ko-KR', { timeZone: 'Asia/Seoul', month: 'long', day: 'numeric', hour: 'numeric', minute: '2-digit' }).format(new Date(s * 1000));

const views = {
  memory: () => usage && [`${icons.memory}<b class="num">${usage.memory}%</b>${settings.memory_gb ? `<span class="dim num">${usage.gb.toFixed(1)} GB</span>` : ''}${settings.memory_bar ? meter(usage.memory) : ''}`, '메모리'],
  cpu: () => usage && [`${icons.cpu}<b class="num">${usage.cpu}%</b>${settings.cpu_graph ? line(cpu) : ''}`, 'CPU'],
  ai: () => {
    const { claude, claude_week: week, codex } = data;
    // 5시간 한도가 막 초기화돼 새 기록이 없으면 주간 한도를 보여 준다.
    const shown = claude ?? week;
    if (!shown && !codex) return null;
    const tips = [claude && `Claude 5시간 한도 ${Math.round(claude.percent)}% 사용, ${when(claude.resets_at)}에 초기화`, week && `Claude 주간 한도 ${Math.round(week.percent)}% 사용`, codex && `Codex 한도 ${Math.round(codex.percent)}% 사용, ${when(codex.resets_at)}에 초기화`];
    return [(shown ? ring(icons.claude, shown) : '') + (codex ? ring(icons.codex, codex) : ''), tips.filter(Boolean).join('\n')];
  },
  github: () => {
    const days = data.github;
    if (!days) return null;
    const top = Math.max(...days, 1);
    const cells = days.map((n) => `<i style="opacity:${n ? (.4 + .6 * (n / top)).toFixed(2) : .16}"></i>`).join('');
    return [`${icons.github}<b>오늘 ${days.at(-1)}</b>${settings.github_days ? `<span class="days">${cells}</span>` : ''}`, `최근 7일 기여 ${days.reduce((a, b) => a + b, 0)}회`];
  },
  world: () => {
    const [zone, name] = ZONES.find(([z]) => z === settings.world_zone) ?? ZONES[0];
    const time = new Intl.DateTimeFormat('ko-KR', { timeZone: zone, hour: settings.clock_24 ? '2-digit' : 'numeric', minute: '2-digit', hourCycle: settings.clock_24 ? 'h23' : 'h12' }).format(new Date());
    return [time, `${name} 시각, 눌러서 다른 도시 고르기`];
  },
};

/** 위젯이 놓인 자리. 어느 쪽에도 없으면 빠진 위젯이다. */
export const LAYOUT = { left: ['memory', 'cpu', 'ai'], right: ['github', 'world'] };
export const unused = (layout) => WIDGETS.map(([id]) => id).filter((id) => !layout.left.includes(id) && !layout.right.includes(id));
/** 모르는 이름과 겹친 이름을 걷어 낸다. */
export function clean(layout) {
  const seen = new Set(), keep = (id) => WIDGETS.some(([w]) => w === id) && !seen.has(id) && !!seen.add(id);
  return { left: (layout?.left ?? []).filter(keep), right: (layout?.right ?? []).filter(keep) };
}
export const nameOf = (id) => WIDGETS.find(([w]) => w === id)[1];
/** 자료가 없어 바에 보이지 않는 위젯인지. */
export const empty = (id) => !views[id]();

const placed = (layout) => ['left', 'right'].every((side) => [...$(`.side.${side}`).children].map((e) => e.id).join() === layout[side].map((id) => `w-${id}`).join());

function place(layout) {
  for (const side of ['left', 'right']) {
    const box = $(`.side.${side}`), now = layout[side].map((id) => `w-${id}`);
    if ([...box.children].map((e) => e.id).join() === now.join()) continue;
    box.replaceChildren(...now.map((id) => {
      const e = document.getElementById(id) ?? document.createElement(id === 'w-world' ? 'button' : 'div');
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
      fit(e, () => (id === 'world' ? roll(e.firstElementChild ?? e.appendChild(Object.assign(document.createElement('b'), { className: 'num' })), view[0]) : morph(e, view[0])));
    }
  };
  if (moved) glide(pills, () => { place(layout); paint(); }); else paint();
  return moved;
}

export function setUsage(u) { usage = u; cpu = [...cpu, u.cpu].slice(-HISTORY); return draw(); }
export function setData(d) { data = d; return draw(); }
