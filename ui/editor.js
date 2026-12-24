// 위젯 편집 화면. 끌어서 순서와 자리를 바꾸고, 빼거나 다시 넣는다. 바뀔 때마다 바로 저장한다.
import { icons } from './icons.js';
import { LAYOUT, unused, nameOf, content } from './widgets.js';

const { invoke } = window.__TAURI__.core;
const root = document.querySelector('#editor');
const $ = (s) => root.querySelector(s);
let opened = false, hooks, drag = null, closing;

export const setup = (h) => { hooks = h; };

const zone = (id, title, empty) => `<div class="zone ${id}"><h2>${title}</h2><div class="slots" data-zone="${id}" data-empty="${empty}"></div></div>`;

function card(id) {
  const e = document.createElement('div');
  e.className = 'wcard';
  e.dataset.widget = id;
  e.innerHTML = `<div class="widget"></div><span>${nameOf(id)}</span><button></button>`;
  return e;
}

/** 카드의 실시간 내용을 맞춘다. 자료가 없는 위젯은 바에서도 보이지 않으므로 알려 준다. */
export function refresh() {
  if (!opened) return;
  for (const e of root.querySelectorAll('.wcard')) {
    const html = content(e.dataset.widget) ?? '<span class="empty">표시할 자료 없음</span>', box = e.firstChild;
    if (box.dataset.html !== html) box.innerHTML = box.dataset.html = html;
  }
}

function label(e) {
  const spare = !!e.closest('.shelf'), button = e.querySelector('button');
  button.innerHTML = spare ? icons.plus : icons.close;
  button.title = `${nameOf(e.dataset.widget)} ${spare ? '추가' : '삭제'}`;
}

/** 자리를 바꾸는 동안 나머지 카드가 미끄러지듯 따라오게 한다. */
function shift(change) {
  const cards = [...root.querySelectorAll('.wcard')], before = cards.map((e) => e.getBoundingClientRect());
  change();
  cards.forEach(label);
  if (hooks.calm()) return;
  cards.forEach((e, i) => {
    const now = e.getBoundingClientRect(), x = before[i].x - now.x, y = before[i].y - now.y;
    if (x || y) e.animate([{ translate: `${x}px ${y}px` }, { translate: '0 0' }], { duration: 240, easing: 'cubic-bezier(.2, .9, .3, 1)' });
  });
}

const read = (side) => [...root.querySelectorAll(`[data-zone=${side}] .wcard`)].map((e) => e.dataset.widget);
const commit = () => hooks.save({ left: read('left'), right: read('right') });

function fill(layout) {
  const lists = { ...layout, shelf: unused(layout) };
  for (const [side, ids] of Object.entries(lists)) $(`[data-zone=${side}]`).append(...ids.map((id) => $(`[data-widget=${id}]`) ?? card(id)));
}

export async function open() {
  if (opened) return;
  opened = true;
  clearTimeout(closing);
  root.innerHTML = `<h1>위젯 편집</h1><p>끌어서 순서와 자리를 바꾸세요. 바뀐 내용은 바로 저장됩니다.</p>
    <div class="zones">${zone('left', '왼쪽', '여기로 끌어 놓으세요')}<div class="middle">날씨<br>시계<br>앱 목록</div>${zone('right', '오른쪽', '여기로 끌어 놓으세요')}
    ${zone('shelf', '추가할 수 있는 위젯', '모든 위젯을 쓰고 있습니다')}</div>
    <div class="done"><button data-do="default">기본 배치로</button><button class="primary" data-do="close">완료</button></div>`;
  fill(hooks.layout());
  root.querySelectorAll('.wcard').forEach(label);
  refresh();
  await invoke('set_editing', { on: true });
  if (!opened) return;
  root.hidden = false;
  document.documentElement.classList.add('editing');
  root.offsetWidth;
  root.classList.add('open');
  hooks.changed();
}

export function close() {
  if (!opened) return;
  opened = false;
  drop();
  root.classList.remove('open');
  hooks.changed();
  closing = setTimeout(() => {
    root.hidden = true;
    document.documentElement.classList.remove('editing');
    hooks.changed();
    invoke('set_editing', { on: false });
  }, 230);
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
  const box = slots.getBoundingClientRect(), x = e.clientX - box.x + slots.offsetLeft, y = e.clientY - box.y + slots.offsetTop;
  const next = others.find((c) => y < c.offsetTop || (y < c.offsetTop + c.offsetHeight + 14 && x < c.offsetLeft + c.offsetWidth / 2)) ?? null;
  const now = item.parentElement === slots ? others.find((c) => item.compareDocumentPosition(c) & Node.DOCUMENT_POSITION_FOLLOWING) ?? null : undefined;
  if (next !== now) shift(() => slots.insertBefore(item, next));
});

function drop() {
  if (!drag) return;
  const moved = !!drag.ghost;
  drag.ghost?.remove();
  drag.item.classList.remove('lifted');
  root.querySelectorAll('.over').forEach((z) => z.classList.remove('over'));
  drag = null;
  if (moved) commit();
}
root.addEventListener('pointerup', drop);
root.addEventListener('pointercancel', drop);
