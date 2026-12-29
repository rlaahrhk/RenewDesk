// 움직임 도구. 바뀐 부분만 고쳐 CSS 전환이 살아 있게 하고, 나타나고 옮겨 가는 모습을 그린다.
/** 튀는 정도(0~1). style.css의 --spring과 맞춘다. */
export const lively = () => hooks.lively?.() ?? 1;
const spring = () => `cubic-bezier(.3, ${1 + .28 * lively()}, .45, 1)`;
const SMOOTH = 'cubic-bezier(.2, .9, .3, 1)';
// style.css의 --text와 맞춘다. 옛 글자가 거의 사라졌을 때 새 글자가 나타나기 시작한다.
const TEXT = 300, WAIT = 250, EASE = 'ease-in-out';
let hooks = { calm: () => true, follow() {} };
/** calm: 움직임을 줄일지, lively: 튀는 정도, together: 차례 없이 한꺼번에 나타낼지, follow(ms): 알약이 움직이는 동안 블러가 따라오게 한다. */
export const setup = (h) => { hooks = h; };

export const still = () => hooks.calm() || document.hidden || !document.body.classList.contains('ready');
export function play(e, frames, duration, easing = SMOOTH, more) {
  if (still() || !e?.animate) return null;
  if (e.matches('.pill, .card')) hooks.follow(duration + (more?.delay ?? 0));
  return e.animate(frames, { duration, easing, fill: 'backwards', ...more });
}

export const pop = (e, delay = 0) => play(e, [{ opacity: 0, scale: .9 - .5 * lively() }, { opacity: 1, scale: 1 }], 340, spring(), { delay });
export const rise = (e, delay = 0, y = 10, x = 0) => play(e, [{ opacity: 0, translate: `${x}px ${y}px` }, { opacity: 1, translate: '0px 0px' }], 320, SMOOTH, { delay });
/** 차례로 나타난다. 뒤쪽이 늦지 않게 간격은 여덟 번째에서 멈춘다. */
export const stagger = (list, show = rise, gap = 26) => [...list].forEach((e, i) => show(e, hooks.together?.() ? 0 : Math.min(i, 8) * gap));
export const bounce = (e) => lively() && play(e, [{ translate: '0 0', easing: 'ease-out' }, { translate: `0 ${-9 * lively()}px`, offset: .3, easing: 'ease-in' }, { translate: '0 0', offset: .6, easing: 'ease-out' }, { translate: `0 ${-3 * lively()}px`, offset: .78, easing: 'ease-in' }, { translate: '0 0' }], 620, 'linear');
export const fade = (e) => play(e, [{ opacity: 0 }, { opacity: 1 }], 220);
export const grow = (e, delay = 0) => play(e, [{ width: 0 }, {}], 620, spring(), { delay });
/** 바뀐 글자를 흐린 상태에서 나타나게 한다. 글자가 바뀌는 곳은 모두 이 속도로 흐려졌다 나타난다. */
export const swap = (e) => play(e, [{ opacity: 0 }, { opacity: 1 }], TEXT, EASE);
export function say(e, text) {
  if (e.textContent === text) return;
  e.textContent = text;
  swap(e);
}

