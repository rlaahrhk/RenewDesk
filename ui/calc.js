// 검색창에서 바로 답하는 계산: 식, 단위, 금액, 날짜, 색. 화면이나 Tauri에 기대지 않는다.
const SMALL = { 천: 1e3, 백: 100, 십: 10 }, BIG = { 조: 1e12, 억: 1e8, 만: 1e4 };

/** 앞쪽의 수를 읽는다. '3억 5천만'처럼 한글 단위가 이어지면 함께 더한다. 없으면 null. */
export function readNumber(text) {
  let rest = text, total = 0, part = 0, used = false, korean = false;
  for (;;) {
    const m = rest.match(/^\s*(\d[\d,]*(?:\.\d+)?|\.\d+)?\s*([천백십])?\s*([조억만])?/);
    if (!m[0].trim() || (m[1] == null && !used)) break;
    if (used && m[1] == null && !m[2] && !m[3]) break;
    const n = m[1] == null ? (m[2] ? 1 : 0) : Number(m[1].replaceAll(',', ''));
    part += n * (SMALL[m[2]] ?? 1);
    if (m[3]) { total += part * BIG[m[3]]; part = 0; }
    rest = rest.slice(m[0].length);
    used = true;
    if (!m[2] && !m[3]) break;
    korean = true;
    if (!/^\s*[\d천백십조억만]/.test(rest)) break;
  }
  return used ? { value: total + part, rest, korean } : null;
}

/* ---------- 식 ---------- */
const deg = (f) => (x) => f(x * Math.PI / 180);
const FUNCS = { sqrt: Math.sqrt, 루트: Math.sqrt, '√': Math.sqrt, sin: deg(Math.sin), cos: deg(Math.cos), tan: deg(Math.tan), ln: Math.log, log: Math.log10, abs: Math.abs, 절댓값: Math.abs, round: Math.round, 반올림: Math.round, floor: Math.floor, ceil: Math.ceil };
const CONSTS = { pi: Math.PI, π: Math.PI, 파이: Math.PI, e: Math.E };
const WORDS = [[/더하기/g, '+'], [/빼기/g, '-'], [/곱하기/g, '*'], [/나누기/g, '/'], [/세제곱/g, '^3'], [/제곱/g, '^2'], [/퍼센트|프로/g, '%'], [/×|∙|·/g, '*'], [/÷/g, '/'], [/−|–/g, '-'], [/\*\*/g, '^'], [/\bof\b|의/g, '*'], [/(\d|\))\s*x\s*(?=[\d(.])/gi, '$1*']];

function tokenize(text) {
  const out = [];
  let rest = text, korean = false;
  while ((rest = rest.trimStart())) {
    const num = /^[\d.]/.test(rest) && readNumber(rest);
    if (num) { out.push(num.value); rest = num.rest; korean ||= num.korean; continue; }
    const op = rest.match(/^(mod|[-+*/^%()!])/);
    if (op) { out.push(op[0]); rest = rest.slice(op[0].length); continue; }
    const word = rest.match(/^(√|π|[a-z]+|[가-힣]+)/)?.[0];
    if (!word || !(Object.hasOwn(FUNCS, word) || Object.hasOwn(CONSTS, word))) return null;
    out.push(word);
    rest = rest.slice(word.length);
  }
  return { list: out, korean };
}

