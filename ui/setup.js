// 설치 창: 고른 설정을 작은 바탕 화면에 바로 보여 주고, 마지막에 한꺼번에 설치한다.
import { ACCENTS, WIDGETS, LAYOUT, accentOf, complete, textOn } from './defaults.js';
import { codexLogo, icons } from './icons.js';
import { digits, glide, morph, rise, setup as motion, stagger } from './motion.js';
import { chosen, far, join, loadDongs, near, popular, timeAt } from './places.js';
import './overscroll.js';

const { invoke } = window.__TAURI__.core, { listen } = window.__TAURI__.event;
const me = window.__TAURI__.window.getCurrentWindow();
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const root = document.documentElement.style, desk = $('#desk'), page = $('#page'), foot = $('#foot');

const reduced = matchMedia('(prefers-reduced-motion: reduce)');
let s, before, info, autostart, desktop;
/** 최신 버전 확인: wait 확인 중, new 받을 것이 있음, same 이 파일이 최신, offline 확인하지 못함 */
let check = 'wait', checking, percent = 0;
const blocked = () => check !== 'wait' && info.newer;
const calm = () => !s || s.calm || reduced.matches;
motion({ calm, follow() {} });

/* ---------- 항목 ---------- */
const row = (attrs, title, sub, end) => `<button class="row" ${attrs}><span>${title}${sub ? `<span class="sub">${sub}</span>` : ''}</span>${end}</button>`;
const sw = (key, title, sub = '', on = s[key]) => row(`data-set="${key}" role="switch" aria-checked="${!!on}"`, title, sub, '<span class="switch"><i></i></span>');
const seg = (key, title, options) => `<div class="row"><span>${title}</span><span class="segment" role="radiogroup" aria-label="${title}">${options.map(([v, name]) => `<button role="radio" data-pick="${key}:${v}" aria-checked="${s[key] === v}">${name}</button>`).join('')}</span></div>`;
const group = (...rows) => `<div class="group">${rows.join('')}</div>`;
const place = (kind, title) => row(`data-act="city:${kind}"`, title, '', `<span class="value">${esc(chosen(kind, s).name)}${icons.chevron}</span>`);
const facts = (list) => `<ul class="facts">${list.map((t) => `<li>${icons.check}<span>${t}</span></li>`).join('')}</ul>`;
const VERSIONS = {
  wait: () => '최신 버전을 확인하고 있습니다.', new: () => `최신 ${esc(info.latest)} 버전을 받아 설치합니다.`, same: () => `최신 ${esc(info.version)} 버전을 설치합니다.`,
  offline: () => `최신 버전을 확인하지 못해 이 파일에 든 ${esc(info.version)} 버전을 설치합니다.`,
};
const LOGO = '<div class="logo-mark" aria-hidden="true"><i></i><u></u></div>';
const uses = (id) => ['left', 'right'].some((side) => s.widget_layout[side].includes(id));

