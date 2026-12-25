// 첫 화면의 데모를 화면 너비에 맞춰 줄이고, 안 보일 때는 멈춘다.
const hero = document.querySelector('.hero'), stage = document.querySelector('.stage'), demo = stage.firstElementChild, button = document.querySelector('.pause');
let paused = false, visible = true;
const tell = () => demo.contentWindow.postMessage(paused || !visible ? 'pause' : 'play', '*');
new ResizeObserver(() => {
  // 앱 화면은 카드가 다 들어가도록 높이 520px이 필요하다. 넓은 창에서는 바가 첫 화면에 들어오게 창 높이에도 맞춘다.
  const w = stage.clientWidth, room = parseFloat(getComputedStyle(hero).paddingBottom);
  const scale = Math.min(1.2, w / (w >= 1000 ? 1920 : 780), room / 520);
  demo.style.cssText = `width:${w / scale}px;height:${stage.clientHeight / scale}px;scale:${scale}`;
}).observe(stage);
new IntersectionObserver(([e]) => { visible = e.isIntersecting; tell(); }).observe(hero);
addEventListener('message', (e) => { if (e.source === demo.contentWindow && e.data === 'demo-ready') { button.hidden = false; tell(); } });
button.addEventListener('click', () => { paused = !paused; button.textContent = paused ? '데모 재생' : '데모 멈춤'; tell(); });