/** 식의 값. 식이 아니거나 틀리면 null. 삼각 함수는 도 단위, '10000 - 15%'는 15%를 뺀 값이다. */
export function calculate(input) {
  let text = input.trim().toLowerCase().replace(/=+$/, '');
  // 전화번호나 날짜를 뺄셈으로 읽지 않는다.
  if (/(^|[^\d.,])0\d/.test(text)) return null;
  for (const [from, to] of WORDS) text = text.replace(from, to);
  const tokens = tokenize(text);
  if (!tokens) return null;
  const { list, korean } = tokens;
  if (!list.some((t) => typeof t === 'number' || t in CONSTS) || (list.length < 2 && !korean)) return null;
  let i = 0;
  const fail = () => { throw new Error('식 오류'); };
  // 값은 { v, p } 꼴. p는 바로 앞에 %가 붙었다는 표시.
  const sum = () => {
    let a = product();
    while (list[i] === '+' || list[i] === '-') {
      const sign = list[i++] === '+' ? 1 : -1, b = product();
      a = { v: a.v + sign * (b.p && !a.p ? a.v * b.v : b.v), p: a.p && b.p };
    }
    return a;
  };
  const product = () => {
    let a = unary();
    for (;;) {
      const t = list[i];
      if (t === '*' || t === '/' || t === 'mod') {
        i++;
        const b = unary();
        a = { v: t === '*' ? a.v * b.v : t === '/' ? a.v / b.v : ((a.v % b.v) + b.v) % b.v };
      } else if (t === '(' || (typeof t === 'string' && (t in FUNCS || t in CONSTS))) a = { v: a.v * unary().v };
      else return a;
    }
  };
  const unary = () => {
    if (list[i] === '-') { i++; const a = unary(); return { v: -a.v, p: a.p }; }
    if (list[i] === '+') { i++; return unary(); }
    return power();
  };
  const power = () => {
    const a = postfix();
    if (list[i] !== '^') return a;
    i++;
    return { v: a.v ** unary().v };
  };
  const postfix = () => {
    let a = atom();
    for (;;) {
      if (list[i] === '!') {
        i++;
        if (a.v < 0 || a.v > 170 || a.v % 1) fail();
        let f = 1;
        for (let k = 2; k <= a.v; k++) f *= k;
        a = { v: f };
      } else if (list[i] === '%') { i++; a = { v: a.v / 100, p: true }; }
      else return a;
    }
  };
  const atom = () => {
    const t = list[i++];
    if (typeof t === 'number') return { v: t };
    if (t === '(') { const a = sum(); if (list[i] === ')') i++; else if (i < list.length) fail(); return a; }
    if (t in CONSTS) return { v: CONSTS[t] };
    if (t in FUNCS) return { v: FUNCS[t](atom().v) };
    return fail();
  };
  try {
    const { v } = sum();
    return i === list.length && Number.isFinite(v) ? Number(v.toPrecision(13)) : null;
  } catch { return null; }
}

export const show = (n, digits = 8) => (n !== 0 && (Math.abs(n) < 1e-6 || Math.abs(n) >= 1e15) ? n.toExponential(6).replace(/\.?0+e/, 'e') : n.toLocaleString('ko-KR', { maximumFractionDigits: digits }));

/** 1억 2,345만처럼 읽기 쉽게. 만보다 작거나 너무 크면 빈 글자. */
export function reading(n) {
  let left = Math.round(Math.abs(n));
  if (left < 1e4 || left >= 1e16) return '';
  const parts = [];
  for (const [name, size] of Object.entries(BIG)) {
    if (left >= size) { parts.push(`${Math.floor(left / size).toLocaleString('ko-KR')}${name}`); left %= size; }
  }
  if (left) parts.push(left.toLocaleString('ko-KR'));
  return `${n < 0 ? '-' : ''}${parts.join(' ')}`;
}

