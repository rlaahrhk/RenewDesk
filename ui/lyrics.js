// Spotify로 듣는 곡의 가사. Spotify는 가사를 내주지 않아 공개 가사 모음(LRCLIB)에서 찾는다.
// 제목·가수·앨범·길이를 견줘 같은 곡인지 확인한다. Windows의 재생 정보에는 작곡가가 없다.
const API = 'https://lrclib.net/api';
const cache = new Map();

/** "[01:02.50]가사" 꼴을 시각순으로 읽는다. 한 줄에 시각이 여럿이면 되풀이되는 줄이다. */
export function parse(text) {
  const lines = [], shift = Number(/\[offset:\s*([+-]?\d+)\]/i.exec(text)?.[1] ?? 0);
  for (const row of String(text ?? '').split(/\r?\n/)) {
    const times = [...row.matchAll(/\[(\d+):(\d+(?:\.\d+)?)\]/g)];
    const words = row.replace(/\[[^\]]*\d:[^\]]*\]|<\d+:[\d.]+>/g, '').trim();
    for (const [, m, s] of times) lines.push({ at: Math.max(0, Math.round((m * 60 + Number(s)) * 1000) - shift), text: words });
  }
  return lines.sort((a, b) => a.at - b.at);
}

/** 지금 부르는 줄의 번호. 첫 줄 전이면 -1. */
export function indexAt(lines, ms) {
  let i = lines.length - 1;
  while (i >= 0 && lines[i].at > ms) i--;
  return i;
}

/** "(feat. …)", "- 2011 Remaster"처럼 가사 모음에는 없을 때가 많은 꼬리를 뗀다. */
export const plainTitle = (title) => title.replace(/\s*[([](feat|ft|with)\b[^)\]]*[)\]]/gi, '').replace(/\s+-\s+[^-]*\b(remaster(ed)?|version|edit|mix)\b.*$/i, '').trim() || title;

async function ask(path, query, again = true) {
  const res = await fetch(`${API}/${path}?${new URLSearchParams(query)}`, { signal: AbortSignal.timeout(15000) });
  if (res.status === 404) return null;
  // 짧은 동안 많이 물으면 잠시 거절한다. 조금 쉬었다 한 번만 더 묻는다.
  if ((res.status === 429 || res.status >= 500) && again) { await new Promise((done) => setTimeout(done, 3000)); return ask(path, query, false); }
  if (!res.ok) throw new Error(`가사 서버 응답 ${res.status}`);
  return res.json();
}

/** 견주기 쉽게 괄호 속, 기호, 띄어쓰기, 대소문자를 없앤다. */
const flat = (s) => String(s ?? '').normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
const bare = (s) => flat(String(s ?? '').replace(/[([（［【][^)\]）］】]*[)\]）］】]/g, ''));

/** "밤편지 (Through the Night)"처럼 두 이름을 함께 적은 제목은 하나만 적힌 가사도 찾게 나눈다. */
export function titles(title) {
  const plain = plainTitle(title), inside = [...plain.matchAll(/[([（［]([^)\]）］]+)[)\]）］]/g)].map((m) => m[1].trim());
  const outside = plain.replace(/\s*[([（［][^)\]）］]*[)\]）］]/g, '').trim();
  // "Inst.", "Live" 같은 판 이름은 제목이 아니다.
  const names = inside.filter((s) => flat(s).length > 1 && !/\b(inst|instrumental|live|ver|version|remix|mix|edit|remaster(ed)?|acoustic|prod|ost|from|cover|deluxe|bonus|demo)\b|버전|라이브|반주/i.test(s));
  return [...new Set([plain, outside, ...names].filter((s) => flat(s)))];
}
const singers = (artist) => [...new Set([artist, ...String(artist).split(/[,;&/()（）]|\b(?:feat|ft|with|x)\b\.?/i)].map(flat).filter((s) => s.length > 1))];

/**
 * 찾은 것 가운데 이 곡인 것을 맞는 차례로 고른다.
 * 가수 이름은 "IU"와 "아이유"처럼 표기가 다를 수 있어, 제목과 길이가 꼭 맞으면 받아들인다.
 */
function same(list, { title, artist, album, duration }) {
  const seconds = duration / 1000, names = titles(title).flatMap((t) => [flat(t), bare(t)]).filter(Boolean), who = singers(artist), disc = bare(album);
  const alike = (m) => who.some((w) => m === w || (Math.min(m.length, w.length) > 2 && (m.includes(w) || w.includes(m))));
  return list.map((t) => {
    const off = Math.abs(t.duration - seconds), called = t.trackName ?? '';
    // "눈이 오잖아"가 "When it snows (눈이 오잖아 (feat. Heize))" 속에 있기도 하다. 길이까지 맞을 때만 받는다.
    const within = off <= 1.5 && names.some((n) => n.length > 2 && flat(t.trackName).includes(n));
    const artist = singers(t.artistName).some(alike) || (off <= 2 && !!disc && bare(t.albumName) === disc);
    return { t, off, artist, title: within || [...titles(called).map(flat), flat(called)].some((n) => names.includes(n)) };
  }).filter((c) => c.title).sort((a, b) => b.artist - a.artist || a.off - b.off);
}
/** 다른 판의 가사는 시각이 어긋나므로 길이가 거의 같아야 시각을 믿는다. */
const close = (c) => c.off <= (c.artist ? 3.5 : 2);

export function best(list, want) {
  const all = same(list, want), right = all.filter(close);
  const timed = right.find((c) => parse(c.t.syncedLyrics).length > 2);
  if (timed) return { lines: parse(timed.t.syncedLyrics), plain: timed.t.plainLyrics?.trim() ?? '', instrumental: false };
  if (right[0]?.artist && right[0].t.instrumental) return { lines: [], plain: '', instrumental: true };
  // 길이가 다른 판뿐이면 시각은 버리고 글만 보여 준다.
  const words = [...right, ...all.filter((c) => c.artist)].map((c) => c.t.plainLyrics?.trim() || parse(c.t.syncedLyrics).map((l) => l.text).join('\n').trim()).find(Boolean);
  return words ? { lines: [], plain: words, instrumental: false } : null;
}

/** { lines: 시각이 있는 줄, plain: 시각이 없는 가사, instrumental: 연주곡 }. 없으면 null, 접속하지 못하면 오류. */
export async function find(want) {
  const { title, artist, duration } = want, key = [title, artist, Math.round(duration / 1000)].join('\n');
  if (cache.has(key)) return cache.get(key);
  const first = String(artist).split(/[,;]/)[0].trim(), names = titles(title), seen = [];
  const steps = [
    ['get', { track_name: title, artist_name: artist, duration: Math.round(duration / 1000) }],
    ['search', { track_name: names[0], artist_name: first }],
    ...names.map((name) => ['search', { track_name: name }]),
    ['search', { q: `${names[1] ?? names[0]} ${first}` }],
  ];
  let result = null;
  for (const [path, query] of steps) {
    seen.push(...[await ask(path, query) ?? []].flat());
    result = best(seen, want);
    if (result?.lines.length || result?.instrumental) break;
  }
  cache.set(key, result);
  if (cache.size > 60) cache.delete(cache.keys().next().value);
  return result;
}
