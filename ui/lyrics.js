// 재생 중인 곡의 가사. 재생 앱은 가사를 내주지 않아 열쇠 없이 누구나 물을 수 있는 가사 모음 여러 곳에서 찾는다.
// 제목·가수·앨범·길이를 견줘 같은 곡인지 확인한다. Windows의 재생 정보에는 작곡가가 없다.
const cache = new Map();

/** 물어볼 곳. 새로 더하면 tauri.conf.json의 connect-src에도 주소를 넣는다. */
export const SOURCES = [
  ['lrclib', 'LRCLIB', '줄 단위 싱크, 커버곡이 많음'], ['bini', 'BiniLyrics', '줄 단위 싱크, 한국·일본 정식 음원'],
  ['plus', 'LyricsPlus', '여러 음원 사이트의 가사 모음'], ['unison', 'Unison', '이용자가 맞춘 싱크'], ['amll', 'AMLL', '이용자가 맞춘 싱크, 일본·중국 곡'],
];
const IDS = SOURCES.map(([id]) => id);
/** 저장된 차례에서 모르는 곳을 빼고, 새로 생긴 곳을 뒤에 붙인다. */
export const order = (saved) => [...new Set([...(saved ?? []).filter((id) => IDS.includes(id)), ...IDS])];
/** Unison은 이 꼴로 출처를 적어 달라고 한다. */
export const credit = (id) => (id === 'unison' ? 'Lyrics from Unison (unison.boidu.dev)' : `가사: ${SOURCES.find(([s]) => s === id)?.[1] ?? ''}`);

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

/** TTML(Apple Music 꼴) 가사. 번역과 발음 줄은 뺀다. */
export function parseTtml(text) {
  const doc = new DOMParser().parseFromString(String(text ?? ''), 'text/xml'), lines = [], words = [];
  // "1:02.5", "62.5", "62.5s"
  const ms = (t) => Math.round(1000 * String(t).replace(/s$/, '').split(':').reduce((sum, v) => sum * 60 + Number(v), 0));
  for (const p of doc.getElementsByTagName('p')) {
    for (const s of [...p.getElementsByTagName('span')]) if (/^x-(translation|roman|bg)/.test(s.getAttribute('ttm:role') ?? '')) s.remove();
    const line = p.textContent.replace(/\s+/g, ' ').trim(), at = p.getAttribute('begin') ?? p.querySelector('[begin]')?.getAttribute('begin');
    if (!line) continue;
    words.push(line);
    if (at != null && Number.isFinite(ms(at))) lines.push({ at: ms(at), text: line, end: ms(p.getAttribute('end') ?? at) });
  }
  return { lines: lines.sort((a, b) => a.at - b.at), plain: words.join('\n') };
}

/** 거절하거나 고장 난 곳은 잠시 묻지 않는다. */
const resting = new Map();
async function ask(id, url, query, again = id === 'lrclib') {
  if (resting.get(id) > Date.now()) throw new Error(`${id} 쉬는 중`);
  const res = await fetch(query ? `${url}?${new URLSearchParams(Object.entries(query).filter(([, v]) => v))}` : url, { signal: AbortSignal.timeout(id === 'lrclib' ? 15000 : 8000) });
  if (res.status === 404) return null;
  const busy = res.status === 429 || res.status >= 500;
  // 짧은 동안 많이 물으면 잠시 거절한다. 조금 쉬었다 한 번만 더 묻는다.
  if (busy && again) { await new Promise((done) => setTimeout(done, 3000)); return ask(id, url, query, false); }
  if (busy) resting.set(id, Date.now() + 60000);
  if (!res.ok) throw new Error(`${id} 응답 ${res.status}`);
  return /json/.test(res.headers.get('content-type') ?? 'json') ? res.json() : res.text();
}

/** 견주기 쉽게 괄호 속, 기호, 띄어쓰기, 대소문자를 없앤다. */
const flat = (s) => String(s ?? '').normalize('NFKC').toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');
const bare = (s) => flat(String(s ?? '').replace(/[([（［【「『][^)\]）］】」』]*[)\]）］】」』]/g, ''));

