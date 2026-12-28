// 뒤 화면을 두꺼운 유리처럼 휘어 보이는 셰이더.
// Flipside(https://github.com/blixfncs123-blip/Flipside, MIT License, Copyright (c) 2026 blixfncs123-blip)의 유리를 옮겨 다듬었다.
/*
MIT License

Copyright (c) 2026 blixfncs123-blip

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
*/
cbuffer C : register(b0) { float4 rect, desk, tint, p0, p1; };
// rect: 자리와 크기, desk: 화면 크기·모서리·불투명도, tint: 덮는 색과 양
// p0: 흐림, 휘는 띠의 너비, 휘는 정도, 테두리 빛 / p1: 채도, 밝은 화면에서 더 덮는 양, 색 번짐, 밝기 더하기
Texture2D T : register(t0); SamplerState S : register(s0);
struct V { float4 pos : SV_Position; float2 lp : TEXCOORD0; };

V vs(uint id : SV_VertexID) {
  float2 q = float2(id & 1, id >> 1) * 2 - 1, h = rect.zw * .5, wp;
  V o; o.lp = q * (h + 1); wp = o.lp + rect.xy + h;
  o.pos = float4(wp.x / desk.x * 2 - 1, 1 - wp.y / desk.y * 2, 0, 1); return o;
}
float shape(float2 p) {
  float2 h = rect.zw * .5; float r = min(desk.z, min(h.x, h.y));
  float2 q = abs(p) - h + r;
  return min(max(q.x, q.y), 0) + length(max(q, 0)) - r;
}
float3 back(float2 px, float r) {
  float lod = max(0, log2(max(r, 1) * .45)); float3 a = 0; float w = 0;
  [unroll] for (int i = 0; i < 22; i++) {
    float k = sqrt((i + .5) / 22.0), an = i * 2.399963, g = exp(-k * k * 1.7);
    a += T.SampleLevel(S, (px + float2(cos(an), sin(an)) * k * r) / desk.xy, lod).rgb * g; w += g;
  }
  return a / w;
}
float lumi(float3 c) { return dot(c, float3(.299, .587, .114)); }
float noise(float2 p) { return frac(52.9829189 * frac(dot(p, float2(.06711056, .00583715)))); }

float4 ps(V i) : SV_Target {
  float d = shape(i.lp), aa = saturate(.5 - d);
  if (aa <= 0) return 0;
  float2 e = float2(.8, 0);
  float2 n = float2(shape(i.lp + e.xy) - shape(i.lp - e.xy), shape(i.lp + e.yx) - shape(i.lp - e.yx));
  n /= max(length(n), 1e-4);
  float ins = max(-d, 0), t = 1 - saturate(ins / max(p0.y, .001));
  float bend = p0.z * (1 - sqrt(saturate(1 - t * t)));
  float2 px = i.pos.xy - n * bend;
  float3 c;
  if (bend > 1 && p1.z > 0) {
    float2 o = n * bend * p1.z;
    c = float3(back(px - o, p0.x).r, back(px, p0.x).g, back(px + o, p0.x).b);
  } else c = back(px, p0.x);

  float L = lumi(c); c = max(lerp(L.xxx, c, p1.x), 0);
  float amb = lumi(T.SampleLevel(S, (rect.xy + rect.zw * .5) / desk.xy, 6.5).rgb);
  c = lerp(c, tint.rgb, saturate(tint.a + p1.y * smoothstep(.38, .85, max(amb, L * .8)))) + p1.w;

  // 빛이 드는 위쪽과 빠져나가는 아래쪽 테두리가 가장 밝다.
  float edge = smoothstep(1.35, .25, abs(ins - .7)), ln = dot(n, normalize(float2(-.42, -.91)));
  float top = saturate(ln), low = saturate(-ln);
  c = lerp(c, 1, saturate(edge * p0.w * (.13 + .95 * top * top * top + .55 * low * low * low * low) * .52));
  float soft = (1 - L * .65) * p0.w;
  c += t * t * t * (.03 + .075 * top) * soft + low * low * t * (1 - t) * .16 * soft;
  float v = saturate(i.lp.y / rect.w + .5);
  c += (1 - smoothstep(0, .62, v)) * .03 * soft; c *= 1 - .07 * p0.w * smoothstep(.55, 1, v);
  c += (noise(i.pos.xy) - .5) / 255.0;
  float A = aa * desk.w;
  return float4(saturate(c) * A, A);
}
