// 첫 화면의 데모를 화면 너비에 맞춰 줄이고, 안 보일 때는 멈춘다.
const hero = document.querySelector('.hero'), stage = document.querySelector('.stage'), demo = stage.firstElementChild, button = document.querySelector('.pause');
let paused = false, visible = true, view;
const tell = () => demo.contentWindow.postMessage(paused || !visible ? 'pause' : 'play', '*');
new ResizeObserver(() => {
  // 앱 화면은 카드가 다 들어가도록 높이 568px이 필요하다. 넓은 창에서는 바가 첫 화면에 들어오게 창 높이에도 맞춘다.
  const w = stage.clientWidth, room = parseFloat(getComputedStyle(hero).paddingBottom);
  const scale = Math.min(1.2, w / (w >= 1000 ? 1920 : 780), room / 568);
  view = { scale, w, h: hero.clientHeight, room };
  stage.style.setProperty('--room', `${room}px`);
  demo.style.width = `${w / scale}px`; demo.style.height = `${view.h / scale}px`;
  draw();
}).observe(stage);

/* ---------- 카메라 ----------
   데모를 3D 판으로 보고 카메라가 지금 쓰는 기능을 가까이서 쫓는다. 볼 자리는 demo.js가 알려 준다.
   배율은 고정하고 옮겨 다니기만 해서, 눌러서 카드가 열리고 닫혀도 물러나지 않는다. */
/** 기울기의 세기. 0이면 기울지 않고 이동만 한다. */
const ACTION = .7, LIFT = 20;
const spring = (v, stiff = 90, damp = 17) => ({ v, to: v, speed: 0, step(dt) { this.speed += ((this.to - this.v) * stiff - this.speed * damp) * dt; this.v += this.speed * dt; } });
const cam = { x: spring(960), y: spring(0), zoom: spring(1), rx: spring(0), ry: spring(0), rz: spring(0) };
const close = () => (view.w >= 1000 ? 1.45 : 1.12);
function draw(t = 0) {
  const { scale, w, h } = view, z = cam.zoom.v, on = Math.min(1, Math.max(0, z - 1) / .12);
  // 보는 자리를 화면 가운데로 데려온다. 기울어도 바가 잘리지 않게 조금 띄운다.
  const x = cam.x.v * scale, px = x + (w / 2 - x) * Math.min(.85, Math.max(0, z - 1) * 1.9), py = h - LIFT * on + cam.y.v * scale * z;
  const drift = on * ACTION, rx = cam.rx.v + Math.cos(t * 1.1) * .6 * drift, ry = cam.ry.v + Math.sin(t * .9) * 1.2 * drift;
  demo.style.transform = `translate(${px}px,${py}px) perspective(1200px) rotateX(${rx}deg) rotateY(${ry}deg) rotateZ(${cam.rz.v}deg) scale(${scale * z}) translate(${-cam.x.v}px,-100%)`;
}
/** box는 볼 것의 [왼쪽, 바닥에서 잰 높이, 오른쪽], focus는 그 안에서 지금 쓰는 자리의 높이다. */
function aim({ box: [left, tall, right], focus }) {
  const { scale, w, room } = view, across = (left + right) / 2, side = across * scale / w - .5;
  // 아주 넓은 화면(창 전환기 등)만 옆이 잘리지 않게 덜 다가간다.
  const zoom = cam.zoom.to = Math.max(1, Math.min(close(), w * .94 / ((right - left) * scale)));
  // 카드가 보이는 높이보다 크면 물러나는 대신 위아래로 옮겨 쓰는 자리를 보여 준다.
  const sight = (room * .88 - LIFT) / (scale * zoom);
  cam.y.to = Math.max(0, Math.min(tall - sight, focus - sight / 2));
  cam.x.to = across;
  cam.ry.to = side * -20 * ACTION;
  cam.rx.to = 7 * ACTION;
  cam.rz.to = side * 3 * ACTION;
}
let last = 0;
function fly(now) {
  const dt = Math.min(.033, (now - last) / 1000);
  last = now;
  if (!paused && visible) { for (const s of Object.values(cam)) s.step(dt); draw(now / 1000); demo.contentWindow.postMessage({ zoom: cam.zoom.v, x: cam.x.v }, '*'); }
  requestAnimationFrame(fly);
}

new IntersectionObserver(([e]) => { visible = e.isIntersecting; tell(); }).observe(hero);
addEventListener('message', ({ source, data }) => {
  if (source !== demo.contentWindow) return;
  if (data === 'demo-ready') { button.hidden = false; stage.classList.add('fly'); tell(); requestAnimationFrame(fly); }
  else if (data?.box) aim(data);
});
button.addEventListener('click', () => { paused = !paused; button.textContent = paused ? '데모 재생' : '데모 멈춤'; tell(); });

// 다운로드 단추를 최신 버전의 설치 파일로 바로 잇는다. 확인하지 못하면 원래 링크인 다운로드 페이지가 열린다.
fetch('https://api.github.com/repos/rlaahrhk/RenewDesk/releases/latest').then((r) => r.json()).then(({ assets }) => {
  const file = assets.find((a) => a.name.endsWith('-setup.exe'));
  if (file) for (const a of document.querySelectorAll('a.button[href$="/releases/latest"]')) a.href = file.browser_download_url;
}).catch(() => {});
