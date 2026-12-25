// 날씨와 세계 시각 알약을 누르면 뜨는 카드와, 두 곳의 날씨 자료(Open-Meteo).
import { icons } from './icons.js';
import { morph } from './motion.js';
import { chosen, timeAt } from './places.js';
import { popover } from './popover.js';

const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
let hooks;
/** changed, top: 카드 공통. settings(): 지금 설정, lost(): 위치를 찾지 못한 까닭, loaded(): 새 날씨를 받음. */
export const setup = (h) => { hooks = h; };

const TEXT = [[0, '맑음'], [1, '대체로 맑음'], [2, '구름 조금'], [3, '흐림'], [48, '안개'], [57, '이슬비'], [67, '비'], [77, '눈'], [82, '소나기'], [86, '눈'], [99, '천둥 번개']];
export const skyText = (code) => TEXT.find(([max]) => code <= max)?.[1] ?? '';
export function skyIcon(code, day = 1) {
  if (code <= 1) return day ? icons.sun : icons.moon;
  if (code >= 95) return icons.storm;
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return icons.snow;
  return code >= 51 ? icons.rain : icons.cloud;
}
export const degree = (v, unit) => `${Math.round(unit === 'F' ? v * 1.8 + 32 : v)}°`;
const deg = (v) => degree(v, hooks.settings().temp_unit);

/* ---------- 자료 ---------- */
const FIELDS = 'current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,is_day,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max&forecast_days=7&forecast_hours=30&timezone=auto&timeformat=unixtime&wind_speed_unit=ms';
const got = {};
const place = (kind) => chosen(kind, hooks.settings());
const keyOf = (p) => `${p.lat},${p.lon}`;
/** 지금 고른 곳의 자료. 다른 곳을 받아 둔 것은 쓰지 않는다. */
const now = (kind) => (got[kind]?.key === keyOf(place(kind)) ? got[kind] : null);
export const weather = () => now('weather')?.data ?? null;

/** 새로 받는다. 실패하면 false를 돌려주고, 받아 둔 자료는 남긴다. */
export async function load(kind) {
  const p = place(kind), g = now(kind) ?? { key: keyOf(p), data: null, at: 0 };
  got[kind] = Object.assign(g, { tried: Date.now(), failed: false });
  try {
    const res = await fetch(`https://api.open-meteo.com/v1/forecast?latitude=${p.lat}&longitude=${p.lon}&${FIELDS}`);
    if (!res.ok) throw new Error(res.status);
    Object.assign(g, { data: await res.json(), at: Date.now() });
  } catch { g.failed = true; }
  if (got[kind] !== g) return true; // 받는 사이에 다른 곳을 골랐다.
  hooks.loaded();
  redraw(kind);
  hooks.changed();
  return !g.failed;
}
/** 카드가 열려 있는 동안 10분마다, 실패했으면 1분마다 다시 받는다. */
function keep(kind) {
  const g = now(kind);
  if (!g || Date.now() - g.tried > (g.failed ? 60e3 : 600e3)) load(kind);
}

/* ---------- 카드 공통 ---------- */
const foot = (kind, label) => {
  const g = now(kind), minutes = g?.data ? Math.floor((Date.now() - g.at) / 60e3) : 0;
  return `<div class="gh-foot"><button class="gh-open" data-place="${kind}">${label}</button>${kind === 'weather' && !hooks.settings().auto_city ? '<button class="gh-open" data-locate title="Windows 위치 서비스로 지금 있는 동네를 찾습니다.">현재 위치</button>' : ''}${g?.data ? `<span class="sub">Open-Meteo · ${minutes ? `${minutes}분 전` : '방금'} 갱신</span>` : ''}</div>`;
};
const missing = (kind) => `<p class="sub sky-none" role="status">${now(kind)?.failed ? '날씨를 불러오지 못했습니다. 인터넷 연결을 확인해 주세요.' : '날씨를 불러오는 중…'}</p>`;
const format = (zone, o, at = Date.now()) => new Intl.DateTimeFormat('ko-KR', { timeZone: zone, ...o }).format(at);
const dateKey = (zone, at) => format(zone, { year: 'numeric', month: '2-digit', day: '2-digit' }, at);
const chance = (v) => `<span class="sky-rain num">${v >= 10 ? `${v}%` : ''}</span>`;