const PAGES = {
  welcome: {
    title: () => (blocked() ? '이미 더 새로운 버전이 있습니다' : info.installed ? 'RenewDesk를 다시 설정하고 설치합니다' : 'RenewDesk를 설치합니다'),
    sub: () => (blocked() ? `지금 ${esc(info.installed)} 버전을 쓰고 있어서 ${esc(info.latest ?? info.version)} 버전은 설치하지 않습니다.`
      : info.installed ? `지금 ${esc(info.installed)} 버전을 쓰고 있습니다. 쓰던 설정이 미리 골라져 있으니 바꿀 것만 바꾸면 됩니다.`
        : 'Windows 11 작업 표시줄을 알약 모양 바와 퀵패널로 바꿉니다.'),
    body: () => LOGO + (blocked() ? '' : facts([VERSIONS[check](), '고르는 대로 이 창의 바탕 화면에 바로 보입니다.', '관리자 권한 없이 내 계정에만 설치합니다.', '모든 설정은 나중에 퀵패널의 설정에서 바꿀 수 있습니다.'])),
    foot: () => (blocked() ? [['shut', '닫기', 1]] : [['install', info.installed ? '설정 그대로 설치' : '기본 설정으로 설치'], ['next', '설정 고르기', 1]]),
  },
  bar: {
    step: true, title: () => '바와 Windows', sub: () => 'Windows 기능 가운데 무엇을 RenewDesk로 바꿀지 고릅니다. 종료하거나 제거하면 모두 되돌립니다.',
    body: () => group(seg('position', '바 위치', [['bottom', '아래'], ['top', '위']]), sw('replace_taskbar', 'Windows 작업 표시줄 숨기기', '끄면 작업 표시줄과 바를 함께 씁니다.'))
      + group(sw('own_start', '시작 메뉴', '시작 단추로 RenewDesk 시작 화면을 엽니다.'), sw('replace_alt_tab', 'Alt+Tab 창 전환', '열린 창을 큰 미리보기로 보여 줍니다.'), sw('own_toast', '알림', 'Windows 알림 배너 대신 RenewDesk 카드로 띄웁니다.')),
  },
  look: {
    step: true, title: () => '모양', sub: () => '바와 카드의 색과 움직임을 고릅니다.',
    body: () => group(`<div class="row"><span>강조색</span><span class="swatches">${ACCENTS.map(([v, name]) => `<button data-pick="accent:${v}" title="${name}" aria-label="${name}" aria-pressed="${s.accent === v}" style="background:rgb(${accentOf(v, windowsAccent()).color})"></button>`).join('')}</span></div>`)
      + group(sw('blur', '배경 블러', '끄면 불투명한 배경을 씁니다.'), `<label class="row stack"><span class="line">배경 진하기<b class="num" id="glass-now">${s.glass}%</b></span><input type="range" min="30" max="95" step="1" value="${s.glass}" data-range="glass" aria-label="배경 진하기" ${s.blur ? '' : 'disabled'}></label>`)
      + group(sw('calm', '애니메이션 줄이기')),
  },
  widgets: {
    step: true, title: () => '위젯과 지역', sub: () => '바 양쪽에 놓을 정보와 날씨를 볼 곳을 고릅니다.',
    body: () => `<div class="group"><div class="lead">바에 놓을 위젯<span class="sub">GitHub 위젯은 설치한 뒤 설정 → 위젯에서 연결합니다.</span></div><div class="chips">${WIDGETS.map(([id, name]) => `<button data-widget="${id}" aria-pressed="${uses(id)}">${uses(id) ? icons.check : icons.plus}${name}</button>`).join('')}</div></div>`
      + group(place('weather', '날씨를 볼 동네'), ...(uses('world') ? [place('world', '세계 시각 도시')] : []), seg('temp_unit', '온도 단위', [['C', '°C'], ['F', '°F']]), sw('clock_24', '24시간제')),
  },
  run: {
    step: true, title: () => '실행과 업데이트', sub: () => '마지막입니다. 설치를 누르면 고른 설정으로 설치합니다.',
    body: () => group(sw('autostart', 'Windows를 시작할 때 실행', '', autostart), sw('auto_update', '새 버전 알림', '새 버전이 나오면 바에서 알려 줍니다. 누르면 받아서 설치합니다.'), sw('desktop', '바탕 화면에 바로 가기 만들기', '', desktop)),
  },
  work: { title: () => '설치하고 있습니다', sub: () => (info.installed ? '실행 중인 RenewDesk는 잠시 종료됩니다.' : '잠시만 기다려 주세요.'), body: () => progress(), foot: () => [] },
  done: {
    title: () => '설치했습니다', sub: () => `RenewDesk ${esc(result.version)} 버전을 쓸 수 있습니다.${result.missed ? ' 최신 버전은 받지 못해 이 파일에 든 버전을 설치했습니다.' : ''}`,
    body: () => LOGO + facts([...(s.replace_taskbar ? ['실행하면 Windows 작업 표시줄이 사라지고 바가 나타납니다.'] : []), '바 오른쪽 끝을 누르면 퀵패널과 설정이 열립니다.', ...(s.alt_space ? ['Alt+Space로 앱과 파일을 찾습니다.'] : [])]),
    foot: () => [['shut', '닫기'], ['launch', 'RenewDesk 실행', 1]],
  },
  failed: { title: () => '설치하지 못했습니다', sub: () => esc(problem), body: () => '', foot: () => [['back', '설정으로 돌아가기'], ['install', '다시 시도', 1]] },
  city: { title: () => (kind === 'world' ? '세계 시각 도시' : '날씨를 볼 동네'), sub: () => '', body: () => `<label class="start-find">${icons.search}<input type="text" spellcheck="false" autocomplete="off" maxlength="60" aria-label="도시 검색" placeholder="${kind === 'world' ? '도시 검색 (예: 도쿄)' : '도시나 동네 검색 (예: 역삼동)'}"></label><div class="results" role="listbox"></div>`, foot: () => [['leave', '취소']] },
};
const STEPS = Object.keys(PAGES).filter((id) => PAGES[id].step);
let at = 'welcome', problem = '', result = {}, phase = '', kind = 'weather';

