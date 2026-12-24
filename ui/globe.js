// 도시를 비추는 지구본(WebGL). 지금 해가 비치는 쪽이 밝다. 지도(world.webp)는 Natural Earth 자료로, 빨강이 땅이고 초록이 국경이다.
const VERT = '#version 300 es\nin vec2 p;void main(){gl_Position=vec4(p,0.,1.);}';
const FRAG = `#version 300 es
precision highp float;
uniform vec2 size; uniform vec3 globe; uniform vec2 at; uniform vec3 sun, tone; uniform float shown; uniform sampler2D map;
out vec4 color;
const float PI=3.14159265;
void main(){
  vec2 q=(gl_FragCoord.xy-globe.xy)/globe.z; float r=length(q), px=1.5/globe.z;
  // 가장자리 바깥의 옅은 대기
  float air=exp(-max(r-1.,0.)*16.)*.42*step(1.,r)*smoothstep(1.32,1.12,r);
  vec4 c=vec4(tone*air,air);
  if(r<1.){
    vec3 n=vec3(q,sqrt(1.-r*r));
    float ca=cos(at.y),sa=sin(at.y);
    vec3 e=vec3(n.x,n.y*ca+n.z*sa,n.z*ca-n.y*sa);
    float lat=asin(clamp(e.y,-1.,1.)),lon=atan(e.x,e.z)+at.x;
    // 가장자리로 갈수록 눌려 보이므로 더 흐린 그림을 쓴다.
    vec4 m=textureLod(map,vec2(lon/(2.*PI)+.5,.5-lat/PI),log2(max(1.,326./(globe.z*max(n.z,.25)))));
    float land=smoothstep(.3,.7,m.r),border=m.g*land;
    vec3 w=vec3(cos(lat)*sin(lon),sin(lat),cos(lat)*cos(lon));
    float day=smoothstep(-.12,.22,dot(w,sun));
    vec3 sea=mix(vec3(.035,.05,.085),tone*.30,.45)*mix(.55,1.25,day);
    vec3 soil=mix(tone,vec3(1.),.45)*mix(.46,.9,day);
    vec3 s=mix(sea,soil,land);
    s=mix(s,s*.45,border*.8);
    s*=.45+.55*pow(n.z,.55);
    s+=tone*pow(1.-n.z,3.)*.55;
    s+=vec3(1.)*pow(max(dot(n,normalize(vec3(-.45,.6,.75))),0.),18.)*.07;
    c=mix(c,vec4(s,1.),smoothstep(1.,1.-px,r));
  }
  color=c*shown;
}`;
const RAD = Math.PI / 180;

/** 해가 머리 위에 있는 곳의 방향 */
export function sunAt(ms) {
  const d = ms / 864e5 - 10957.5, g = (357.529 + .98560028 * d) * RAD, q = 280.459 + .98564736 * d;
  const l = (q + 1.915 * Math.sin(g) + .02 * Math.sin(2 * g)) * RAD, tilt = 23.439 * RAD;
  const lat = Math.asin(Math.sin(tilt) * Math.sin(l)), up = Math.atan2(Math.cos(tilt) * Math.sin(l), Math.cos(l));
  const lon = up - (280.46062 + 360.98564737 * d) * RAD;
  return [Math.cos(lat) * Math.sin(lon), Math.sin(lat), Math.cos(lat) * Math.cos(lon)];
}
/** 보는 곳(lon0, lat0)이 가운데일 때 도시가 놓이는 자리. z가 0보다 작으면 뒤쪽이다. */
export function project(lon, lat, lon0, lat0) {
  const d = (lon - lon0) * RAD, a = lat * RAD, b = lat0 * RAD;
  return { x: Math.cos(a) * Math.sin(d), y: Math.cos(b) * Math.sin(a) - Math.sin(b) * Math.cos(a) * Math.cos(d), z: Math.sin(b) * Math.sin(a) + Math.cos(b) * Math.cos(a) * Math.cos(d) };
}
const wrap = (d) => ((d % 360) + 540) % 360 - 180;