/* ---------- 날씨 ---------- */
function forecast({ current, hourly, daily, timezone: zone }) {
  const hour = (at) => (hooks.settings().clock_24 ? format(zone, { hour: '2-digit', hourCycle: 'h23' }, at) : format(zone, { hour: 'numeric', hourCycle: 'h12' }, at));
  const next = hourly.time.map((t, i) => i).filter((i) => hourly.time[i] * 1000 > Date.now()).filter((_, n) => n % 3 === 2).slice(0, 6);
  const wet = [0, ...next].some((i) => hourly.precipitation_probability[i] >= 10);
  const slot = (name, code, day, rain, temp) => `<div><span class="sub num">${name}</span>${skyIcon(code, day)}${wet ? chance(rain) : ''}<b class="num">${deg(temp)}</b></div>`;
  const today = dateKey(zone), days = daily.time.map((t, i) => i).filter((i) => dateKey(zone, daily.time[i] * 1000) >= today);
  const first = days[0] ?? 0, low = Math.min(...days.map((i) => daily.temperature_2m_min[i])), span = Math.max(...days.map((i) => daily.temperature_2m_max[i])) - low || 1;
  const tiles = [[deg(current.apparent_temperature), '체감'], [`${current.relative_humidity_2m}%`, '습도'], [`${current.wind_speed_10m.toFixed(1)} m/s`, '바람'], [`${daily.precipitation_probability_max[first] ?? 0}%`, '비·눈 확률']];
  return `<div class="sky-now"><i class="sky-icon">${skyIcon(current.weather_code, current.is_day)}</i><b class="num">${deg(current.temperature_2m)}</b>
      <span><b>${skyText(current.weather_code)}</b><span class="sub num">최고 ${deg(daily.temperature_2m_max[first])} · 최저 ${deg(daily.temperature_2m_min[first])}</span></span></div>
    <div class="stats sky-stats">${tiles.map(([v, name]) => `<div><b class="num">${v}</b><span class="sub">${name}</span></div>`).join('')}</div>
    <section><h2>시간별 예보</h2><div class="sky-hours">${slot('지금', current.weather_code, current.is_day, hourly.precipitation_probability[0], current.temperature_2m)}${next.map((i) => slot(hour(hourly.time[i] * 1000), hourly.weather_code[i], hourly.is_day[i], hourly.precipitation_probability[i], hourly.temperature_2m[i])).join('')}</div></section>
    <section><h2>주간 예보</h2>${days.map((i) => {
      const min = daily.temperature_2m_min[i], max = daily.temperature_2m_max[i], at = daily.time[i] * 1000;
      return `<div class="sky-day" title="${format(zone, { month: 'long', day: 'numeric' }, at)} ${skyText(daily.weather_code[i])}"><span>${dateKey(zone, at) === today ? '오늘' : format(zone, { weekday: 'long' }, at)}</span>${skyIcon(daily.weather_code[i])}${chance(daily.precipitation_probability_max[i])}
        <span class="sub num">${deg(min)}</span><span class="sky-range"><i style="left:${((min - low) / span * 100).toFixed(1)}%;right:${(100 - (max - low) / span * 100).toFixed(1)}%"></i></span><b class="num">${deg(max)}</b></div>`;
    }).join('')}</section>`;
}
const heading = (p, here) => `<div class="sky-place"><b>${esc(p.name)}</b>${here ? `<i class="sky-here" title="현재 위치 자동 인식">${icons.pin}</i>` : ''}<span class="sub">${esc(p.region)}</span></div>`;
function drawSky() {
  const data = weather();
  morph(sky.root, `<header>날씨</header>${heading(place('weather'), hooks.settings().auto_city)}${hooks.settings().auto_city && hooks.lost() ? `<p class="sub sky-lost" role="status">${hooks.lost()}</p>` : ''}${data ? forecast(data) : missing('weather')}${foot('weather', '지역 바꾸기')}`);
}