/* ---------- 단위 ---------- */
// [이름, 기준 단위의 몇 배, 다른 이름들]. 앞의 둘이 상대가 없을 때 보여 줄 단위다.
const UNITS = {
  길이: [['cm', .01, '센티|센티미터|센치'], ['m', 1, '미터'], ['인치', .0254, 'in|inch|inches|"'], ['피트', .3048, 'ft|feet|foot'], ['mm', .001, '밀리|밀리미터'], ['km', 1000, '킬로미터'], ['야드', .9144, 'yd|yard|yards'], ['마일', 1609.344, 'mi|mile|miles'], ['자', 10 / 33, '척']],
  무게: [['kg', 1, '킬로|킬로그램'], ['파운드', .45359237, 'lb|lbs|pound|pounds'], ['g', .001, '그램'], ['mg', 1e-6, '밀리그램'], ['톤', 1000, 't|ton'], ['온스', .028349523125, 'oz|ounce'], ['근', .6, ''], ['돈', .00375, '']],
  넓이: [['㎡', 1, 'm2|m²|제곱미터|헤베'], ['평', 400 / 121, ''], ['㎢', 1e6, 'km2|km²|제곱킬로미터'], ['헥타르', 1e4, 'ha'], ['에이커', 4046.8564224, 'acre|acres']],
  부피: [['L', 1, 'l|리터'], ['mL', .001, 'ml|cc|밀리리터'], ['갤런', 3.785411784, 'gal|gallon'], ['컵', .2365882365, 'cup|cups'], ['큰술', .0147867648, 'tbsp'], ['작은술', .0049289216, 'tsp'], ['되', 1.8039, ''], ['세제곱미터', 1000, 'm3|m³|㎥|루베']],
  속도: [['km/h', 1 / 3.6, 'kmh|kph|시속'], ['m/s', 1, 'ms|초속'], ['mph', .44704, ''], ['노트', .514444, 'knot|knots|kn']],
  데이터: [['GB', 1024 ** 3, '기가|기가바이트'], ['MB', 1024 ** 2, '메가|메가바이트'], ['KB', 1024, '킬로바이트'], ['TB', 1024 ** 4, '테라|테라바이트'], ['바이트', 1, 'byte|bytes']],
  시간: [['시간', 3600, 'h|hour|hours'], ['분', 60, 'min|minute|minutes'], ['초', 1, 'sec|second|seconds'], ['일', 86400, 'day|days'], ['주', 604800, 'week|weeks'], ['년', 31557600, 'year|years']],
  온도: [['°C', 0, 'c|℃|도|섭씨'], ['°F', 0, 'f|℉|화씨'], ['K', 0, '켈빈|kelvin']],
};
const unitOf = new Map(Object.entries(UNITS).flatMap(([group, list]) => list.flatMap(([name, by, more]) => [name, ...more.split('|')].filter(Boolean).map((n) => [n.toLowerCase(), { group, name, by }]))));
const toC = { '°C': (v) => v, '°F': (v) => (v - 32) / 1.8, K: (v) => v - 273.15 }, fromC = { '°C': (v) => v, '°F': (v) => v * 1.8 + 32, K: (v) => v + 273.15 };

/** 뒤에 붙은 조사를 떼어 가며 이름을 찾는다. */
function lookup(map, word) {
  const w = word.trim().toLowerCase();
  return map.get(w) ?? map.get(w.replace(/(으로|에서|은|는|을|를|이|가|로)$/, '').trim()) ?? null;
}
/** '10평 제곱미터', '5 ft to cm'를 수·앞 단위·뒤 단위로 나눈다. */
function split(text, map) {
  const minus = text.trim().startsWith('-'), num = readNumber(text.trim().replace(/^-/, ''));
  if (!num) return null;
  const words = num.rest.trim().replace(/(얼마|몇|변환|환율|\?|=)\s*/g, ' ').trim();
  if (!words) return null;
  const from = lookup(map, words), value = minus ? -num.value : num.value;
  if (from) return { value, from, to: null };
  for (const m of words.matchAll(/\s+(?:to|in|->)\s+|\s*(?:→|->)\s*|\s+/g)) {
    const a = lookup(map, words.slice(0, m.index)), b = lookup(map, words.slice(m.index + m[0].length));
    if (a && b) return { value, from: a, to: b };
  }
  return null;
}

/** [{ value, name }] 꼴의 변환 결과. 시간은 바꿀 단위를 적었을 때만 답한다. */
export function convert(text) {
  const q = split(text, unitOf);
  if (!q || (q.to && q.to.group !== q.from.group) || (!q.to && q.from.group === '시간')) return null;
  const { value, from } = q, group = UNITS[from.group];
  const targets = q.to ? [q.to] : group.filter(([n]) => n !== from.name).map(([name, by]) => ({ name, by }));
  const all = targets.map((t) => ({ value: Number((from.group === '온도' ? fromC[t.name](toC[from.name](value)) : value * from.by / t.by).toPrecision(10)), name: t.name, from: `${show(value)} ${from.name}`, group: from.group }));
  // 단위를 고르지 않았을 때 0으로 보일 만큼 작은 값은 뺀다.
  return q.to ? all : all.filter((r) => from.group === '온도' || !value || Math.abs(r.value) >= 0.005).slice(0, 3);
}

