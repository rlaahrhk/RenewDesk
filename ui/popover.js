// 바의 위젯을 누르면 그 위나 아래에 뜨는 카드. 열고 닫는 움직임과 자리만 맡는다.
import { rise, stagger } from './motion.js';

/** 길어서 굴리는 카드는 안쪽의 .card-body만 굴려, 유리 테두리가 내용과 함께 밀려 올라가지 않게 한다. body: 내용을 그릴 곳.
    parts: 차례로 떠오를 부분, hooks(): { changed: 카드 자리가 바뀜, top: 바가 위에 있는지 } */
export function popover(root, draw, parts, hooks) {
  const body = root.querySelector(':scope > .card-body') ?? root;
  let opened = false, closing;
  function close() {
    if (!opened) return;
    opened = false;
    root.classList.remove('open');
    hooks().changed();
    closing = setTimeout(() => { root.hidden = true; hooks().changed(); }, 200);
  }
  function toggle(anchor) {
    if (opened) { close(); return; }
    opened = true;
    clearTimeout(closing);
    draw();
    root.hidden = false;
    body.scrollTop = 0;
    const a = anchor.getBoundingClientRect(), w = root.offsetWidth;
    root.style.left = `${Math.max(10, Math.min(innerWidth - w - 10, a.x + a.width / 2 - w / 2))}px`;
    root.offsetWidth;
    root.classList.add('open');
    stagger(root.querySelectorAll(parts), (e, delay) => rise(e, delay, hooks().top() ? -10 : 10));
    hooks().changed();
  }
  return { root, body, toggle, close, opened: () => opened };
}