/** 시각의 숫자는 바뀐 자리만 위로 굴러 올라간다. 옛 숫자는 위로 나가고 새 숫자가 아래에서 들어온다. */
export function digits(e, text) {
  const old = e.dataset.text;
  if (old === text) return;
  e.dataset.text = text;
  if (still() || !old || !/\d/.test(text) || !/\d/.test(old)) {
    e.replaceChildren(...[...text].map(digit));
    if (old) swap(e);
    return;
  }
  // 9:59 → 10:00처럼 길이가 달라지면 앞의 "오전"은 앞에서, 나머지는 뒤에서부터 맞춘다.
  const was = [...e.children], more = text.length - old.length;
  let same = 0;
  while (same < Math.min(text.length, old.length) && text[same] === old[same]) same++;
  const next = [...text].map((c, i) => {
    const at = i < same ? i : i - more, before = at >= Math.min(i, same) ? old[at] : undefined;
    if (before === c) return was[at];
    const cell = digit(c), moving = cell.firstChild;
    if (before) moving.append(Object.assign(document.createElement('i'), { className: 'gone', textContent: before }));
    moving.animate([{ translate: '0 100%' }, { translate: '0 0' }], { duration: 420, easing: spring() }).onfinish = () => moving.querySelector('.gone')?.remove();
    return cell;
  });
  if (more) e.replaceChildren(...next);
  else next.forEach((cell, i) => { if (cell !== was[i]) was[i].replaceWith(cell); });
}
function digit(c) {
  const e = document.createElement('span');
  e.className = 'digit';
  e.append(Object.assign(document.createElement('i'), { textContent: c }));
  return e;
}
/** 글 한 줄을 시계 숫자처럼 위로 밀어내고 다음 줄을 아래에서 올린다. 줄마다 새 요소라 옆으로 흐르던 자리가 남지 않는다. */
export function turn(e, text) {
  const old = e.querySelector('.roll-line:not(.gone)'), had = e.dataset.now;
  if (old && had === text) return;
  e.dataset.now = text;
  const next = Object.assign(document.createElement('span'), { className: 'roll-line' });
  next.append(Object.assign(document.createElement('span'), { textContent: text }));
  if (still() || !old) { e.replaceChildren(next); return; }
  e.querySelectorAll('.gone').forEach((g) => g.remove());
  // 나가는 줄은 흐르던 자리에서 그대로 올라간다.
  const line = old.firstChild, at = getComputedStyle(line).translate;
  line.getAnimations().forEach((a) => a.cancel());
  line.style.translate = at;
  old.classList.add('gone');
  e.append(next);
  old.animate([{ translate: '0 0' }, { translate: '0 -100%' }], { duration: 420, easing: spring(), fill: 'forwards' }).onfinish = () => old.remove();
  next.animate([{ translate: '0 100%' }, { translate: '0 0' }], { duration: 420, easing: spring() });
}
/** data-roll에 적힌 시각은 숫자로, data-line에 적힌 글은 한 줄로 채운다. */
const fillRolls = (n) => {
  for (const e of [n, ...n.querySelectorAll('[data-roll], [data-line]')]) {
    if (e.dataset.roll != null) digits(e, e.dataset.roll);
    if (e.dataset.line != null) turn(e, e.dataset.line);
  }
};

/* ---------- 바뀐 부분만 고치기 ---------- */
const NAMES = ['act', 'set', 'view', 'pick', 'at', 'tray', 'slider', 'range', 'dev', 'id'];
function keyOf(n) {
  if (n.nodeType !== 1) return '#';
  const kind = [...n.classList].find((c) => c !== 'on' && c !== 'now') ?? '';
  // 같은 기기의 아이콘 단추는 할 일(dev)이 연결에서 끊기로 바뀌어도 같은 요소로 본다.
  return [n.tagName, kind, ...NAMES.map((k) => (kind === 'link' && k === 'dev' ? '' : n.dataset[k] ?? ''))].join('|');
}

function patch(old, next) {
  if (old.nodeType !== 1) {
    if (old.data === next.data) return;
    old.data = next.data;
    // 자주 바뀌는 숫자는 깜박이지 않게 그대로 바꾼다.
    if (next.data.trim() && !old.parentElement.closest('.num')) swap(old.parentElement);
    return;
  }
  if (next.dataset.roll != null) { digits(old, next.dataset.roll); return; }
  if (next.dataset.line != null) {
    // 긴 제목 표시(long)는 media.js가 재서 붙이므로 같은 글이면 남긴다.
    const long = old.classList.contains('long') && old.dataset.line === next.dataset.line;
    old.className = next.className;
    old.classList.toggle('long', long);
    old.dataset.line = next.dataset.line;
    turn(old, next.dataset.line);
    return;
  }
  if (old.matches('svg:not(.ring, .spark)')) {
    if (old.outerHTML !== next.outerHTML) { old.replaceWith(next); pop(next); }
    return;
  }
  if (old.tagName === 'IMG' && old.getAttribute('src') !== next.getAttribute('src')) pop(old);
  // 알약과 카드에 적어 둔 커서의 빛 자리는 다시 그려도 남긴다.
  const lit = old.matches('.pill, .card');
  for (const { name } of [...old.attributes]) if (!next.hasAttribute(name) && !(lit && name === 'style')) old.removeAttribute(name);
  for (const { name, value } of next.attributes) if (old.getAttribute(name) !== value) old.setAttribute(name, value);
  if (old.tagName === 'INPUT') { if (old !== document.activeElement && next.hasAttribute('value')) old.value = next.value; return; }
  merge(old, next);
}