const progress = () => {
  const list = [...(['wait', 'new'].includes(check) ? [['download', `최신 버전 받기${percent ? `<span class="dim num">${percent}%</span>` : ''}`]] : []), ['files', info.installed ? '파일 바꾸기' : '파일 설치'], ['settings', '설정 저장']], now = list.findIndex(([id]) => id === phase);
  return `<ol class="steps">${list.map(([id, name], i) => `<li data-id="${id}" class="${i < now ? 'done' : i === now ? 'now' : ''}"><i>${i < now ? icons.check : ''}</i>${name}</li>`).join('')}</ol>`;
};

/* ---------- 미리보기 ---------- */
const windowsAccent = () => info.accent ?? { color: [0, 120, 212], light: [96, 205, 255] };
const meter = (v) => `<span class="meter"><i style="width:${v}%"></i></span>`;
const SPARK = '<svg class="spark" viewBox="0 0 34 14"><polyline points="0,11 5,9 10,10 15,5 20,8 25,4 30,7 34,6"/></svg>';
/** 보기용 값. 실제 자료는 설치한 뒤에 나온다. */
const SAMPLE = {
  media: () => `${icons.music}<b>재생 중인 곡</b>`,
  system: () => [['CPU', 12], ['GPU', 8], ['RAM', 42], ['SSD', 3]].map(([name, v]) => `<span class="u-item"><span class="dim">${name}</span><b class="num">${v}%</b></span>`).join(''),
  memory: () => `${icons.memory}<b class="num">42%</b>${s.memory_bar ? meter(42) : ''}`,
  cpu: () => `${icons.cpu}<b class="num">12%</b>${s.cpu_graph ? SPARK : ''}`,
  ai: () => `${icons.claude}<b class="num">34%</b>${codexLogo('setup')}<b class="num">18%</b>`,
  github: () => `${icons.github}<b class="num">5</b><span class="days">${[.3, .6, 1, .2, .8, .5, 1].map((o) => `<i style="opacity:${o}"></i>`).join('')}</span>`,
  pulls: () => `${icons.github}<b>PR 2</b>`,
  world: () => { const { name, zone } = chosen('world', s); return `<span class="dim">${esc(name)}</span><b class="num">${timeAt(zone, s.clock_24)}</b>`; },
};
const today = () => new Intl.DateTimeFormat('ko-KR', { timeZone: 'Asia/Seoul', ...(s.clock_month && { month: 'long' }), day: 'numeric', ...(s.clock_weekday && { weekday: 'short' }) }).format(new Date());

function preview() {
  const { color, light } = accentOf(s.accent, windowsAccent()), top = s.position === 'top', tint = info.tint?.[top ? 'top' : 'bottom'];
  root.setProperty('--accent', `rgb(${color})`); root.setProperty('--accent-light', `rgb(${light})`); root.setProperty('--on-accent', textOn(color));
  root.setProperty('--glass', `${s.glass}%`);
  if (tint) root.setProperty('--tint', tint.join(' '));
  document.body.classList.toggle('glass', s.blur);
  document.body.classList.toggle('calm', calm());
  const moved = desk.classList.contains('top') !== top;
  glide(() => document.querySelectorAll('#dock .pill'), () => {
    for (const side of ['left', 'right']) morph($(`#dock .${side}`), s.widget_layout[side].map((id) => `<div class="pill widget" data-id="${id}">${SAMPLE[id]()}</div>`).join(''));
    $('#p-weather').hidden = !s.show_weather;
    morph($('#p-weather'), `${icons.sun}<b class="num">${s.temp_unit === 'F' ? '64°' : '18°'}</b>`);
    if (!$('#p-clock b')) $('#p-clock').innerHTML = '<span class="date"></span><b class="num"></b>';
    $('#p-clock .date').textContent = s.clock_date ? today() : '';
    digits($('#p-clock b'), timeAt('Asia/Seoul', s.clock_24));
    morph($('#p-apps'), `${s.own_start ? `<span class="own">${icons.windows}</span>` : icons.start}${icons.folder}${icons.globe}${icons.music}`);
    morph($('#p-status'), icons.wifi + icons.volume);
  });
  desk.classList.toggle('top', top);
  desk.classList.toggle('old', !s.replace_taskbar);
  const dock = $('#dock');
  dock.style.scale = Math.min(1, (desk.clientWidth - 24) / dock.offsetWidth);
  if (moved && !calm() && dock.animate) dock.animate([{ opacity: 0, translate: `-50% ${top ? '-44px' : '44px'}` }, {}], { duration: 460, easing: 'cubic-bezier(.3, 1.28, .45, 1)' });
}