/** 커버곡과 영상 제목에 붙는 말. 곡 이름이 아니다. */
const NOISE = /\b(official|music video|m\/?v|lyrics?( video)?|audio|visuali[sz]er|performance video|full ver\.?|short ver\.?)\b|オリジナル(曲|MV)?|公式|뮤직비디오|가사/gi;
const COVER = /\bcover(ed)?\b|歌ってみた|うたってみた|カバー|커버|불러\s?보았|불러\s?봤/i;
export const isCover = (want) => COVER.test(`${want.title} ${want.album ?? ''}`);
/** 영상 제목이 노래로 보이는지. */
export const isSong = (title) => COVER.test(title) || new RegExp(NOISE.source, 'i').test(title) || /\b(feat|ft)\b|[「『]|\s[-–—]\s|\s[/／]\s/i.test(title);
const VERSION = /\b(inst|instrumental|live|ver|version|remix|mix|edit|remaster(ed)?|acoustic|prod|ost|from|deluxe|bonus|demo)\b|버전|라이브|반주/i;
const OPEN = '([（［【「『〈《', SHUT = ')\\]）］】」』〉》', PAIR = new RegExp(`[${OPEN}]([^${SHUT}]+)[${SHUT}]`, 'g');

/**
 * 찾아볼 만한 곡 이름들. "밤편지 (Through the Night)"처럼 두 이름을 함께 적은 제목은 나누고,
 * "【歌ってみた】KING / 이름", "이름 - KING (Cover)" 같은 커버곡 제목은 조각마다 이름 후보로 삼는다.
 */
export function titles(title, artist = '') {
  const plain = plainTitle(title), who = singers(artist);
  const tidy = (s) => s.replace(/\s*\b(covered|cover)\s+by\b.*$/i, '').replace(new RegExp(COVER.source, 'gi'), ' ').replace(NOISE, ' ').replace(/\s*\b(feat|ft)\b\.?.*$/i, '').replace(/^[\s\-–—|/／:：~]+|[\s\-–—|/／:：~]+$/g, '').replace(/\s+/g, ' ').trim();
  const inside = [...plain.matchAll(PAIR)].map((m) => m[1].trim()).filter((s) => flat(s).length > 1 && !VERSION.test(s));
  const outside = plain.replace(PAIR, ' ').replace(/\s+/g, ' ').trim();
  const pieces = split(outside);
  // 조각이 가수 이름이면 뺀다. 가수와 제목이 같은 곡도 있어 하나뿐일 때는 남긴다.
  const names = [plain, outside, ...(pieces.length > 1 ? pieces : []), ...inside].map((s, i) => (i ? tidy(s) : COVER.test(s) ? tidy(s) : s));
  const kept = names.filter((s, i) => flat(s) && (i < 2 || !who.includes(flat(s))));
  return [...new Set(kept)].slice(0, 5);
}
const split = (s) => s.split(/\s+[-–—]\s+|\s*[/／|｜]\s*/).map((p) => p.trim()).filter(Boolean);
/** "가수 - 제목"처럼 제목에 가수가 함께 적혀 있으면 어느 쪽이 가수인지 모르므로 둘 다 물어본다. */
function pairs({ title, artist }, names, first) {
  const pieces = split(plainTitle(title).replace(PAIR, ' ')).filter((p) => names.includes(p) || singers(artist).includes(flat(p)));
  const [a, b] = pieces;
  return uniq([...names.slice(0, 3).map((name) => [name, first]), ...(b ? [[b, a], [a, b]] : [])]);
}
const singers = (artist) => [...new Set([artist, ...String(artist).split(/[,;&/()（）]|\b(?:feat|ft|with|x)\b\.?/i)].map(flat).filter((s) => s.length > 1))];

/**
 * 찾은 것 가운데 이 곡인 것을 맞는 차례로 고른다.
 * 가수 이름은 "IU"와 "아이유"처럼 표기가 다를 수 있어, 제목과 길이가 꼭 맞으면 받아들인다.
 */
