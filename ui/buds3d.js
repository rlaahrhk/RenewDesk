// 이어버드 한 쌍이 도는 3D 그림. 이미지 없이 거리 함수로 모양을 그린다.
const VERT = 'attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}';
const FRAG = `precision highp float;
uniform vec2 size; uniform float turn; uniform vec3 glow;
mat2 rot(float a){float c=cos(a),s=sin(a);return mat2(c,-s,s,c);}
float smin(float a,float b,float k){float h=max(k-abs(a-b),0.)/k;return min(a,b)-h*h*k*.25;}
float ball(vec3 p,vec3 r){float k=length(p/r);return k*(k-1.)/length(p/(r*r));}
float rod(vec3 p,vec3 a,vec3 b,float r){vec3 q=p-a,d=b-a;return length(q-d*clamp(dot(q,d)/dot(d,d),0.,1.))-r;}
// x: 거리, y: 재질(0 몸통, 1 이어팁, 2 빛, 3 마이크)
vec2 bud(vec3 p,float side){
  p.x*=side;
  float head=ball(p-vec3(-.04,.62,0.),vec3(.47,.43,.40));
  vec3 q=p-vec3(.13,-.22,-.02); q.xy*=rot(.06);
  float w=mix(.115,.16,smoothstep(-.9,.8,q.y));
  vec3 b=abs(q)-vec3(w,.80,.17);
  float stem=length(max(b,0.))+min(max(b.x,max(b.y,b.z)),0.)-.035;
  // 바깥 모서리를 깎아 날이 선 막대처럼 만든다.
  stem=max(stem,dot(vec2(q.x,abs(q.z)),vec2(.80,.60))-.135);
  float body=smin(head,stem,.20);
  float tip=smin(rod(p,vec3(-.30,.56,.12),vec3(-.50,.50,.22),.19),ball(p-vec3(-.60,.47,.27),vec3(.15,.25,.25)),.08);
  vec2 r=vec2(body,0.);
  if(tip<r.x) r=vec2(tip,1.);
  if(r.y==0.){
    if(abs(q.z)<.017&&q.x>.09&&q.y>-.72&&q.y<.42) r.y=2.;
    if(length((p-vec3(.16,.92,.10))*vec3(1.,1.,2.2))<.13) r.y=3.;
  }
  return r;
}
vec2 scene(vec3 p){
  p.xz*=rot(turn);
  vec2 a=bud(p-vec3(-.80,0.,0.),-1.),b=bud(p-vec3(.80,0.,0.),1.);
  return a.x<b.x?a:b;
}
vec3 normal(vec3 p){vec2 e=vec2(.0015,-.0015);
  return normalize(e.xyy*scene(p+e.xyy).x+e.yyx*scene(p+e.yyx).x+e.yxy*scene(p+e.yxy).x+e.xxx*scene(p+e.xxx).x);}
// 위쪽 넓은 조명과 옆 조명이 비치는 어두운 방
float room(vec3 d){return .10+.95*smoothstep(.35,.85,d.y)+.55*smoothstep(.72,.95,dot(d,normalize(vec3(-.8,.25,.55))))+.18*smoothstep(-.2,-.9,d.y);}
void main(){
  vec2 uv=(gl_FragCoord.xy-.5*size)/size.y;
  vec3 ro=vec3(0.,.55,6.2),rd=normalize(vec3(uv*.50,-1.)); rd.yz*=rot(-.075);
  float t=4.2,near=1e3; vec2 h; bool hit=false;
  for(int i=0;i<72;i++){
    h=scene(ro+rd*t);
    near=min(near,h.x/t);
    if(h.x<.0012){hit=true;break;}
    t+=h.x*.85; if(t>8.6)break;
  }
  float px=.50/size.y;
  if(!hit){float a=1.-smoothstep(0.,px*1.2,near);gl_FragColor=vec4(vec3(.62)*a*.5,a*.5);return;}
  vec3 p=ro+rd*t,n=normal(p),r=reflect(rd,n);
  float ao=clamp(scene(p+n*.14).x/.14,0.,1.)*.55+.45;
  float key=max(dot(n,normalize(vec3(-.45,.85,.6))),0.),fill=.5+.5*n.y;
  float edge=pow(1.-max(dot(n,-rd),0.),4.);
  vec3 c;
  if(h.y==1.) c=vec3(.66,.67,.70)*(.32+.55*key+.25*fill)+.10*room(r);
  else if(h.y==3.) c=vec3(.05)+.12*room(r);
  else c=vec3(.94,.95,.98)*(.30+.72*key+.30*fill)+(.20+.6*edge)*room(r);
  c*=ao;
  if(h.y==2.) c=mix(c,glow*1.15+.12,.85);
  c=c/(1.+.16*c);
  gl_FragColor=vec4(pow(c,vec3(.92)),1.);
}`;

/** 그리기를 시작하고 멈추는 함수를 돌려준다. WebGL이 없으면 null. */
export function spin(canvas, glow, still) {
  const gl = canvas.getContext('webgl', { alpha: true, premultipliedAlpha: true });
  if (!gl) return null;
  if (!canvas.program) {
    const make = (type, src) => { const s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s)); return s; };
    const program = canvas.program = gl.createProgram();
    gl.attachShader(program, make(gl.VERTEX_SHADER, VERT));
    gl.attachShader(program, make(gl.FRAGMENT_SHADER, FRAG));
    gl.linkProgram(program);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.bindAttribLocation(program, 0, 'p');
    gl.vertexAttribPointer(gl.getAttribLocation(program, 'p'), 2, gl.FLOAT, false, 0, 0);
    gl.useProgram(program);
  }
  const at = (name) => gl.getUniformLocation(canvas.program, name);
  gl.viewport(0, 0, canvas.width, canvas.height);
  gl.uniform2f(at('size'), canvas.width, canvas.height);
  gl.uniform3f(at('glow'), ...glow.map((v) => v / 255));
  const turn = at('turn'), begin = performance.now();
  let id;
  const draw = (now) => {
    // 빠르게 돌며 나타나 천천히 도는 속도로 줄어든다.
    const s = Math.max(0, now - begin) / 1000;
    gl.uniform1f(turn, still ? -.35 : -.35 + s * .85 - 1.6 * Math.exp(-s * 2.6));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    if (!still) id = requestAnimationFrame(draw);
  };
  draw(begin);
  return () => cancelAnimationFrame(id);
}