/* ---------- 돈 ---------- */
export const MONEY = [['KRW', '원', 'krw|₩|won|한국돈'], ['USD', '달러', 'usd|$|불|미국달러|dollar|dollars'], ['JPY', '엔', 'jpy|¥|yen|엔화'], ['EUR', '유로', 'eur|€|euro|euros'], ['CNY', '위안', 'cny|rmb|위안화'], ['GBP', '영국 파운드', 'gbp|£|영국파운드'], ['HKD', '홍콩 달러', 'hkd|홍콩달러'], ['TWD', '대만 달러', 'twd|대만달러'], ['VND', '동', 'vnd|베트남동'], ['THB', '바트', 'thb'], ['SGD', '싱가포르 달러', 'sgd|싱가포르달러'], ['AUD', '호주 달러', 'aud|호주달러'], ['CAD', '캐나다 달러', 'cad|캐나다달러'], ['CHF', '스위스 프랑', 'chf|프랑'], ['PHP', '필리핀 페소', 'php|페소'], ['INR', '루피', 'inr'], ['MYR', '링깃', 'myr'], ['IDR', '루피아', 'idr']].map(([code, name, more]) => ({ code, name, more }));
const moneyOf = new Map(MONEY.flatMap((m) => [m.name, ...m.more.split('|')].map((n) => [n.toLowerCase(), m])));

/** '100달러', '$100 엔', '5만원 달러' → { value, from, to: [..] }. */
export function money(text) {
  const t = text.trim().replace(/^([$€£¥₩])\s*([\d.,]+[천백십만억조\s]*)/, '$2$1 ');
  const q = split(t, moneyOf);
  if (!q || q.from === q.to) return null;
  const pickOf = (code) => MONEY.find((m) => m.code === code);
  return { value: q.value, from: q.from, to: q.to ? [q.to] : q.from.code === 'KRW' ? ['USD', 'JPY', 'EUR'].map(pickOf) : [pickOf('KRW')] };
}

/* ---------- 날짜 ---------- */
const DAY = 86400e3;
/** 한국 날짜의 자정을 UTC로 적은 값. 날짜끼리 빼고 더할 때만 쓴다. */
export function today(now = Date.now()) {
  const [y, m, d] = new Intl.DateTimeFormat('en-CA', { timeZone: 'Asia/Seoul' }).format(now).split('-').map(Number);
  return Date.UTC(y, m - 1, d);
}
function readDate(text, base) {
  const t = text.trim();
  const words = { 오늘: 0, 내일: 1, 모레: 2, 어제: -1, 그저께: -2 };
  if (Object.hasOwn(words, t)) return base + words[t] * DAY;
  const year = new Date(base).getUTCFullYear(), feasts = { 크리스마스: [12, 25], 성탄절: [12, 25], 새해: [1, 1], 삼일절: [3, 1], 어린이날: [5, 5], 현충일: [6, 6], 광복절: [8, 15], 개천절: [10, 3], 한글날: [10, 9] }, feast = Object.hasOwn(feasts, t) ? feasts[t] : null;
  const m = feast ? [null, null, ...feast] : t.match(/^(?:(\d{4})\s*(?:[-./]|년)\s*)?(\d{1,2})\s*(?:[-./]|월)\s*(\d{1,2})\s*일?\.?$/);
  if (!m) return null;
  const [mm, dd] = feast ?? [Number(m[2]), Number(m[3])], given = feast ? null : m[1];
  const at = (y) => { const d = new Date(Date.UTC(y, mm - 1, dd)); return d.getUTCMonth() === mm - 1 && d.getUTCDate() === dd ? d.getTime() : null; };
  if (given) return at(Number(given));
  const now = at(year);
  // 해를 적지 않으면 다가오는 날로 본다.
  return now != null && now < base ? at(year + 1) : now;
}
export const showDate = (ms) => new Intl.DateTimeFormat('ko-KR', { timeZone: 'UTC', year: 'numeric', month: 'long', day: 'numeric', weekday: 'long' }).format(ms);

