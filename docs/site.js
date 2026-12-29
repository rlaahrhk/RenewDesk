(() => {
  // 첫 화면의 데모를 화면 너비에 맞춰 줄이고, 안 보이거나 멈춤 상태일 때는 rAF 루프까지 중단한다.
  const hero = document.querySelector('.hero');
  const stage = document.querySelector('.stage');
  const demo = stage.firstElementChild;
  const pauseBtn = document.querySelector('.pause');
  const pauseLabel = pauseBtn.querySelector('.pause-label');

  let paused = false;
  let visible = true;
  let demoReady = false;
  let rafId = 0;
  let last = 0;
  let view = null;

  const post = (msg) => demo.contentWindow?.postMessage(msg, '*');
  const tell = () => {
    post(paused || !visible ? 'pause' : 'play');
    if (demoReady && !paused && visible) startFly();
    else stopFly();
  };

  new ResizeObserver(() => {
    const w = stage.clientWidth;
    const room = parseFloat(getComputedStyle(hero).paddingBottom);
    const scale = Math.min(1.2, w / (w >= 1000 ? 1920 : 780), room / 568);
    view = { scale, w, h: hero.clientHeight, room };
    stage.style.setProperty('--room', `${room}px`);
    demo.style.width = `${w / scale}px`;
    demo.style.height = `${view.h / scale}px`;
    draw();
  }).observe(stage);

  /* ---------- 3D 카메라 추적 ---------- */
  const ACTION = 0.7;
  const LIFT = 20;
  const spring = (v, stiff = 90, damp = 17) => ({
    v,
    to: v,
    speed: 0,
    step(dt) {
      this.speed += ((this.to - this.v) * stiff - this.speed * damp) * dt;
      this.v += this.speed * dt;
    },
  });
  const cam = {
    x: spring(960),
    y: spring(0),
    zoom: spring(1),
    rx: spring(0),
    ry: spring(0),
    rz: spring(0),
  };
  const maxZoom = () => (view.w >= 1000 ? 1.45 : 1.12);

  function draw(t = 0) {
    if (!view) return;
    const { scale, w, h } = view;
    const z = cam.zoom.v;
    const on = Math.min(1, Math.max(0, z - 1) / 0.12);
    const x = cam.x.v * scale;
    const px = x + (w / 2 - x) * Math.min(0.85, Math.max(0, z - 1) * 1.9);
    const py = h - LIFT * on + cam.y.v * scale * z;
    const drift = on * ACTION;
    const rx = cam.rx.v + Math.cos(t * 1.1) * 0.6 * drift;
    const ry = cam.ry.v + Math.sin(t * 0.9) * 1.2 * drift;
    demo.style.transform = `translate(${px}px,${py}px) perspective(1200px) rotateX(${rx}deg) rotateY(${ry}deg) rotateZ(${cam.rz.v}deg) scale(${scale * z}) translate(${-cam.x.v}px,-100%)`;
  }

  function aim({ box: [left, tall, right], focus }) {
    if (!view) return;
    const { scale, w, room } = view;
    const across = (left + right) / 2;
    const side = (across * scale) / w - 0.5;
    const zoom = (cam.zoom.to = Math.max(1, Math.min(maxZoom(), (w * 0.94) / ((right - left) * scale))));
    const sight = (room * 0.88 - LIFT) / (scale * zoom);
    cam.y.to = Math.max(0, Math.min(tall - sight, focus - sight / 2));
    cam.x.to = across;
    cam.ry.to = side * -20 * ACTION;
    cam.rx.to = 7 * ACTION;
    cam.rz.to = side * 3 * ACTION;
  }

  function fly(now) {
    rafId = 0;
    if (paused || !visible) return;
    const dt = Math.min(0.033, Math.max(0, (now - last) / 1000));
    last = now;
    for (const s of Object.values(cam)) s.step(dt);
    draw(now / 1000);
    post({ zoom: cam.zoom.v, x: cam.x.v });
    rafId = requestAnimationFrame(fly);
  }

  function startFly() {
    if (rafId) return;
    last = performance.now();
    rafId = requestAnimationFrame(fly);
  }

  function stopFly() {
    if (!rafId) return;
    cancelAnimationFrame(rafId);
    rafId = 0;
  }

  new IntersectionObserver(([e]) => {
    visible = e.isIntersecting;
    tell();
  }).observe(hero);

  addEventListener('message', ({ source, data }) => {
    if (source !== demo.contentWindow) return;
    if (data === 'demo-ready') {
      demoReady = true;
      pauseBtn.hidden = false;
      stage.classList.add('fly');
      tell();
    } else if (data?.box) {
      aim(data);
    }
  });

  pauseBtn.addEventListener('click', () => {
    paused = !paused;
    pauseBtn.classList.toggle('is-paused', paused);
    pauseLabel.textContent = paused ? '데모 재생' : '데모 멈춤';
    tell();
  });

  /* ---------- 다크 / 라이트 테마 전환 ---------- */
  const root = document.documentElement;
  const themeBtn = document.querySelector('.theme-toggle');
  const metaTheme = document.getElementById('meta-theme');

  function applyTheme(theme) {
    root.dataset.theme = theme;
    const light = theme === 'light';
    themeBtn.setAttribute('aria-pressed', String(light));
    themeBtn.setAttribute('aria-label', light ? '다크 모드로 전환' : '라이트 모드로 전환');
    if (metaTheme) metaTheme.content = light ? '#eef6fd' : '#070b14';
  }

  try {
    const saved = localStorage.getItem('renewdesk-site-theme');
    if (saved === 'light' || saved === 'dark') applyTheme(saved);
  } catch {}

  themeBtn.addEventListener('click', () => {
    const next = root.dataset.theme === 'light' ? 'dark' : 'light';
    applyTheme(next);
    try {
      localStorage.setItem('renewdesk-site-theme', next);
    } catch {}
  });

  /* ---------- 모바일 내비게이션 ---------- */
  const menuBtn = document.querySelector('.menu-toggle');
  const mobileMenu = document.getElementById('mobile-menu');

  function setMenu(open) {
    menuBtn.setAttribute('aria-expanded', String(open));
    menuBtn.setAttribute('aria-label', open ? '메뉴 닫기' : '메뉴 열기');
    mobileMenu.hidden = !open;
  }

  menuBtn.addEventListener('click', () => setMenu(mobileMenu.hidden));
  mobileMenu.addEventListener('click', (e) => {
    if (e.target.closest('a')) setMenu(false);
  });
  addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && !mobileMenu.hidden) {
      setMenu(false);
      menuBtn.focus();
    }
  });

  /* ---------- 스크롤 등장 효과 (점진적 향상) ---------- */
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const reveals = document.querySelectorAll('.reveal');
  if (!reduced && 'IntersectionObserver' in window) {
    root.classList.add('js-reveal');
    const revealObs = new IntersectionObserver(
      (entries, obs) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            entry.target.classList.add('in');
            obs.unobserve(entry.target);
          }
        }
      },
      { threshold: 0.08, rootMargin: '0px 0px -24px 0px' }
    );
    for (const el of reveals) revealObs.observe(el);
  }

  /* ---------- 현재 섹션 메뉴 표시 ---------- */
  const navAnchors = [...document.querySelectorAll('.nav-links a[href^="#"]')];
  const clearNav = () => {
    for (const a of navAnchors) a.classList.remove('active');
  };
  if ('IntersectionObserver' in window && navAnchors.length) {
    const secObs = new IntersectionObserver(
      (entries) => {
        if (scrollY < hero.offsetHeight * 0.55) {
          clearNav();
          return;
        }
        for (const entry of entries) {
          if (!entry.isIntersecting) continue;
          const id = `#${entry.target.id}`;
          for (const a of navAnchors) a.classList.toggle('active', a.getAttribute('href') === id);
        }
      },
      { rootMargin: '-38% 0px -55% 0px' }
    );
    for (const a of navAnchors) {
      const sec = document.querySelector(a.getAttribute('href'));
      if (sec) secObs.observe(sec);
    }
    addEventListener(
      'scroll',
      () => {
        if (scrollY < hero.offsetHeight * 0.45) clearNav();
      },
      { passive: true }
    );
  }

  /* ---------- 최신 버전 다운로드 링크 자동 연결 ---------- */
  fetch('https://api.github.com/repos/rlaahrhk/RenewDesk/releases/latest')
    .then((r) => (r.ok ? r.json() : null))
    .then((data) => {
      const file = data?.assets?.find((a) => a.name.endsWith('-setup.exe'));
      if (!file) return;
      for (const a of document.querySelectorAll('a.js-download')) {
        a.href = file.browser_download_url;
      }
    })
    .catch(() => {});
})();
