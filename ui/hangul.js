// 두벌식 자판 변환. 입력기를 거치지 않은 글쇠로 한글 제목을 찾는 데 쓴다.
const CHO = 'r R s e E f a q Q t T d w W c z x v g'.split(' ');
const JUNG = 'k o i O j p u P h hk ho hl y n nj np nl b m ml l'.split(' ');
const JONG = ' r R rt s sw sg e f fr fa fq ft fx fv fg a q qt t T d w c z x v g'.split(' ');
const JAMO = [...'ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ'];

/** '디스' → 'eltm'. 한글이 아닌 글자는 그대로 둔다. */
export function toKeys(text) {
  // 조합 중인 낱자도 바꾼다. 모음 낱자는 ㅏ(U+314F)부터 JUNG과 같은 순서다.
  const loose = text.replace(/[ㄱ-ㅎ]/g, (c) => CHO[JAMO.indexOf(c)] ?? c).replace(/[ㅏ-ㅣ]/g, (c) => JUNG[c.charCodeAt(0) - 0x314f]);
  return loose.replace(/[가-힣]/g, (c) => {
    const n = c.charCodeAt(0) - 0xac00;
    return CHO[Math.floor(n / 588)] + JUNG[Math.floor((n % 588) / 28)] + JONG[n % 28];
  });
}

const VOWEL = 'hk|ho|hl|nj|np|nl|ml|[koiOjpuPhynbml]';
const SYLLABLE = new RegExp(`([rRseEfaqQtTdwWczxvg])(${VOWEL})((?:rt|sw|sg|fr|fa|fq|ft|fx|fv|fg|qt|[rRsefaqtTdwczxvg])(?![koiOjpuPhynbml]))?`, 'g');

/** 'eltm' → '디스' */
export function toHangul(keys) {
  return keys
    .replace(SYLLABLE, (_, c, v, t = '') => String.fromCharCode(0xac00 + CHO.indexOf(c) * 588 + JUNG.indexOf(v) * 28 + JONG.indexOf(t)))
    .replace(/[rRseEfaqQtTdwWczxvg]/g, (c) => JAMO[CHO.indexOf(c)]);
}

/** 영문 그대로 또는 한글 자판으로 읽었을 때 들어 있는지 본다. */
export function find(text, query) {
  if (text.toLowerCase().includes(query.toLowerCase())) return 'latin';
  return /[가-힣]/.test(text) && toKeys(text).includes(query) ? 'hangul' : null;
}
