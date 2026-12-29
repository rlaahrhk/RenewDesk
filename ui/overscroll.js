// 휠로 굴리던 목록이 맨 위나 맨 아래에 닿으면 내용이 살짝 밀려났다가 튕겨 돌아온다. 넘치는 목록이면 어디든 저절로 적용된다.
import { lively, still } from './motion.js';

const MOST = 56; // 아무리 굴려도 이보다 멀리 밀리지 않는다(px).
const STIFF = 230, DAMP = 17; // 용수철의 세기와 잦아드는 정도
const moving = new Map(); // 목록 → { x: 밀린 거리, v: 속도, last: 지난 프레임 }
const wheels = new WeakMap(); // 목록 → { goal: 휠이 데려갈 자리, spill: 끝을 넘은 만큼, at }

const scrolls = (e) => e.scrollHeight > e.clientHeight + 1 && ['auto', 'scroll'].includes(getComputedStyle(e).overflowY);
function scroller(e) {
  while (e && e !== document.body && !scrolls(e)) e = e.parentElement;
  return e && e !== document.body ? e : null;
}

/** 목록 상자는 두고 안의 내용만 옮긴다. */
function shift(box, y) {
  for (const e of box.children) {
    if (y) e.style.transform = `translateY(${y.toFixed(2)}px)`;
    else { e.style.transform = ''; if (!e.getAttribute('style')) e.removeAttribute('style'); }
  }
}
function step(now) {
  for (const [box, s] of moving) {
    let left = Math.min((now - s.last) / 1000, .05);
    s.last = now;
    // 화면 주사율이 낮아도 똑같이 튀도록 잘게 나눠 계산한다.
    for (; left > 0; left -= .004) { const t = Math.min(left, .004); s.v += (-STIFF * s.x - DAMP * s.v) * t; s.x += s.v * t; }
    const done = !box.isConnected || (Math.abs(s.x) < .2 && Math.abs(s.v) < 4);
    shift(box, done ? 0 : s.x);
    if (done) moving.delete(box);
  }
  if (moving.size) requestAnimationFrame(step);
}
function push(box, spill) {
  if (!moving.size) requestAnimationFrame(step);
  const now = performance.now(), s = moving.get(box) ?? { x: 0, v: 0, last: now };
  moving.set(box, s);
  // 많이 밀렸을수록 덜 밀린다.
  const room = Math.max(0, 1 - Math.abs(s.x) / MOST);
  s.v = Math.max(-900, Math.min(900, s.v - Math.sign(spill) * Math.min(Math.abs(spill), 120) * 5.5 * room));
}

const end = (box) => box.scrollHeight - box.clientHeight;
/** 부드럽게 굴러가 끝에 닿은 순간에 민다. */
function arrive(box) {
  const w = wheels.get(box);
  if (!w?.spill) return;
  if (performance.now() - w.at > 700) { w.spill = 0; return; }
  if (w.spill < 0 ? box.scrollTop > 1 : box.scrollTop < end(box) - 1) return;
  const { spill } = w;
  w.spill = 0;
  push(box, spill);
}

addEventListener('wheel', (e) => {
  if (e.ctrlKey || e.shiftKey || !e.deltaY || still() || !lively()) return;
  const box = scroller(e.target);
  if (!box) return;
  const now = performance.now(), w = wheels.get(box) ?? { spill: 0, at: 0, goal: 0 };
  wheels.set(box, w);
  // 잇따라 굴리면 아직 굴러가는 중이므로, 지금 자리가 아니라 가려던 자리에 더한다.
  const goal = (now - w.at < 200 ? w.goal : box.scrollTop) + e.deltaY, limit = end(box);
  w.at = now;
  w.goal = Math.max(0, Math.min(limit, goal));
  w.spill = goal === w.goal ? 0 : (Math.sign(w.spill) === Math.sign(goal - w.goal) ? w.spill : 0) + goal - w.goal;
  arrive(box);
}, { passive: true });
addEventListener('scroll', (e) => { if (e.target instanceof Element) arrive(e.target); }, { capture: true, passive: true });
