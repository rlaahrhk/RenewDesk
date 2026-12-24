// 직접 그린 24×24 아이콘. fill은 채움, line은 선.
const fill = (d) => `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">${d}</svg>`;
const line = (d) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
const speaker = '<path fill="currentColor" d="M4 9.5h3.5L12 5.5v13l-4.500-4H4z"/>';
const cloud = '<path d="M7 18.500a4.500 4.500 0 0 1-.4-9A6 6 0 0 1 18 11a3.800 3.800 0 0 1-.5 7.500z"/>';

export const icons = {
  start: '<svg viewBox="0 0 24 24" fill="#3aa7f5" aria-hidden="true"><path d="M3 3h8.500v8.500H3zM12.500 3H21v8.500h-8.500zM3 12.500h8.500V21H3zM12.500 12.500H21V21h-8.500z"/></svg>',
  wifi: line('<path d="M3 10a13 13 0 0 1 18 0M6.200 13.500a8.500 8.500 0 0 1 11.600 0M9.300 16.800a4 4 0 0 1 5.400 0"/><circle cx="12" cy="19.500" r=".8" fill="currentColor"/>'),
  ethernet: line('<rect x="4" y="4" width="16" height="13" rx="3"/><path d="M9 17v3h6v-3M9 8v3M12 8v3M15 8v3"/>'),
  offline: line('<circle cx="12" cy="12" r="8.500"/><path d="M6 6l12 12"/>'),
  bluetooth: line('<path d="M7 7.500l10 9L12 21V3l5 4.500-10 9"/>'),
  volume: line(speaker + '<path d="M15 9.500a3.500 3.500 0 0 1 0 5M17.700 7a7 7 0 0 1 0 10"/>'),
  muted: line(speaker + '<path d="M16 9.500l5 5M21 9.500l-5 5"/>'),
  moon: fill('<path d="M10 3.500A8.700 8.700 0 1 0 20.500 14 7.200 7.200 0 0 1 10 3.500z"/>'),
  sun: line('<circle cx="12" cy="12" r="4.200" fill="currentColor"/><path d="M12 2.500v2M12 19.500v2M2.500 12h2M19.500 12h2M5.300 5.300l1.400 1.400M17.300 17.300l1.400 1.400M5.300 18.700l1.400-1.400M17.300 6.700l1.400-1.400"/>'),
  gear: line('<circle cx="12" cy="12" r="5" stroke-width="4"/><path stroke-width="3.400" d="M12 3.500v2M12 18.500v2M3.500 12h2M18.500 12h2M6 6l1.400 1.400M16.600 16.600L18 18M6 18l1.400-1.400M16.600 7.400L18 6"/>'),
  leaf: fill('<path d="M12 2.500c5 4 7 7.500 7 10.800 0 3.200-2.500 5.400-6 5.700V11h-2v8c-3.500-.3-6-2.500-6-5.700C5 10 7 6.500 12 2.500zM11 19h2v3h-2z"/>'),
  mic: line('<rect x="8.800" y="2.800" width="6.400" height="11.500" rx="3.200" fill="currentColor"/><path d="M5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3"/>'),
  micOff: line('<rect x="8.800" y="2.800" width="6.400" height="11.500" rx="3.200"/><path d="M5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3M4 4l16 16"/>'),
  snip: line('<path d="M4 9V6.500A2.500 2.500 0 0 1 6.500 4H9M15 4h2.500A2.500 2.500 0 0 1 20 6.500V9M20 15v2.500a2.500 2.500 0 0 1-2.500 2.500H15M9 20H6.500A2.500 2.500 0 0 1 4 17.500V15"/><circle cx="12" cy="12" r="2.800" fill="currentColor"/>'),
  output: line('<path d="M5 15v-2.500a7 7 0 0 1 14 0V15"/><rect x="3.800" y="14" width="4" height="6" rx="1.800" fill="currentColor"/><rect x="16.200" y="14" width="4" height="6" rx="1.800" fill="currentColor"/>'),
  lock: line('<rect x="5" y="10.500" width="14" height="10" rx="2.500" fill="currentColor"/><path d="M8.300 10V7.500a3.700 3.700 0 0 1 7.400 0V10"/>'),
  timer: line('<circle cx="12" cy="13.500" r="7"/><path d="M12 10v3.500l2 1.500M10 3h4M12 3v3"/>'),
  memory: line('<rect x="3" y="7" width="18" height="10" rx="2.500"/><path d="M8 10.500v3M12 10.500v3M16 10.500v3M7 17v2.500M12 17v2.500M17 17v2.500"/>'),
  cpu: line('<rect x="6" y="6" width="12" height="12" rx="3"/><rect x="10" y="10" width="4" height="4" rx="1" fill="currentColor"/><path d="M9.500 3v3M14.500 3v3M9.500 18v3M14.500 18v3M3 9.500h3M3 14.500h3M18 9.500h3M18 14.500h3"/>'),
  claude: line('<path d="M12 4v16M5.100 8l13.800 8M5.100 16l13.800-8"/>'),
  codex: line('<rect x="3" y="4.500" width="18" height="15" rx="4"/><path d="M7.500 9.500l2.800 2.500-2.800 2.500M13 15h3.500"/>'),
  github: line('<circle cx="6.500" cy="5.500" r="2.300"/><circle cx="6.500" cy="18.500" r="2.300"/><circle cx="17.500" cy="8" r="2.300"/><path d="M6.500 8v8M17.500 10.500c0 4-6 3-10 5.800"/>'),
  display: line('<rect x="3" y="4.500" width="18" height="12" rx="2.500"/><path d="M9 20.500h6"/>'),
  bar: line('<rect x="3" y="5" width="18" height="14" rx="3"/><path d="M7.500 15.200h9" stroke-width="2.800"/>'),
  clock: line('<circle cx="12" cy="12" r="8.500"/><path d="M12 7.500V12l3 2"/>'),
  grid: line('<rect x="4" y="4" width="6.500" height="6.500" rx="1.800"/><rect x="13.500" y="4" width="6.500" height="6.500" rx="1.800"/><rect x="4" y="13.500" width="6.500" height="6.500" rx="1.800"/><rect x="13.500" y="13.500" width="6.500" height="6.500" rx="1.800"/>'),
  sliders: line('<path d="M4 8h7M17 8h3M4 16h3M13 16h7"/><circle cx="14" cy="8" r="2.500"/><circle cx="10" cy="16" r="2.500"/>'),
  windows: line('<rect x="3" y="4" width="12.500" height="10" rx="2.200"/><path d="M19 9.500a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2"/>'),
  check: line('<path d="M5 12.500l4.500 4.500L19 7.500"/>'),
  search: line('<circle cx="10.500" cy="10.500" r="6"/><path d="M15 15l5 5"/>'),
  chevron: line('<path d="M9.500 6l6 6-6 6"/>'),
  back: line('<path d="M14.500 6l-6 6 6 6"/>'),
  cloud: fill(cloud),
  rain: line(`<g transform="translate(0 -3)" fill="currentColor" stroke="none">${cloud}</g><path d="M8 18.500l-1 3M12.500 18.500l-1 3M17 18.500l-1 3"/>`),
  snow: line(`<g transform="translate(0 -3)" fill="currentColor" stroke="none">${cloud}</g><path d="M8 19.500h.01M12 21.500h.01M16 19.500h.01" stroke-width="3"/>`),
  storm: line(`<g transform="translate(0 -3)" fill="currentColor" stroke="none">${cloud}</g><path d="M13 16.500l-2.500 3h3L11 22.500"/>`),
};