/* ---------- 화면 ---------- */
function draw() {
  const p = PAGES[at];
  $('h1').textContent = p.title();
  $('#title .sub').innerHTML = p.sub(); $('#title .sub').hidden = !p.sub();
  if (at !== 'city') morph(page, p.body());
  else if (!page.querySelector('input')) page.innerHTML = p.body();
  const buttons = p.foot?.() ?? [['back', '이전'], at === STEPS.at(-1) ? ['install', '설치', 1] : ['next', '다음', 1]];
  morph(foot, buttons.map(([act, name, main]) => `<button data-act="${act}" class="${main ? 'primary' : ''}">${name}</button>`).join(''));
  $('#dots').hidden = !p.step;
  morph($('#dots'), STEPS.map((id) => `<i data-id="${id}" class="${id === at ? 'on' : ''}"></i>`).join(''));
  $('#shut').disabled = at === 'work';
}
function go(next, way = 1) {
  at = next;
  page.replaceChildren();
  page.scrollTop = 0;
  draw();
  rise($('#title'), 0, 0, 16 * way);
  stagger(page.children, (e, delay) => rise(e, delay + 30, 0, 22 * way));
  // 화면을 읽어 주는 프로그램이 새 단계의 제목부터 읽는다.
  $('h1').focus({ preventScroll: true });
}
const step = (n) => { const i = STEPS.indexOf(at) + n; go(i < 0 ? 'welcome' : STEPS[i], n); };

function set(key, value) {
  if (key === 'autostart') autostart = value;
  else if (key === 'desktop') desktop = value;
  else { s = { ...s, [key]: value }; preview(); }
  draw();
}
function toggleWidget(id) {
  const now = s.widget_layout, off = (list) => list.filter((w) => w !== id);
  if (uses(id)) return set('widget_layout', { left: off(now.left), right: off(now.right) });
  // 기본 자리가 없는 위젯은 적은 쪽에 놓는다.
  const side = ['left', 'right'].find((k) => LAYOUT[k].includes(id)) ?? (now.left.length < now.right.length ? 'left' : 'right');
  set('widget_layout', { ...now, [side]: side === 'left' ? [id, ...now.left] : [...now.right, id] });
}

/* ---------- 도시 ---------- */
let found = [], pick = 0, note = '', round = 0, waiting;
function drawCities() {
  const list = page.querySelector('.results'), now = chosen(kind, s), on = (p) => p.name === now.name && Math.abs(p.lat - now.lat) < .02;
  if (!list) return;
  morph(list, found.map((p, i) => `<button class="result ${i === pick ? 'on' : ''}" data-city="${i}" data-id="${i}" role="option" tabindex="-1" aria-selected="${i === pick}"><i class="${on(p) ? 'tint' : ''}">${on(p) ? icons.check : icons.pin}</i><span><b>${esc(p.name)}</b><span class="sub">${esc(p.region)}</span></span></button>`).join('') + (note ? `<p class="sub city-state" role="status">${note}</p>` : ''));
}
function search() {
  const q = page.querySelector('input')?.value.trim() ?? '', mine = ++round;
  clearTimeout(waiting);
  found = q ? near(q) : popular(kind); pick = 0; note = '';
  if (q && found.length < 4) {
    note = '더 찾는 중…';
    waiting = setTimeout(async () => {
      let more = [], failed = false;
      try { more = await far(q); } catch { failed = true; }
      if (mine !== round || at !== 'city') return;
      found = join(found, more);
      note = failed ? '인터넷에 연결할 수 없어 저장된 곳만 보여 줍니다.' : found.length ? '' : '찾는 곳이 없습니다. 다른 이름으로도 찾아보세요.';
      drawCities();
    }, 350);
  }
  drawCities();
}
function openCity(next) {
  kind = next;
  go('city');
  search();
  page.querySelector('input').focus();
  loadDongs().then(() => { if (at === 'city' && page.querySelector('input').value) search(); });
}
function choose(i) {
  const p = found[i];
  if (!p) return;
  const { name, region, lat, lon, zone } = p;
  s = { ...s, ...(kind === 'world' ? { world_zone: zone, world_city: { name, region, lat, lon, zone } } : { city: name, city_region: region, city_zone: zone, latitude: lat, longitude: lon, auto_city: false }) };
  preview();
  leaveCity();
}
const leaveCity = () => { round++; clearTimeout(waiting); go('widgets', -1); };