/* ---------- 세계 시각 ---------- */
/** 그 시간대가 세계 표준시보다 앞선 분. */
export function offset(zone, at = Date.now()) {
  const text = new Intl.DateTimeFormat('en-US', { timeZone: zone, timeZoneName: 'longOffset' }).formatToParts(at).find((p) => p.type === 'timeZoneName').value;
  const [, sign, h, m] = text.match(/([+-])(\d+):(\d+)/) ?? [0, '+', 0, 0];
  return (sign === '-' ? -1 : 1) * (h * 60 + +m);
}
export function compare(zone, mine, at = Date.now()) {
  const gap = offset(zone, at) - offset(mine, at), size = Math.abs(gap);
  if (!gap) return '이 PC와 시각이 같습니다.';
  const length = [Math.floor(size / 60) && `${Math.floor(size / 60)}시간`, size % 60 && `${size % 60}분`].filter(Boolean).join(' ');
  return `이 PC보다 ${length} ${gap > 0 ? '빠릅니다' : '느립니다'}.`;
}
function drawZone() {
  const p = place('world'), data = now('world')?.data, at = Date.now(), h24 = hooks.settings().clock_24;
  const mine = Intl.DateTimeFormat().resolvedOptions().timeZone;
  const there = dateKey(p.zone, at), here = dateKey(mine, at);
  const day = there === here ? '오늘' : there > here ? '내일' : '어제';
  const line = (zone) => format(zone, { month: 'long', day: 'numeric', weekday: 'short' }, at);
  const row = (name, zone, note) => `<div class="zone-row"><span><b>${name}</b><span class="sub">${format(zone, { timeZoneName: 'long' }, at).replace(/^[\d.\s]+/, '')}</span></span><span><b class="num" data-roll="${timeAt(zone, h24)}"></b><span class="sub num">${note}${line(zone)}</span></span></div>`;
  const min = data?.daily.temperature_2m_min[0], max = data?.daily.temperature_2m_max[0];
  morph(zone.root, `<header>세계 시각</header>${heading(p)}<p class="zone-gap">${compare(p.zone, mine, at)}</p>
    <div class="zone-rows">${row(esc(p.name), p.zone, `${day} · `)}${row('이 PC', mine, '')}</div>
    ${data ? `<div class="zone-sky">${skyIcon(data.current.weather_code, data.current.is_day)}<b class="num">${deg(data.current.temperature_2m)}</b><span>${skyText(data.current.weather_code)}</span><span class="sub num">최고 ${deg(max)} · 최저 ${deg(min)}</span></div>` : missing('world')}
    ${foot('world', '도시 바꾸기')}`);
}

export const sky = popover($('#sky'), drawSky, 'header, .sky-place, .sky-now, .stats > div, section, .sky-none, .gh-foot', () => hooks);
export const zone = popover($('#zone'), drawZone, 'header, .sky-place, .zone-gap, .zone-row, .zone-sky, .sky-none, .gh-foot', () => hooks);
const CARDS = { weather: [sky, drawSky], world: [zone, drawZone] };
function redraw(kind) {
  const [card, draw] = CARDS[kind];
  if (card.opened()) draw();
}
/** 위치를 새로 찾았거나 찾지 못했을 때 열린 카드에 반영한다. */
export const refresh = () => { redraw('weather'); hooks.changed(); };
export function toggle(kind, anchor) {
  const [card] = CARDS[kind];
  if (!card.opened()) { if (now(kind)?.failed) load(kind); else keep(kind); }
  card.toggle(anchor);
}
// 시각과 갱신 시간이 카드를 연 채로도 흐른다.
setInterval(() => { for (const kind in CARDS) if (CARDS[kind][0].opened()) { keep(kind); redraw(kind); } }, 1000);