/** { title, sub } 꼴의 날짜 답. */
export function dates(text, now = Date.now()) {
  const base = today(now), t = text.trim(), apart = (ms) => { const n = Math.round((ms - base) / DAY); return n === 0 ? '오늘' : n > 0 ? `${n.toLocaleString()}일 남음 (D-${n})` : `${(-n).toLocaleString()}일 지남 (D+${-n})`; };
  const move = t.match(/^(\d{1,6})\s*(일|주|주일|개월|달|년)\s*(뒤|후|전)(?:\s*날짜)?$/);
  if (move) {
    const n = Number(move[1]) * (move[3] === '전' ? -1 : 1), d = new Date(base);
    if (/일$|주$/.test(move[2])) d.setUTCDate(d.getUTCDate() + n * (move[2] === '일' ? 1 : 7));
    else {
      // 31일에서 한 달 뒤처럼 없는 날이면 그 달의 마지막 날로 맞춘다.
      const day = d.getUTCDate();
      d.setUTCDate(1);
      d.setUTCMonth(d.getUTCMonth() + n * (move[2] === '년' ? 12 : 1));
      d.setUTCDate(Math.min(day, new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + 1, 0)).getUTCDate()));
    }
    return Number.isNaN(d.getTime()) ? null : { title: showDate(d.getTime()), sub: `오늘부터 ${t}` };
  }
  const range = t.split(/\s*(?:~|부터)\s*/);
  if (range.length === 2 && range[1]) {
    const [a, b] = [readDate(range[0], base), readDate(range[1].replace(/까지$/, ''), base)];
    return a == null || b == null ? null : { title: `${Math.abs(Math.round((b - a) / DAY)).toLocaleString()}일`, sub: `${showDate(a)} ~ ${showDate(b)}` };
  }
  if (/^\d+\s*[-.\/]\s*\d+$/.test(t)) return null; // 1/2는 날짜가 아니라 나눗셈이다.
  const asked = t.replace(/^(d-?day|디데이)\s*|\s*(d-?day|디데이|며칠|요일|까지)$/gi, '');
  const at = readDate(asked, base);
  return at == null ? null : { title: showDate(at), sub: apart(at) };
}

/** '알람 7시 30분', '알람 오후 3:10' → { seconds, label }. 오전·오후를 적지 않으면 먼저 오는 쪽. */
export function alarm(text, now = Date.now()) {
  const m = text.trim().match(/^(?:알람|alarm)\s*(오전|오후)?\s*(\d{1,2})\s*(?::|시)\s*(?:(\d{1,2})\s*분?|(반))?$/i);
  if (!m) return null;
  const h = Number(m[2]), min = m[4] ? 30 : Number(m[3] ?? 0);
  if (h > 23 || min > 59 || (m[1] && (h > 12 || !h))) return null;
  const [nh, nm, ns] = new Intl.DateTimeFormat('en-GB', { timeZone: 'Asia/Seoul', hour: '2-digit', minute: '2-digit', second: '2-digit' }).format(now).split(':').map(Number);
  const passed = nh * 3600 + nm * 60 + ns;
  const hours = m[1] ? [(h % 12) + (m[1] === '오후' ? 12 : 0)] : h > 12 || !h ? [h] : [h % 12, (h % 12) + 12];
  const [seconds, hour] = hours.map((x) => [((x * 3600 + min * 60 - passed) % 86400 + 86400) % 86400 || 86400, x]).sort((a, b) => a[0] - b[0])[0];
  return { seconds, label: `${hour < 12 ? '오전' : '오후'} ${hour % 12 || 12}:${String(min).padStart(2, '0')}` };
}

/* ---------- 색 ---------- */
/** '#ff8800', 'rgb(255, 136, 0)' → { hex, rgb, hsl }. */
export function color(text) {
  const t = text.trim().toLowerCase(), hex = t.match(/^#([0-9a-f]{3}|[0-9a-f]{6})$/)?.[1], fn = t.match(/^rgb\s*\(?\s*(\d{1,3})[\s,]+(\d{1,3})[\s,]+(\d{1,3})\s*\)?$/);
  if (!hex && !fn) return null;
  const full = hex?.length === 3 ? [...hex].map((c) => c + c).join('') : hex;
  const rgb = fn ? fn.slice(1).map(Number) : [0, 2, 4].map((i) => parseInt(full.slice(i, i + 2), 16));
  if (rgb.some((v) => v > 255)) return null;
  const [r, g, b] = rgb.map((v) => v / 255), max = Math.max(r, g, b), min = Math.min(r, g, b), d = max - min, l = (max + min) / 2;
  const s = d ? d / (1 - Math.abs(2 * l - 1)) : 0, h = !d ? 0 : max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return { hex: `#${rgb.map((v) => v.toString(16).padStart(2, '0')).join('')}`, rgb: `rgb(${rgb.join(', ')})`, hsl: `hsl(${Math.round(h * 60)}, ${Math.round(s * 100)}%, ${Math.round(l * 100)}%)` };
}