function same(list, { title, artist, album, duration }) {
  const seconds = duration / 1000, names = titles(title, artist).flatMap((t) => [flat(t), bare(t)]).filter(Boolean), who = [...singers(artist), ...split(plainTitle(title).replace(PAIR, ' ')).slice(title.search(/[-–—/／|｜]/) < 0 ? 1 : 0).map(flat).filter((s) => s.length > 1)], disc = bare(album);
  const alike = (m) => who.some((w) => m === w || (Math.min(m.length, w.length) > 2 && (m.includes(w) || w.includes(m))));
  return list.map((t) => {
    const off = t.duration ? Math.abs(t.duration - seconds) : fits(t, seconds) ? 3 : 99, called = t.trackName ?? '';
    // "눈이 오잖아"가 "When it snows (눈이 오잖아 (feat. Heize))" 속에 있기도 하다. 길이까지 맞을 때만 받는다.
    const within = off <= 1.5 && names.some((n) => n.length > 2 && flat(t.trackName).includes(n));
    const artist = singers(t.artistName).some(alike) || (off <= 2 && !!disc && bare(t.albumName) === disc);
    return { t, off, artist, title: within || [...titles(called, t.artistName).map(flat), flat(called)].some((n) => names.includes(n)) };
  }).filter((c) => c.title).sort((a, b) => b.artist - a.artist || a.off - b.off);
}
/** 길이를 알려 주지 않는 가사는 마지막 줄이 곡 안에서, 너무 이르지 않게 끝나는지로 가늠한다. */
const fits = (t, seconds) => { const last = linesOf(t).at(-1); return !!last && last.at / 1000 < seconds && Math.max(last.end ?? 0, last.at) / 1000 > seconds * .55; };
const linesOf = (t) => t.lines ?? parse(t.syncedLyrics);
const wordsOf = (t) => t.plainLyrics?.trim() || linesOf(t).map((l) => l.text).join('\n').trim();
/** 다른 판의 가사는 시각이 어긋나므로 길이가 거의 같아야 시각을 믿는다. 커버곡은 원곡 반주를 그대로 쓸 때가 많다. */
const close = (c, cover) => c.off <= (c.artist ? 3.5 : cover ? 2.5 : 2);

/** 가수가 다르면 제목만 같은 딴 곡일 수 있다. 커버곡이라고 적혀 있거나, 제목이 같은 가사 대부분이 한 가수의 것이면 원곡으로 본다. */
function original(all, cover) {
  const others = all.filter((c) => !c.artist && c.t.artistName);
  if (cover) return others;
  const count = new Map();
  for (const c of others) { const who = flat(c.t.artistName.split(/[,;&/]|feat/i)[0]); count.set(who, (count.get(who) ?? 0) + 1); }
  const [who, n] = [...count].sort((a, b) => b[1] - a[1])[0] ?? [];
  return n >= 3 && n >= others.length * .6 ? others.filter((c) => flat(c.t.artistName).startsWith(who)) : [];
}

export function best(list, want) {
  const all = same(list, want), cover = isCover(want), right = all.filter((c) => close(c, cover));
  const done = (t, lines, plain, instrumental = false) => ({ lines, plain, instrumental, from: t.from });
  const timed = right.find((c) => linesOf(c.t).length > 2);
  if (timed) return done(timed.t, linesOf(timed.t), timed.t.plainLyrics?.trim() ?? '');
  if (right[0]?.artist && right[0].t.instrumental) return done(right[0].t, [], '', true);
  // 길이가 다른 판뿐이면 시각은 버리고 글만 보여 준다.
  const words = [...right, ...all.filter((c) => c.artist), ...original(all, cover)].find((c) => wordsOf(c.t));
  return words ? done(words.t, [], wordsOf(words.t)) : null;
}

