// 바 위에 작게 뜨는 위젯 편집 카드. 끌어서 순서와 자리를 바꾸고, 빼거나 다시 넣는다. 바뀔 때마다 바로 저장한다.
import { icons } from './icons.js';
import { pop, rise, stagger } from './motion.js';
import { LAYOUT, unused, nameOf, empty } from './widgets.js';

const root = document.querySelector('#editor');
const $ = (s) => root.querySelector(s);
let opened = false, hooks, drag = null, closing;

export const setup = (h) => { hooks = h; };

const ICONS = { media: 'music', system: 'cpu', memory: 'memory', cpu: 'cpu', ai: 'claude', github: 'github', pulls: 'github', world: 'clock', chzzk: 'chzzk' };
const zone = (id, title, empty) => `<div class="zone ${id}"><h2>${title}</h2><div class="slots" data-zone="${id}" data-empty="${empty}"></div></div>`;

function card(id) {
  const e = document.createElement('div');
  e.className = 'wcard';
  e.dataset.widget = id;
  e.innerHTML = `${icons[ICONS[id]]}<span>${nameOf(id)}</span><button></button>`;
  if (empty(id)) { e.classList.add('empty'); e.title = `표시할 자료가 없어 지금은 바에 보이지 않습니다.${['github', 'pulls', 'ai'].includes(id) ? ' 설정 → 위젯에서 연결 상태를 확인해 주세요.' : ''}`; }
  return e;
}

function label(e) {
  const spare = !!e.closest('.shelf'), button = e.querySelector('button');
  if (button.dataset.spare !== `${spare}`) { button.innerHTML = spare ? icons.plus : icons.close; button.dataset.spare = spare; pop(button.firstElementChild); }
  button.title = `${nameOf(e.dataset.widget)} ${spare ? '추가' : '삭제'}`;
}

/** 자리를 바꾸는 동안 나머지 카드가 미끄러지듯 따라오게 한다. */
function shift(change) {
  // 카드 높이도 함께 변하므로 카드의 왼쪽 위를 기준으로 잰다.
  const spot = (e) => { const r = e.getBoundingClientRect(), o = root.getBoundingClientRect(); return { x: r.x - o.x, y: r.y - o.y }; };
  const cards = [...root.querySelectorAll('.wcard')], before = cards.map(spot), tall = root.offsetHeight;
  change();
  cards.forEach(label);
  if (hooks.calm()) return;
  for (const e of [root, ...cards]) e.getAnimations().filter((a) => !(a instanceof CSSTransition)).forEach((a) => a.cancel());
  if (root.offsetHeight !== tall) { root.animate([{ height: `${tall}px` }, { height: `${root.offsetHeight}px` }], { duration: 240, easing: 'cubic-bezier(.2, .9, .3, 1)' }); hooks.changed(); }
  cards.forEach((e, i) => {
    const now = spot(e), x = before[i].x - now.x, y = before[i].y - now.y;
    if (x || y) e.animate([{ translate: `${x}px ${y}px` }, { translate: '0 0' }], { duration: 240, easing: 'cubic-bezier(.2, .9, .3, 1)' });
  });
}

const read = (side) => [...root.querySelectorAll(`[data-zone=${side}] .wcard`)].map((e) => e.dataset.widget);
const commit = () => hooks.save({ left: read('left'), right: read('right') });

function fill(layout) {
  const lists = { ...layout, shelf: unused(layout) };
  for (const [side, ids] of Object.entries(lists)) $(`[data-zone=${side}]`).append(...ids.map((id) => $(`[data-widget=${id}]`) ?? card(id)));
}

export function open() {
  if (opened) return;
  opened = true;
  clearTimeout(closing);
  root.innerHTML = `<header><b>위젯 편집</b><button data-do="default">기본 배치로</button><button class="primary" data-do="close">완료</button></header>
    ${zone('left', '왼쪽', '여기로 끌어 놓으세요')}${zone('right', '오른쪽', '여기로 끌어 놓으세요')}${zone('shelf', '추가할 수 있는 위젯', '모든 위젯을 쓰고 있습니다')}`;
  fill(hooks.layout());
  root.querySelectorAll('.wcard').forEach(label);
  root.hidden = false;
  root.offsetWidth;
  root.classList.add('open');
  stagger(root.querySelectorAll('header, .zone'), rise, 40);
  stagger(root.querySelectorAll('.wcard'), (e, delay) => pop(e, 80 + delay));
  hooks.changed();
}

