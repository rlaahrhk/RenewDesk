// Claude·Codex 사용 한도. 알약의 고리와 글자, 누르면 뜨는 자세한 카드를 그린다. 자료에 있는 한도만 보여 준다.
import { icons, codexLogo } from './icons.js';
import { morph, rise, stagger } from './motion.js';

const root = document.querySelector('#ai');
const NAMES = { claude: 'Claude', codex: 'Codex' }, DAY = 86400;
let data = {}, opened = false, hooks, closing;

/** changed: 카드 자리가 바뀜, top: 바가 위에 있는지. */
export const setup = (h) => { hooks = h; };

const seconds = () => Date.now() / 1000;
const logo = (id, where) => (id === 'claude' ? icons.claude : codexLogo(where));
const services = () => Object.keys(NAMES).filter((id) => data[id]?.limits.length).map((id) => [id, data[id]]);

/** 남은 시간을 큰 단위 두 개까지 적는다. */
export function span(s) {
  const m = Math.max(1, Math.ceil(s / 60)), d = Math.floor(m / 1440), h = Math.floor(m / 60) % 24;
  if (d) return h ? `${d}일 ${h}시간` : `${d}일`;
  return [h && `${h}시간`, m % 60 && `${m % 60}분`].filter(Boolean).join(' ');
}

function period(minutes) {
  if (minutes >= 40000) return '월간';
  if (minutes === 10080) return '주간';
  return minutes % 1440 ? `${Math.round(minutes / 60)}시간` : `${minutes / 1440}일`;
}

/** 바깥 고리는 긴 한도, 안쪽 고리는 짧은 한도. */
function rings(limits, size, width, gap) {
  const c = size / 2;
  return `<svg class="ring" viewBox="0 0 ${size} ${size}" aria-hidden="true">${[...limits].reverse().map((l, i) => {
    const r = c - width / 2 - i * (width + gap), around = 2 * Math.PI * r;
    return `<circle cx="${c}" cy="${c}" r="${r}" style="stroke-width:${width}"/><circle class="used ${i ? 'inner' : 'outer'}" cx="${c}" cy="${c}" r="${r}" style="stroke-width:${width}" opacity="${l.percent > 0 ? 1 : 0}" stroke-dasharray="${(around * Math.min(100, l.percent) / 100).toFixed(2)} ${around.toFixed(2)}"/>`;
  }).join('')}</svg>`;
}

/* ---------- 알약 ---------- */
/** 사용률과 남은 시간은 같은 자리에 겹쳐 두어, 번갈아 보여도 알약 너비가 흔들리지 않는다. */
export function pill(next) {
  data = next;
  if (opened) draw();
  const list = services();
  if (!list.length) { close(); return null; }
  return [list.map(([id, { limits }]) => `${logo(id, 'pill')}${rings(limits, 20, 2.4, 1.2)}<span class="turn"><b class="num">${Math.round(limits[0].percent)}%</b><b class="num">${span(limits[0].resets_at - seconds()).replace(/일 .*/, '일')}</b></span>`).join(''), '눌러서 AI 사용 한도 자세히 보기'];
}
setInterval(() => document.querySelector('#w-ai')?.classList.toggle('until'), 3000);

/* ---------- 카드 ---------- */
const date = (s, o) => new Intl.DateTimeFormat('ko-KR', { timeZone: 'Asia/Seoul', ...o }).format(new Date(s * 1000));

/** 지금 속도로 쓰면 초기화 전에 다 쓰는지. 기간의 5%가 지나기 전에는 어림하지 않는다. */
export function runsOut(l, now) {
  const left = l.resets_at - now, passed = l.minutes * 60 - left;
  if (l.percent < 5 || l.percent >= 100 || passed < l.minutes * 3) return null;
  const more = (100 - l.percent) * passed / l.percent;
  return more < left ? more : null;
}

function note(l, now) {
  const left = l.resets_at - now, soon = runsOut(l, now);
  if (l.percent >= 100) return `<span class="warn">${span(left)} 뒤 다시 사용 가능</span>`;
  if (soon) return `<span class="warn">이 속도면 ${span(soon)} 뒤 소진</span>`;
  if (left < DAY) return `<span class="sub">${span(left)} 뒤 초기화</span>`;
  return `<span class="sub">${date(l.resets_at, left < 6 * DAY ? { weekday: 'long', hour: 'numeric', minute: '2-digit' } : { month: 'long', day: 'numeric' }).replace(/[()]/g, '')} 초기화</span>`;
}

function section([id, { plan, limits }]) {
  const now = seconds(), long = limits.at(-1), left = Math.max(0, 100 - Math.round(long.percent)), days = (long.resets_at - now) / DAY;
  const rows = [...limits].reverse().map((l, i) => `<div class="line"><i class="${i ? 'inner' : 'outer'}"></i><b>${period(l.minutes)}</b><b class="num">${Math.round(l.percent)}%</b>${note(l, now)}</div>`).join('');
  const pace = !left ? '' : days >= 1 ? `하루 약 ${left < days * 10 ? Math.floor(left / days * 10) / 10 : Math.floor(left / days)}%씩 사용 가능` : '초기화 전까지 사용 가능';
  return `<div class="service"><div class="title"><span class="badge ${id}">${logo(id, 'card')}</span><b>${NAMES[id]}</b>${plan ? `<span class="plan">${plan[0].toUpperCase()}${plan.slice(1).replace(/[^\w .-]/g, '')}</span>` : ''}</div>
    <div class="detail"><div class="gauge">${rings(limits, 76, 9, 2.5)}<span><b class="num">${left}</b><span class="sub">남음</span></span></div>
      <div class="lines">${rows}<div class="line rest"><i></i><b>남음</b><b class="num">${left}%</b><span class="sub">${pace}</span></div></div></div></div>`;
}

const draw = () => morph(root, `<header>AI 사용 한도</header>${services().map(section).join('')}`);

export function toggle(anchor) {
  if (opened) { close(); return; }
  opened = true;
  clearTimeout(closing);
  draw();
  root.hidden = false;
  const a = anchor.getBoundingClientRect(), w = root.offsetWidth;
  root.style.left = `${Math.max(10, Math.min(innerWidth - w - 10, a.x + a.width / 2 - w / 2))}px`;
  root.offsetWidth;
  root.classList.add('open');
  stagger(root.querySelectorAll('header, .title, .gauge, .line'), (e, delay) => rise(e, delay, hooks.top() ? -10 : 10));
  hooks.changed();
}

export function close() {
  if (!opened) return;
  opened = false;
  root.classList.remove('open');
  hooks.changed();
  closing = setTimeout(() => { root.hidden = true; hooks.changed(); }, 200);
}