/* ---------- 설치 ---------- */
/** 바꾼 설정만 보낸다. 손대지 않은 값은 설치하는 순간 파일에 있는 것을 그대로 쓴다. */
const changes = () => {
  const out = Object.fromEntries(Object.entries(s).filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(before[k])));
  if (out.widget_layout) out.media_added = true;
  return out;
};
async function install() {
  phase = ['wait', 'new'].includes(check) ? 'download' : 'files'; percent = 0;
  go('work');
  try {
    await checking;
    if (blocked()) { go('welcome'); return; }
    result = await invoke('run_install', { values: changes(), autostart, desktop });
    go('done');
  } catch (e) { problem = String(e); go('failed'); }
}
const ACTS = {
  next: () => (at === 'welcome' ? go(STEPS[0]) : step(1)), back: () => (at === 'failed' ? go(STEPS.at(-1), -1) : step(-1)), leave: leaveCity, install, shut: () => me.close(),
  async launch() {
    try { await invoke('launch'); me.close(); } catch (e) { $('#title .sub').textContent = String(e); }
  },
};

/* ---------- 입력 ---------- */
addEventListener('click', (e) => {
  const t = e.target.closest('button'), d = t?.dataset;
  if (!t || !s || !t.isConnected) return;
  if (t.id === 'min') me.minimize();
  else if (t.id === 'shut') me.close();
  else if (d.set) set(d.set, t.getAttribute('aria-checked') !== 'true');
  else if (d.pick) { const cut = d.pick.indexOf(':'); set(d.pick.slice(0, cut), d.pick.slice(cut + 1)); }
  else if (d.widget) toggleWidget(d.widget);
  else if (d.city) choose(+d.city);
  else if (d.act?.startsWith('city:')) openCity(d.act.slice(5));
  else if (d.act) ACTS[d.act]();
});
page.addEventListener('input', (e) => {
  if (e.target.dataset.range) { s = { ...s, [e.target.dataset.range]: +e.target.value }; $('#glass-now').textContent = `${s.glass}%`; preview(); } else if (at === 'city') search();
});
addEventListener('keydown', (e) => {
  if (!s || (e.isComposing && e.key !== 'Enter')) return;
  if (at === 'city') {
    if (e.key === 'Escape') leaveCity();
    else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && found.length) {
      e.preventDefault();
      pick = (pick + (e.key === 'ArrowDown' ? 1 : -1) + found.length) % found.length;
      drawCities();
      page.querySelector('.result.on')?.scrollIntoView({ block: 'nearest' });
    // 마지막 한글 글자의 조합이 끝난 뒤의 값으로 고른다.
    } else if (e.key === 'Enter' && e.target.matches('input')) { e.preventDefault(); setTimeout(() => choose(pick)); }
    return;
  }
  const radio = e.target.closest?.('[role=radio]');
  if (radio && ['ArrowLeft', 'ArrowRight'].includes(e.key)) { const next = radio[e.key === 'ArrowLeft' ? 'previousElementSibling' : 'nextElementSibling']; next?.focus(); next?.click(); }
  // 단추에 초점이 없으면 Enter로 다음 단계로 간다.
  else if (e.key === 'Enter' && !e.target.closest?.('button, input')) foot.querySelector('.primary')?.click();
});
addEventListener('contextmenu', (e) => e.preventDefault());
reduced.addEventListener('change', () => { if (s) preview(); });

/* ---------- 시작 ---------- */
$('#min').innerHTML = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M5 12h14"/></svg>';
$('#shut').innerHTML = icons.close;
$('#old-bar').innerHTML = icons.windows + '<i></i>'.repeat(4);
listen('step', ({ payload }) => { phase = payload; if (at === 'work') draw(); });
listen('progress', ({ payload }) => { percent = payload; if (at === 'work') draw(); });
info = await invoke('start_info');
({ autostart, desktop } = info);
before = complete({ ...info.defaults, ...info.saved });
s = before;
if (info.wallpaper) desk.style.backgroundImage = `url(${info.wallpaper})`;
$('#trial').hidden = !info.test;
preview();
await document.fonts.ready;
preview();
document.body.classList.add('ready');
go('welcome');
checking = invoke('check_latest').then((r) => { Object.assign(info, r); check = r.latest ? 'new' : 'same'; }, () => { check = 'offline'; }).then(() => { if (at === 'welcome') draw(); });
setInterval(() => { digits($('#p-clock b'), timeAt('Asia/Seoul', s.clock_24)); if (uses('world')) preview(); }, 5000);