export function close() {
  if (!opened) return;
  opened = false;
  drop();
  root.classList.remove('open');
  hooks.changed();
  closing = setTimeout(() => { root.hidden = true; hooks.changed(); }, 200);
}

/* ---------- 누르기 ---------- */
root.addEventListener('click', (e) => {
  const name = e.target.closest('[data-do]')?.dataset.do, item = e.target.closest('.wcard > button')?.parentElement;
  if (name === 'close') close();
  else if (name === 'default') { shift(() => fill(LAYOUT)); commit(); }
  else if (item) {
    // 다시 넣을 때는 위젯이 적은 쪽 끝에 붙인다.
    const to = !item.closest('.shelf') ? 'shelf' : read('left').length < read('right').length ? 'left' : 'right';
    shift(() => $(`[data-zone=${to}]`).append(item));
    commit();
  }
});

/* ---------- 끌기 ---------- */
root.addEventListener('pointerdown', (e) => {
  const item = e.target.closest('.wcard');
  if (!item || e.button || e.target.closest('button')) return;
  root.setPointerCapture(e.pointerId);
  drag = { item, x: e.clientX, y: e.clientY, ghost: null };
});

root.addEventListener('pointermove', (e) => {
  if (!drag) return;
  const { item } = drag;
  if (!drag.ghost) {
    if (Math.hypot(e.clientX - drag.x, e.clientY - drag.y) < 5) return;
    const r = item.getBoundingClientRect();
    drag.dx = drag.x - r.x; drag.dy = drag.y - r.y;
    drag.ghost = item.cloneNode(true);
    drag.ghost.classList.add('ghost');
    delete drag.ghost.dataset.widget;
    document.body.append(drag.ghost);
    item.classList.add('lifted');
  }
  drag.ghost.style.translate = `${e.clientX - drag.dx}px ${e.clientY - drag.dy}px`;
  const over = [...root.querySelectorAll('.zone')].find((z) => {
    const r = z.getBoundingClientRect();
    return e.clientX >= r.left && e.clientX < r.right && e.clientY >= r.top && e.clientY < r.bottom;
  });
  root.querySelectorAll('.zone').forEach((z) => z.classList.toggle('over', z === over));
  if (!over) return;
  const slots = over.querySelector('.slots'), others = [...slots.children].filter((c) => c !== item);
  // 미끄러지는 중인 위치가 아니라 놓일 자리(offset)로 견줘야 앞뒤로 흔들리지 않는다.
  const box = root.getBoundingClientRect(), x = e.clientX - box.x, y = e.clientY - box.y;
  const next = others.find((c) => y < c.offsetTop || (y < c.offsetTop + c.offsetHeight + 6 && x < c.offsetLeft + c.offsetWidth / 2)) ?? null;
  const now = item.parentElement === slots ? others.find((c) => item.compareDocumentPosition(c) & Node.DOCUMENT_POSITION_FOLLOWING) ?? null : undefined;
  if (next !== now) shift(() => slots.insertBefore(item, next));
});

function drop() {
  if (!drag) return;
  const moved = !!drag.ghost, { ghost, item } = drag;
  // 손을 놓으면 놓일 자리로 날아가 앉는다.
  const land = () => { ghost?.remove(); item.classList.remove('lifted'); };
  if (moved && opened && !hooks.calm()) {
    const o = root.getBoundingClientRect();
    ghost.animate({ translate: `${o.x + item.offsetLeft}px ${o.y + item.offsetTop}px`, scale: 1 }, { duration: 200, easing: 'cubic-bezier(.2, .9, .3, 1)', fill: 'forwards' }).onfinish = land;
  } else land();
  root.querySelectorAll('.over').forEach((z) => z.classList.remove('over'));
  drag = null;
  if (moved) commit();
}
root.addEventListener('pointerup', drop);
root.addEventListener('pointercancel', drop);
