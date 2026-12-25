// Spotify로 듣는 곡의 가사. Spotify는 가사를 내주지 않아 공개 가사 모음(LRCLIB)에서 곡 이름·가수·길이로 찾는다.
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

async function ask(path, query) {
  const res = await fetch(`${API}/${path}?${new URLSearchParams(query)}`, { signal: AbortSignal.timeout(15000) });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`가사 서버 응답 ${res.status}`);
  return res.json();
}

/** 다른 판의 가사는 시각이 어긋나므로 길이가 거의 같은 것만 고른다. */
export function best(list, seconds) {
  const near = list.filter((t) => Math.abs(t.duration - seconds) <= 3).sort((a, b) => Math.abs(a.duration - seconds) - Math.abs(b.duration - seconds));
  return near.find((t) => t.syncedLyrics) ?? near.find((t) => t.plainLyrics || t.instrumental) ?? null;
}

/** { lines: 시각이 있는 줄, plain: 시각이 없는 가사, instrumental: 연주곡 }. 없으면 null, 접속하지 못하면 오류. */
export async function find({ title, artist, duration }) {
  const seconds = Math.round(duration / 1000), key = [title, artist, seconds].join('\n');
  if (cache.has(key)) return cache.get(key);
  let hit = await ask('get', { track_name: title, artist_name: artist, duration: seconds });
  if (!hit?.syncedLyrics && !hit?.instrumental) {
    const more = await ask('search', { track_name: plainTitle(title), artist_name: artist.split(/,|;/)[0].trim() });
    const found = best(more ?? [], seconds);
    if (found?.syncedLyrics || !hit) hit = found;
  }
  const lines = parse(hit?.syncedLyrics), plain = hit?.plainLyrics?.trim() ?? '';
  const result = lines.length || plain || hit?.instrumental ? { lines, plain, instrumental: !!hit.instrumental } : null;
  cache.set(key, result);
  if (cache.size > 60) cache.delete(cache.keys().next().value);
  return result;
}
