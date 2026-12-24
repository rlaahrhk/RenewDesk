// 검색어 해석: 타이머 명령과 앱 이름 순위. 화면이나 Tauri에 기대지 않는다.
import { toKeys } from './hangul.js';

const UNITS = [[/^(h|hr|hrs|hour|hours|시간)$/, 3600], [/^(m|min|mins|minute|minutes|분)$/, 60], [/^(s|sec|secs|second|seconds|초)$/, 1]];
const MAX = 24 * 3600;

/** '타이머 1시간 30분', 'timer 10 min', '5분 타이머', 'timer 1:30' → 초. 타이머 명령이 아니면 null. */
export function parseTimer(text) {
  const t = text.trim().toLowerCase();
  const rest = t.replace(/^(timer|타이머)\s*|\s*(timer|타이머)$/, '').trim();
  if (rest === t || !rest) return null;
  const clock = rest.match(/^(?:(\d{1,2}):)?(\d{1,3}):(\d{2})$/);
  let total = 0;
  if (clock) total = (+clock[1] || 0) * 3600 + +clock[2] * 60 + +clock[3];
  else if (/^\d+$/.test(rest)) total = rest * 60; // 단위가 없으면 분
  else {
    if (!/^(\d+(\.\d+)?\s*[a-z가-힣]+\s*)+$/.test(rest)) return null;
    for (const [, n, word] of rest.matchAll(/(\d+(?:\.\d+)?)\s*([a-z가-힣]+)/g)) {
      const unit = UNITS.find(([re]) => re.test(word));
      if (!unit) return null;
      total += n * unit[1];
    }
  }
  total = Math.round(total);
  return total > 0 && total <= MAX ? total : null;
}

export function duration(seconds) {
  const h = Math.floor(seconds / 3600), m = Math.floor((seconds % 3600) / 60), s = seconds % 60;
  return [h && `${h}시간`, m && `${m}분`, s && `${s}초`].filter(Boolean).join(' ');
}

export function clock(ms) {
  const s = Math.ceil(ms / 1000), two = (n) => String(n).padStart(2, '0');
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60);
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`;
}

/** 앞에서 맞을수록 작은 수. 한/영을 잘못 두고 쳐도 자판 글쇠로 비교해 찾는다. 안 맞으면 -1. */
export function score(name, query) {
  const q = query.trim().toLowerCase(), n = name.toLowerCase();
  if (!q) return -1;
  const at = [n.indexOf(q), toKeys(name).toLowerCase().indexOf(toKeys(query.trim()).toLowerCase())].filter((i) => i >= 0);
  if (!at.length) return -1;
  const first = Math.min(...at);
  const wordStart = first === 0 ? 0 : /[\s\-_(.]/.test(n[first - 1] ?? '') ? 1 : 2;
  return wordStart * 1000 + name.length;
}
