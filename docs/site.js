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
   데모를 3D 판으로 보고 카메라가 커서와 열린 카드를 쫓는다. 볼 자리는 demo.js가 알려 주고, 여기서는 스프링으로 따라가 조금 지나쳤다 돌아온다. */
/** 1이 기본이다. 키우면 더 많이 기울고 흔들린다. 0이면 확대와 이동만 한다. */
const ACTION = 1, LIFT = 20;
const spring = (v, stiff = 130, damp = 14) => ({ v, to: v, speed: 0, step(dt) { this.speed += ((this.to - this.v) * stiff - this.speed * damp) * dt; this.v += this.speed * dt; } });
const cam = { x: spring(960, 110, 17), zoom: spring(1), rx: spring(0), ry: spring(0), rz: spring(0, 150, 11) };
function draw(t = 0) {
  const { scale, w, h } = view, z = cam.zoom.v, on = Math.min(1, Math.abs(cam.rx.v) / 7);
  // 확대할수록 보는 자리를 화면 가운데로 데려온다. 기울어도 바가 잘리지 않게 조금 띄운다.
  const x = cam.x.v * scale, px = x + (w / 2 - x) * Math.min(.85, Math.max(0, z - 1) * 1.7);
  const drift = on * ACTION, rx = cam.rx.v + Math.cos(t * 1.1) * drift, ry = cam.ry.v + Math.sin(t * .9) * 2 * drift, rz = cam.rz.v + Math.sin(t * 1.4) * .5 * drift;
  demo.style.transform = `translate(${px}px,${h - LIFT * on}px) perspective(1200px) rotateX(${rx}deg) rotateY(${ry}deg) rotateZ(${rz}deg) scale(${scale * z}) translate(${-cam.x.v}px,-100%)`;
}
function aim({ box: [left, top, right], turn }) {
  const { scale, w, h, room } = view, across = (left + right) / 2, side = across * scale / w - .5, sign = turn % 2 ? 1 : -1;
  // 카드가 위의 소개 글에 닿거나 옆으로 잘리지 않을 만큼만 다가간다.
  cam.zoom.to = Math.max(1.04, Math.min(1.9, (room * .9 - LIFT) / (h - top * scale), w * .86 / ((right - left) * scale)));
  cam.x.to = across;
  cam.ry.to = (side * -16 + sign * 9) * ACTION;
  cam.rx.to = (turn % 3 ? 7 : 12) * ACTION;
  cam.rz.to = (turn % 4 < 2 ? 1.8 : -1.8) * ACTION;
}
/** 누르는 순간 앞으로 툭 다가가며 흔들린다. */
function hit() { cam.zoom.speed += 1.1 * ACTION; cam.rz.speed += (Math.random() < .5 ? -34 : 34) * ACTION; cam.rx.speed -= 45 * ACTION; }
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
  else if (data === 'hit') hit();
  else if (data?.box) aim(data);
});
button.addEventListener('click', () => { paused = !paused; button.textContent = paused ? '데모 재생' : '데모 멈춤'; tell(); });

// 다운로드 단추를 최신 버전의 설치 파일로 바로 잇는다. 확인하지 못하면 원래 링크인 다운로드 페이지가 열린다.
fetch('https://api.github.com/repos/rlaahrhk/RenewDesk/releases/latest').then((r) => r.json()).then(({ assets }) => {
  const file = assets.find((a) => a.name.endsWith('-setup.exe'));
  if (file) for (const a of document.querySelectorAll('a.button[href$="/releases/latest"]')) a.href = file.browser_download_url;
}).catch(() => {});