function merge(old, next) {
  let at = old.firstChild;
  for (const n of [...next.childNodes]) {
    let hit = at;
    while (hit && keyOf(hit) !== keyOf(n)) hit = hit.nextSibling;
    if (!hit) {
      old.insertBefore(n, at);
      if (n.nodeType === 1) fillRolls(n);
      if (n.nodeType === 1) (n.matches('svg, img') ? pop : rise)(n);
      continue;
    }
    while (at !== hit) { const skip = at; at = at.nextSibling; skip.remove(); }
    at = hit.nextSibling;
    patch(hit, n);
  }
  while (at) { const rest = at; at = at.nextSibling; rest.remove(); }
}

/** innerHTML을 바꾸는 대신, 있던 요소를 살려 두고 달라진 곳만 고친다. */
export function morph(e, html) {
  const t = document.createElement('template');
  t.innerHTML = html;
  merge(e, t.content);
}

/* ---------- 자리와 크기 ---------- */
const running = new WeakMap();
function replay(e, frames, duration) {
  const a = play(e, frames, duration);
  if (a) running.set(e, a);
}
const settle = (e) => { running.get(e)?.cancel(); running.delete(e); };

/** 내용이 바뀌어 너비가 달라지면 부드럽게 늘리고 줄인다. */
export function fit(e, change) {
  if (still() || !e.offsetWidth) { change(); return; }
  // 커서가 올라가 커져 있을 수 있으므로 배율이 빠진 너비를 잰다.
  const before = e.offsetWidth;
  change();
  settle(e);
  const now = e.offsetWidth;
  if (now && Math.abs(now - before) > 1) replay(e, [{ width: `${before}px`, overflow: 'clip' }, { width: `${now}px`, overflow: 'clip' }], 320);
}

/** 요소를 넣고 빼거나 순서를 바꿀 때, 남은 것은 미끄러지고 새것은 톡 나타나게 한다. */
export function glide(list, change, base) {
  if (still()) { change(); return; }
  // base가 있으면 그 왼쪽 위를 기준으로 재서, 바깥이 함께 움직여도 두 번 더해지지 않는다.
  const spot = (e) => { const r = e.getBoundingClientRect(), o = base?.getBoundingClientRect(); return { x: r.x - (o?.x ?? 0), y: r.y - (o?.y ?? 0) }; };
  const before = new Map([...list()].filter((e) => e.offsetWidth).map((e) => [e, spot(e)]));
  change();
  const now = [...list()].filter((e) => e.offsetWidth);
  now.forEach(settle);
  const rects = now.map(spot);
  now.forEach((e, i) => {
    const from = before.get(e);
    if (!from) { pop(e); return; }
    const x = from.x - rects[i].x, y = from.y - rects[i].y;
    if (Math.abs(x) > .5 || Math.abs(y) > .5) replay(e, [{ translate: `${x}px ${y}px` }, { translate: '0px 0px' }], 340);
  });
}

/** 앱 아이콘이 제자리에서 줄어들며 사라진다. */
export function leave(e) {
  if (still() || !e.offsetWidth) { e.remove(); return; }
  Object.assign(e.style, { left: `${e.offsetLeft}px`, position: 'absolute', pointerEvents: 'none' });
  delete e.dataset.app;
  e.parentElement.append(e);
  e.animate([{ opacity: 1, scale: 1 }, { opacity: 0, scale: .3 }], { duration: 200, easing: 'ease-in', fill: 'forwards' }).onfinish = () => e.remove();
}

/** 묶음 단추에서 고른 자리 표시가 예전 자리에서 미끄러져 온다. */
export function slide(from, to) {
  if (still() || !from || !to || from === to) return;
  to.animate([{ translate: `${from.offsetLeft - to.offsetLeft}px`, width: `${from.offsetWidth}px` }, { translate: '0px', width: `${to.offsetWidth}px` }], { duration: 340, easing: spring(), pseudoElement: '::before' });
}