/* ---------- 물어볼 곳마다의 꼴 ---------- */
const uniq = (list) => [...new Map(list.map((q) => [JSON.stringify(q), q])).values()];
/** 찾은 가사 후보를 차례로 내놓는다. 받는 쪽은 맞는 것이 나오면 그만 묻는다. */
const ASK = {
  async *lrclib({ title, artist, duration }, names, first) {
    const api = 'https://lrclib.net/api', steps = uniq([
      ['get', { track_name: title, artist_name: artist, duration: Math.round(duration / 1000) }],
      ['search', { track_name: names[0], artist_name: first }],
      ...names.map((name) => ['search', { track_name: name }]),
      ['search', { q: `${names[1] ?? names[0]} ${first}` }],
    ]);
    for (const [path, query] of steps) yield [await ask('lrclib', `${api}/${path}`, query) ?? []].flat();
  },
  async *bini(want, names, first) {
    for (const query of uniq([...pairs(want, names, first).map(([track, artist]) => ({ track, artist })), ...names.slice(0, 2).map((track) => ({ track }))])) {
      const found = ((await ask('bini', 'https://lrc.red/api/v1', query))?.results ?? []).map((r) => ({ trackName: r.track_name, artistName: r.artist_name, albumName: r.album_name, duration: r.duration, url: r.lyricsUrl }));
      // 가사는 따로 받아야 해서 가장 맞는 하나만 받는다.
      const one = same(found, want).find((c) => (c.artist || close(c, isCover(want))) && /^https:\/\/lrc\.red\//.test(c.t.url))?.t;
      if (one) { const { lines, plain } = parseTtml(await ask('bini', one.url)); yield [{ ...one, lines, plainLyrics: plain }]; }
    }
  },
  async *plus(want, names, first) {
    const { album, duration } = want;
    for (const [title, artist] of pairs(want, names, first)) {
      const r = await ask('plus', 'https://lyricsplus.binimum.org/v2/lyrics/get', { title, artist, album, duration: Math.round(duration / 1000), source: 'apple,lyricsplus,qq,deezer' });
      if (!r?.lyrics?.length) continue;
      const about = r.metadata?.title ? r.metadata : r.processingTime?.selectedSongMetadata ?? {};
      const lines = r.type === 'None' ? [] : r.lyrics.filter((l) => l.text?.trim()).map((l) => ({ at: l.time, text: l.text.trim(), end: l.time + l.duration }));
      // 곡 이름을 알려 주지 않을 때는 물은 이름으로 찾은 것이므로 길이로만 확인한다.
      yield [{ trackName: about.title ?? title, artistName: about.artist ?? artist, albumName: about.album, lines, plainLyrics: r.lyrics.map((l) => l.text).join('\n') }];
    }
  },
  async *unison(want, names, first) {
    for (const [song, artist] of pairs(want, names, first)) {
      const d = (await ask('unison', 'https://unison.boidu.dev/lyrics', { song, artist, duration: Math.round(want.duration / 1000) }))?.data;
      if (!d?.lyrics) continue;
      const read = d.format === 'ttml' ? parseTtml(d.lyrics) : d.format === 'lrc' ? { lines: parse(d.lyrics) } : { lines: [], plain: d.lyrics };
      yield [{ trackName: d.song, artistName: d.artist, albumName: d.album, duration: d.duration, lines: read.lines, plainLyrics: read.plain }];
    }
  },
  async *amll(want, names) {
    for (const musicName of names.slice(0, 2)) {
      const items = (await ask('amll', 'https://api.amll.dev/v1/lyrics/search', { musicName }))?.data?.items ?? [];
      const found = items.flatMap((i) => (i.musicNames ?? []).map((name) => ({ id: i.id, trackName: name, artistName: (i.artistNames ?? []).join(', '), albumName: i.albumNames?.[0] })));
      const one = same(found, want)[0]?.t;
      if (!one) continue;
      const { lines, plain } = parseTtml((await ask('amll', 'https://api.amll.dev/v1/lyrics/get', { id: one.id, format: 'ttml' }))?.data?.lyrics);
      yield [{ ...one, lines, plainLyrics: plain }];
    }
  },
};

/**
 * { lines: 시각이 있는 줄, plain: 시각이 없는 가사, instrumental: 연주곡, from: 찾은 곳 }. 없으면 null, 한 곳도 답하지 않으면 오류.
 * 시각이 맞는 가사가 나올 때까지 `sources` 차례로 묻는다.
 */
export async function find(want, sources = IDS) {
  const { title, artist, duration } = want, key = [title, artist, Math.round(duration / 1000), sources].join('\n');
  if (cache.has(key)) return cache.get(key);
  const first = String(artist).replace(/\s+-\s+topic$/i, '').split(/[,;]/)[0].trim(), names = titles(title, artist), seen = [];
  let result = null, failed = 0;
  search: for (const id of sources) {
    try {
      for await (const list of ASK[id](want, names, first)) {
        seen.push(...list.map((t) => ({ ...t, from: id })));
        result = best(seen, want);
        if (result?.lines.length || result?.instrumental) break search;
      }
    } catch { failed++; }
  }
  if (!result && failed && failed === sources.length) throw new Error('가사 서버가 답하지 않습니다.');
  // 답하지 않은 곳이 있으면 다음에 이 곡을 들을 때 다시 묻는다.
  if (result?.lines.length || !failed) cache.set(key, result);
  if (cache.size > 60) cache.delete(cache.keys().next().value);
  return result;
}