/** canvas 위에 지구본을 그린다. moved({x, y, seen})는 도시 자리가 바뀔 때마다 불린다(CSS 픽셀). WebGL2가 없으면 null. */
export function globe(canvas, { calm, tone, moved }) {
  const gl = canvas.getContext('webgl2', { alpha: true, premultipliedAlpha: true });
  if (!gl) return null;
  const make = (type, src) => { const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); return s; };
  const program = gl.createProgram(), spot = {};
  gl.attachShader(program, make(gl.VERTEX_SHADER, VERT));
  gl.attachShader(program, make(gl.FRAGMENT_SHADER, FRAG));
  gl.bindAttribLocation(program, 0, 'p');
  gl.linkProgram(program);
  gl.useProgram(program);
  for (const n of ['size', 'globe', 'at', 'sun', 'tone', 'shown']) spot[n] = gl.getUniformLocation(program, n);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);

  let now = { lon: 0, lat: 0, zoom: 1 }, place = { lon: 0, lat: 0 }, from, to, began = 0, time = 0, ready = false, born = 0, id = 0;
  const image = new Image();
  image.onload = () => {
    gl.bindTexture(gl.TEXTURE_2D, gl.createTexture());
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, image);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    ready = true; born = performance.now();
    wake();
  };
  image.src = 'world.webp';

  function draw(t) {
    id = 0;
    if (!ready || !canvas.clientWidth) return;
    const w = canvas.clientWidth, h = canvas.clientHeight, k = Math.min(devicePixelRatio, 2);
    if (canvas.width !== Math.round(w * k) || canvas.height !== Math.round(h * k)) { canvas.width = Math.round(w * k); canvas.height = Math.round(h * k); }
    if (to) {
      const p = time ? Math.min(1, (t - began) / time) : 1, e = 1 - (1 - p) ** 4, far = Math.min(1, Math.hypot(to.turn, to.lat - from.lat) / 70);
      // 멀리 갈수록 살짝 물러났다가 다가간다.
      now = { lon: from.lon + to.turn * e, lat: from.lat + (to.lat - from.lat) * e, zoom: (from.zoom + (to.zoom - from.zoom) * e) * (1 - .16 * far * Math.sin(Math.PI * Math.sqrt(p))) };
      if (p === 1) to = null;
    }
    const shown = calm() ? 1 : Math.min(1, (t - born) / 400), radius = h * .43 * now.zoom, cy = h * .5;
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.uniform2f(spot.size, canvas.width, canvas.height);
    gl.uniform3f(spot.globe, canvas.width / 2, canvas.height - cy * k, radius * k);
    gl.uniform2f(spot.at, wrap(now.lon) * RAD, now.lat * RAD);
    gl.uniform3f(spot.sun, ...sunAt(Date.now()));
    gl.uniform3f(spot.tone, ...tone().map((v) => v / 255));
    gl.uniform1f(spot.shown, Math.max(0, shown));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    const s = project(place.lon, place.lat, now.lon, now.lat);
    moved({ x: w / 2 + s.x * radius, y: cy - s.y * radius, seen: s.z > .08 });
    if (to || shown < 1) wake();
  }
  const wake = () => { id ||= requestAnimationFrame(draw); };
  // 결과 목록이 줄면 지구본이 커진다. 크기를 바꾸면 그림이 지워지므로 바로 다시 그린다.
  new ResizeObserver(() => { cancelAnimationFrame(id); draw(performance.now()); }).observe(canvas);

  return {
    /** 도시로 돌아간다. */
    fly(next, zoom = 1, ms = 1100) {
      place = next;
      from = { ...now };
      // 극에 가까운 곳은 살짝 위에 두어 둥근 모습이 살게 한다.
      to = { turn: wrap(next.lon - now.lon), lat: next.lat * .82, zoom };
      began = performance.now(); time = calm() ? 0 : ms;
      wake();
    },
    /** 처음 보일 자리로 옮겨 둔다. */
    jump(lon, lat, zoom = 1) { now = { lon, lat, zoom }; to = null; wake(); },
    drag(dx, dy) {
      const k = 57.3 / (canvas.clientHeight * .43 * now.zoom);
      to = null;
      now = { ...now, lon: now.lon - dx * k, lat: Math.max(-85, Math.min(85, now.lat + dy * k)) };
      wake();
    },
    view: () => now,
  };
}
