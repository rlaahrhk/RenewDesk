// 앱 아이콘의 우클릭 메뉴: Windows 점프 목록, 고정, 창 조절, 앱 관리. 자료와 실행은 jump.rs가 맡는다.
import { icons } from './icons.js';

const { invoke } = window.__TAURI__.core;
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
let hooks, now = null, round = 0;

/** show(anchor, html, click): 메뉴를 그린다. hide(), save(값들): 설정 저장. */
export const setup = (h) => { hooks = h; };

const image = (src, icon) => (src ? `<img src="${src}" alt="" draggable="false">` : icon);
const button = (act, name, { icon = '', tip = '', cls = '' } = {}) => `<button role="menuitem" data-do="${act}" class="${cls}" ${tip ? `title="${esc(tip)}"` : ''}>${icon}<span>${name}</span>${act === 'more' ? icons.chevron : ''}</button>`;
const section = (...rows) => { const shown = rows.filter(Boolean); return shown.length ? `<div class="part">${shown.join('')}</div>` : ''; };
const itemAt = (at) => { const [g, i] = at.split('.'); return { group: now.menu.groups[g], item: now.menu.groups[g].items[i] }; };

function main() {
  const { app, menu } = now, many = app.windows.length > 1;
  const list = (tasks) => menu.groups.map((g, i) => ((g.kind === 'tasks') !== tasks ? '' : `<h3>${esc(g.name)}</h3>${g.items.map((it, j) => {
    const pinned = g.kind === 'pinned', hint = pinned ? '이 목록에서 고정 해제' : '이 목록에 고정';
    return `<div class="line-item" data-at="${i}.${j}">${button(`open:${i}.${j}`, esc(it.name), { icon: image(it.icon, icons.file), tip: it.tip })}${g.kind === 'tasks' ? '' : `<button class="keep ${pinned ? 'on' : ''}" data-do="${pinned ? 'unpin' : 'pin'}:${i}.${j}" title="${hint}" aria-label="${hint}">${icons.tack}</button>`}</div>`;
  }).join('')}`)).join('');
  const files = list(false), tasks = list(true);
  // 파일이 많아도 앱의 작업은 굴리지 않고 바로 고를 수 있게 목록 밖에 둔다.
  return (files ? `<div class="scroll jump-list">${files}</div>` : '') + section(tasks)
    + section(button('new', esc(app.name), { icon: image(app.icon, icons.plus), tip: app.windows.length ? '새 창 열기' : '열기' }),
      button('toggle', menu.pinned ? '작업 표시줄에서 제거' : '작업 표시줄에 고정', { icon: icons.tack }),
      (menu.file || app.windows.length) && button('more', '자세히', { icon: icons.sliders }),
      app.windows.length && button('close', many ? '모든 창 닫기' : '창 닫기', { icon: icons.close }));
}
function more() {
  const { app, menu } = now, many = app.windows.length > 1, any = app.windows.length;
  return section(button('back', esc(app.name), { icon: icons.back }))
    + section(menu.file && button('admin', '관리자 권한으로 실행', { icon: icons.lock }), menu.file && button('reveal', '파일 위치 열기', { icon: icons.folder }), menu.file && button('properties', '속성', { icon: icons.file }))
    + section(any && (many || menu.iconic || menu.zoomed) && button('restore', many ? '모든 창 복원' : '이전 크기로 복원'),
      any && !many && !menu.iconic && !menu.zoomed && button('move', '이동'), any && !many && !menu.iconic && !menu.zoomed && menu.sizable && button('size', '크기 조정'),
      any && (many || !menu.iconic) && button('minimize', many ? '모든 창 최소화' : '최소화'), any && !many && !menu.zoomed && menu.sizable && button('maximize', '최대화'))
    + section(menu.end && button('end', '작업 끝내기', { icon: icons.power }), any && button('close', many ? '모든 창 닫기' : '창 닫기', { icon: icons.close }));
}
function single(at) {
  const { group, item } = itemAt(at);
  return section(button('back', esc(item.name), { icon: icons.back, tip: item.tip }))
    + section(button(`open:${at}`, '열기'), group.kind !== 'tasks' && button(`${group.kind === 'pinned' ? 'unpin' : 'pin'}:${at}`, group.kind === 'pinned' ? '이 목록에서 고정 해제' : '이 목록에 고정'),
      ['recent', 'custom'].includes(group.kind) && button(`remove:${at}`, '이 목록에서 제거'));
}

const show = (html, again = true) => hooks.show(now.anchor, html, click, again);
const fail = (e) => show(`<p class="sub menu-note" role="alert">${esc(e)}</p>`);
const act = (action, key = null) => invoke('app_menu_act', { id: now.app.id, action, key });

/** detail: Shift를 누르고 열면 창 조절부터 보인다. */
export async function open(anchor, app, detail) {
  const mine = ++round;
  const menu = await invoke('app_menu', { id: app.id });
  if (mine !== round || !menu || !anchor.isConnected) return;
  now = { anchor, app, menu };
  show(detail && (menu.file || app.windows.length) ? more() : main(), false);
}
/** 불러오는 사이에 다른 곳을 눌렀으면 뒤늦게 뜨지 않게 한다. */
export const cancel = () => { round++; };
/** 점프 목록의 항목을 다시 우클릭했을 때. 처리했으면 true. */
export function context(target) {
  const at = target.closest('.line-item')?.dataset.at;
  if (at) show(single(at));
  return !!at;
}

async function click(target) {
  const b = target.closest('[data-do]');
  if (!b) return;
  const cut = b.dataset.do.indexOf(':'), name = cut < 0 ? b.dataset.do : b.dataset.do.slice(0, cut), at = cut < 0 ? '' : b.dataset.do.slice(cut + 1);
  const { app } = now;
  if (name === 'more') return show(more());
  if (name === 'back') return show(main());
  if (name === 'end' && !b.classList.contains('sure')) {
    b.classList.add('sure');
    b.querySelector('span').textContent = '저장하지 않은 내용이 사라집니다. 한 번 더 누르기';
    return hooks.show(now.anchor, null, click, true);
  }
  try {
    if (['pin', 'unpin', 'remove'].includes(name)) {
      const mine = ++round;
      await act(name, itemAt(at).item.key);
      const menu = await invoke('app_menu', { id: app.id });
      if (mine === round && menu) { now.menu = menu; show(main()); }
      return;
    }
    hooks.hide();
    if (name === 'open') await act('open', itemAt(at).item.key);
    else if (name === 'new' || name === 'close') await invoke('app_action', { id: app.id, action: name });
    else if (name === 'toggle') { const pins = await invoke('toggle_pin', { id: app.id }); if (pins) await hooks.save(pins); }
    else await act(name);
  } catch (e) { fail(e); }
}
