// GitHub 위젯 둘(기여, PR·저장소)의 알약과 누르면 뜨는 카드. 자료는 GitHub CLI가 받아 온 것만 보여 준다.
import { icons } from './icons.js';
import { morph } from './motion.js';
import { ago } from './notices.js';
import { popover } from './popover.js';

const { invoke } = window.__TAURI__.core;
const $ = (s) => document.querySelector(s);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const n = (v) => v.toLocaleString('ko-KR');
let data = null, hooks;

/** changed: 카드 자리가 바뀜, top: 바가 위에 있는지. */
export const setup = (h) => { hooks = h; };

/* ---------- 기여 ---------- */
/** 이어진 날 수. 오늘 아직 기여하지 않았으면 어제까지 센다. */
export function streaks(days) {
  let longest = 0, run = 0, before = 0;
  for (const d of days) { before = run; run = d ? run + 1 : 0; longest = Math.max(longest, run); }
  return { now: run || before, longest };
}

const DAY = 86400e3;
const dayName = new Intl.DateTimeFormat('ko-KR', { timeZone: 'UTC', month: 'long', day: 'numeric', weekday: 'short' });

function drawActivity() {
  if (!data) return;
  const first = Date.parse(data.first), { now, longest } = streaks(data.days);
  const cells = data.days.map((v, i) => `<i class="l${data.levels[i]}"${i ? '' : ` style="grid-row:${new Date(first).getUTCDay() + 1}"`} title="${dayName.format(first + i * DAY)} · ${v}회"></i>`).join('');
  const tiles = [[n(data.total), '최근 1년'], [n(data.days.at(-1)), '오늘'], [`${n(now)}일`, '연속'], [`${n(longest)}일`, '최장 연속'], [n(Math.max(...data.days)), '하루 최다']];
  morph(activity.root, `<header>GitHub 기여</header><div class="heat" role="img" aria-label="최근 1년 기여 ${data.total}회">${cells}</div>
    <div class="stats">${tiles.map(([v, name]) => `<div><b class="num">${v}</b><span class="sub">${name}</span></div>`).join('')}</div>${foot(data.url, '프로필 열기')}`);
}

/* ---------- PR·저장소 ---------- */
const STATE = { pass: '검사 통과', run: '검사 진행 중', fail: '검사 실패', none: '검사 없음' };
const when = (s) => (s ? ago(s * 1000) : '');
const short = (repo) => repo.split('/').at(-1);

const repoRow = (r) => `<button class="gh-row" data-href="${esc(r.url)}"><span class="gh-line"><b>${esc(r.name)}</b><span class="sub star">${icons.star}${n(r.stars)}</span><span class="sub">PR ${n(r.pulls)}</span></span>
  <span class="gh-line sub"><i class="dot ${r.state}"></i><span class="gh-name">${STATE[r.state]}${r.check ? ` · ${esc(r.check)}` : ''}</span><span>${when(r.pushed)}</span></span></button>`;
const pullRow = (p) => `<button class="gh-row pull" data-href="${esc(p.url)}"><span class="gh-text"><b>${esc(p.title)}</b><span class="sub">${esc(p.repo)} #${p.number}${p.draft ? ' · 초안' : ''}</span></span><span class="sub">${when(p.updated)}</span></button>`;
const group = (title, rows, none) => `<section><h2>${title}</h2>${rows.join('') || `<p class="sub">${none}</p>`}</section>`;
const foot = (url, label) => `<div class="gh-foot"><button class="gh-open" data-href="${esc(url)}">${label}</button><span class="sub">${esc(data.login)} · ${when(data.at)} 갱신</span></div>`;

function drawPulls() {
  if (!data) return;
  const { review, mine, repos } = data, failed = repos.filter((r) => r.state === 'fail').map((r) => short(r.name));
  const big = [[review.count, '리뷰 대기'], [mine.count, '열린 내 PR'], [data.stars, '받은 별']];
  morph(pulls.root, `<header>GitHub</header><div class="gh-big">${big.map(([v, name]) => `<div><b class="num">${n(v)}</b><span class="sub">${name}</span></div>`).join('')}</div>
    ${failed.length ? `<p class="gh-fail">${esc(failed.join(', '))} 검사 실패</p>` : ''}
    ${group('최근 저장소', repos.map(repoRow), '저장소가 없습니다.')}${group('내 리뷰를 기다리는 PR', review.items.map(pullRow), '기다리는 리뷰가 없습니다.')}${group('내가 연 PR', mine.items.map(pullRow), '열린 PR이 없습니다.')}
    ${foot('https://github.com', 'GitHub 열기')}`);
}

/* ---------- 알약과 카드 ---------- */
export const activity = popover($('#gh-activity'), drawActivity, 'header, .heat, .stats > div, .gh-foot', () => hooks);
export const pulls = popover($('#gh-pulls'), drawPulls, 'header, .gh-big, .gh-fail, section, .gh-foot', () => hooks);

/** 자료가 바뀌면 열린 카드도 다시 그린다. */
export function receive(next) {
  data = next ?? null;
  for (const [card, draw] of [[activity, drawActivity], [pulls, drawPulls]]) if (card.opened()) { if (data) draw(); else card.close(); }
}

export function activityPill(week) {
  if (!data) return null;
  const days = data.days.slice(-7), top = Math.max(...days, 1);
  const cells = days.map((v) => `<i style="opacity:${v ? (.4 + .6 * (v / top)).toFixed(2) : .16}"></i>`).join('');
  return [`${icons.github}<b>오늘 ${days.at(-1)}</b>${week ? `<span class="days">${cells}</span>` : ''}`, `최근 7일 기여 ${days.reduce((a, b) => a + b, 0)}회, 눌러서 자세히 보기`];
}

export function pullsPill() {
  if (!data) return null;
  const dots = data.repos.filter((r) => r.state !== 'none').map((r) => `<i class="dot ${r.state}"></i>`).join('');
  return [`${icons.github}<b>리뷰 ${n(data.review.count)}</b><span class="dim">내 PR ${n(data.mine.count)}</span>${dots ? `<span class="dots">${dots}</span>` : ''}`, '눌러서 GitHub 저장소와 PR 보기'];
}

export function toggle(card, anchor) {
  if (!card.opened() && data && Date.now() / 1000 - data.at > 60) invoke('act', { name: 'github' }).catch(() => {});
  card.toggle(anchor);
}

for (const card of [activity, pulls]) card.root.addEventListener('click', (e) => {
  const link = e.target.closest('[data-href]');
  if (link) { card.close(); invoke('open_result', { kind: 'url', value: link.dataset.href }); }
});
