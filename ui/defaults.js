// 앱과 설치 창이 함께 쓰는 기본값, 위젯 목록, 색 계산. 화면 요소를 건드리지 않는다.
export const WIDGETS = [['media', '음악 재생'], ['system', '시스템 사용률'], ['memory', '메모리'], ['cpu', 'CPU'], ['ai', 'Claude·Codex 사용률'], ['github', 'GitHub 기여'], ['pulls', 'GitHub PR·저장소'], ['world', '세계 시각'], ['chzzk', '치지직']];
/** 처음 설치했을 때의 자리. 어느 쪽에도 없는 위젯(메모리, CPU, 세계 시각, PR·저장소, 치지직)은 편집에서 직접 추가한다. */
export const LAYOUT = { left: ['system', 'ai'], right: ['media', 'github'] };
export const unused = (layout) => WIDGETS.map(([id]) => id).filter((id) => !layout.left.includes(id) && !layout.right.includes(id));
/** 모르는 이름과 겹친 이름을 걷어 낸다. */
export function clean(layout) {
  const seen = new Set(), keep = (id) => WIDGETS.some(([w]) => w === id) && !seen.has(id) && !!seen.add(id);
  return { left: (layout?.left ?? []).filter(keep), right: (layout?.right ?? []).filter(keep) };
}
export const nameOf = (id) => WIDGETS.find(([w]) => w === id)[1];

/** 화면에서만 쓰는 설정의 기본값. Rust도 쓰는 설정의 기본값은 settings.rs에 있다. */
export const DEFAULTS = {
  theme: 'dark', blur: true, material: 'liquid', glass: 64, accent: 'windows', calm: false, open_bounce: 100, one_by_one: true, hover_size: 3.5, hover_bounce: 50,
  start_pins: null, start_recent: true, clock_hint: true, toast_ms: 6000, toast_side: 'right', toast_text: true,
  show_start: true, show_apps: true, show_dots: true, app_icon: 24, app_preview: true, preview_peek: true,
  clock_24: false, clock_seconds: false, clock_month: false, clock_date: true, clock_weekday: true,
  world_city: null, city_region: '', city_zone: null, auto_city: false,
  show_weather: true, temp_unit: 'C', weather_minutes: 15,
  lyrics: 'all', lyrics_from: 'all', lyrics_order: ['lrclib', 'bini', 'plus', 'unison', 'amll'], lyrics_off: [], next_track: true, memory_gb: true, memory_bar: true, cpu_graph: true, github_days: true, chzzk_alert: true,
  widget_layout: LAYOUT, media_added: true, panel_hidden: [], slider_spring: true,
  search_style: 'bar', search_rows: 7, switch_minimized: true, switch_size: 1.35, switch_rows: 2, switch_cols: 6,
  sub_weather: false, sub_widgets: false, sub_status: false,
  show_call: true, buds_card: true, buds_ms: 4500,
};

/** 애니메이션 강도: 고르면 세부 항목을 한꺼번에 바꾼다. */
export const MOTION = {
  off: { calm: true },
  soft: { calm: false, open_bounce: 0, one_by_one: false, hover_size: 1, hover_bounce: 0, slider_spring: false },
  full: { calm: false, ...Object.fromEntries(['open_bounce', 'one_by_one', 'hover_size', 'hover_bounce', 'slider_spring'].map((k) => [k, DEFAULTS[k]])) },
};
/** 지금 설정과 맞는 강도. 세부 항목을 따로 바꿨으면 'own'. */
export const motionOf = (s) => Object.keys(MOTION).find((m) => Object.entries(MOTION[m]).every(([k, v]) => s[k] === v)) ?? 'own';

/** 저장된 설정에 기본값을 채우고, 예전 버전의 모양이면 지금 모양으로 바꾼다. */
export function complete(saved) {
  const s = { ...DEFAULTS, ...saved };
  // 예전 설정에는 숨긴 위젯 목록만 있었다.
  if (!saved.widget_layout && s.hidden_widgets) {
    const shown = (id) => !s.hidden_widgets.includes(id);
    s.widget_layout = { left: LAYOUT.left.filter(shown), right: LAYOUT.right.filter(shown) };
  }
  delete s.hidden_widgets;
  s.widget_layout = clean(s.widget_layout);
  // 음악 위젯이 생기기 전에 저장한 배치에는 한 번만 넣어 준다. 뺀 뒤에는 다시 넣지 않는다.
  if (!saved.media_added) {
    if (unused(s.widget_layout).includes('media')) s.widget_layout.right.unshift('media');
    s.media_added = true;
  }
  return s;
}

/* ---------- 색 ---------- */
export const ACCENTS = [['windows', 'Windows 강조색'], ['#4c8dff', '파랑'], ['#2fb67c', '초록'], ['#ef7d32', '주황'], ['#e5487d', '분홍'], ['#8b6cf0', '보라']];
export const hexRgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
export const isHex = (name) => /^#[0-9a-f]{6}$/i.test(name);
/** 고른 강조색. 고르지 않았으면 Windows 강조색을 그대로 쓴다. */
export function accentOf(name, windows) {
  if (!isHex(name)) return windows;
  const color = hexRgb(name);
  return { color, light: color.map((v) => Math.round(v + (255 - v) * .4)) };
}
// 색 위 글자는 흰색을 우선하고, 대비가 4.5보다 낮으면 검정을 쓴다.
export function textOn(color) {
  const [r, g, b] = color.map((v) => ((v /= 255) <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4));
  return .2126 * r + .7152 * g + .0722 * b > 1.05 / 4.5 - .05 ? '#000' : '#fff';
}
