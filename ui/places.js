// 도시·동네 자료와 찾기. 도시는 여기서, 전국 행정동은 dong.js에서 바로 찾고, 나머지는 온라인 지역 검색(Open-Meteo, OpenStreetMap)에 묻는다.
import { toHangul } from './hangul.js';
import { score } from './query.js';

// 시간대|나라|이름(=별명),위도,경도;… 같은 시간대에서는 맨 앞이 대표 도시다.
const DATA = `Asia/Seoul|대한민국|서울,37.567,126.978;부산,35.18,129.076;인천,37.456,126.705;대구,35.871,128.601;대전,36.35,127.385;광주,35.16,126.853;울산,35.538,129.311;세종,36.48,127.289;수원,37.264,127.029;성남=분당=판교,37.42,127.127;고양=일산,37.658,126.832;용인,37.241,127.178;부천,37.503,126.766;안산,37.322,126.831;안양,37.394,126.957;남양주,37.636,127.217;화성=동탄,37.2,126.831;평택,36.992,127.113;의정부,37.738,127.034;시흥,37.38,126.803;파주,37.76,126.78;김포,37.615,126.716;광명,37.479,126.865;군포,37.362,126.935;하남,37.539,127.215;오산,37.15,127.077;이천,37.272,127.435;안성,37.008,127.28;구리,37.594,127.13;양주,37.785,127.046;포천,37.895,127.2;여주,37.298,127.637;동두천,37.904,127.061;과천,37.429,126.988;가평,37.831,127.51;양평,37.492,127.488;춘천,37.881,127.73;원주,37.342,127.92;강릉,37.752,128.876;동해,37.525,129.114;속초,38.207,128.592;삼척,37.45,129.165;태백,37.164,128.986;평창,37.371,128.39;정선,37.381,128.661;철원,38.147,127.313;청주,36.642,127.489;충주,36.991,127.926;제천,37.133,128.191;천안,36.815,127.114;아산,36.79,127.002;공주,36.447,127.119;서산,36.785,126.45;당진,36.89,126.646;보령,36.333,126.613;논산,36.187,127.099;전주,35.824,127.148;군산,35.968,126.737;익산,35.948,126.958;정읍,35.57,126.856;남원,35.416,127.39;목포,34.812,126.392;여수,34.76,127.662;순천,34.951,127.487;나주,35.016,126.711;광양,34.941,127.696;해남,34.573,126.599;포항,36.019,129.343;경주,35.856,129.225;구미,36.12,128.344;안동,36.568,128.73;김천,36.14,128.114;경산,35.825,128.741;영주,36.806,128.624;상주,36.411,128.159;문경,36.587,128.187;울릉도=독도,37.484,130.906;창원=마산=진해,35.228,128.681;진주,35.18,128.108;김해,35.228,128.889;거제,34.88,128.621;통영,34.854,128.433;양산,35.335,129.037;사천,35.004,128.064;밀양,35.504,128.747;제주,33.5,126.531;서귀포,33.254,126.56
Asia/Pyongyang|북한|평양,39.034,125.754;개성,37.971,126.554
Asia/Tokyo|일본|도쿄=동경,35.69,139.692;오사카,34.694,135.502;교토,35.021,135.754;후쿠오카,33.59,130.402;삿포로=홋카이도,43.062,141.354;나고야,35.181,136.906;요코하마,35.443,139.638;고베,34.69,135.196;히로시마,34.386,132.455;센다이,38.268,140.869;나하=오키나와,26.212,127.681;나가사키,32.75,129.878;가고시마,31.596,130.557
Asia/Shanghai|중국|베이징=북경,39.904,116.407;상하이=상해,31.23,121.474;광저우,23.129,113.264;선전=심천,22.543,114.058;칭다오=청도,36.067,120.383;톈진,39.143,117.177;청두,30.573,104.067;충칭,29.563,106.553;시안,34.342,108.94;다롄=대련,38.914,121.615;하얼빈,45.804,126.535;옌지=연변,42.904,129.513
Asia/Hong_Kong|홍콩|홍콩,22.32,114.169
Asia/Macau|마카오|마카오,22.199,113.544
Asia/Taipei|대만|타이베이,25.033,121.565;가오슝,22.627,120.301;타이중,24.148,120.674
Asia/Ulaanbaatar|몽골|울란바토르,47.886,106.906
Asia/Ho_Chi_Minh|베트남|하노이,21.028,105.854;호찌민=사이공,10.823,106.63;다낭,16.054,108.202;나트랑=냐짱,12.239,109.197;푸꾸옥,10.217,103.96
Asia/Bangkok|태국|방콕,13.756,100.502;푸껫=푸켓,7.88,98.392;치앙마이,18.788,98.985;파타야,12.924,100.882
Asia/Singapore|싱가포르|싱가포르,1.352,103.82
Asia/Kuala_Lumpur|말레이시아|쿠알라룸푸르,3.139,101.687;코타키나발루,5.98,116.073
Asia/Manila|필리핀|마닐라,14.6,120.984;세부,10.316,123.885;보라카이,11.968,121.925
Asia/Jakarta|인도네시아|자카르타,-6.208,106.846
Asia/Makassar|인도네시아|발리=덴파사르,-8.65,115.217
Asia/Phnom_Penh|캄보디아|프놈펜,11.556,104.928;시엠레아프=씨엠립,13.361,103.859
Asia/Vientiane|라오스|비엔티안,17.975,102.633
Asia/Yangon|미얀마|양곤,16.866,96.195
Asia/Kolkata|인도|뉴델리=델리,28.614,77.209;뭄바이,19.076,72.878;벵갈루루,12.972,77.595;콜카타,22.573,88.364
Asia/Kathmandu|네팔|카트만두,27.717,85.324
Asia/Dhaka|방글라데시|다카,23.81,90.413
Asia/Colombo|스리랑카|콜롬보,6.927,79.861
Indian/Maldives|몰디브|말레,4.176,73.509
Asia/Almaty|카자흐스탄|알마티,43.222,76.851;아스타나,51.169,71.449
Asia/Tashkent|우즈베키스탄|타슈켄트,41.299,69.24
Asia/Dubai|아랍에미리트|두바이,25.205,55.271;아부다비,24.454,54.377
Asia/Qatar|카타르|도하,25.285,51.531
Asia/Riyadh|사우디아라비아|리야드,24.714,46.675;메카,21.389,39.858
Asia/Tehran|이란|테헤란,35.689,51.389
Asia/Jerusalem|이스라엘|예루살렘,31.768,35.214;텔아비브,32.085,34.782
Europe/Istanbul|튀르키예|이스탄불=터키,41.008,28.978;앙카라,39.933,32.86
Europe/London|영국|런던,51.507,-0.128;맨체스터,53.481,-2.242;에든버러,55.953,-3.188;리버풀,53.408,-2.991
Europe/Dublin|아일랜드|더블린,53.35,-6.26
Europe/Lisbon|포르투갈|리스본,38.722,-9.139;포르투,41.158,-8.629
Europe/Paris|프랑스|파리,48.857,2.352;니스,43.71,7.262;리옹,45.764,4.836;마르세유,43.296,5.37
Europe/Madrid|스페인|마드리드,40.417,-3.704;바르셀로나,41.385,2.173;세비야,37.389,-5.984
Europe/Berlin|독일|베를린,52.52,13.405;뮌헨,48.135,11.582;프랑크푸르트,50.111,8.682;함부르크,53.551,9.994
Europe/Rome|이탈리아|로마,41.903,12.496;밀라노,45.464,9.19;베네치아=베니스,45.441,12.316;피렌체,43.77,11.256;나폴리,40.852,14.268
Europe/Vatican|바티칸|바티칸,41.902,12.453
Europe/Zurich|스위스|취리히,47.377,8.542;제네바,46.204,6.143;인터라켄,46.686,7.863
Europe/Vienna|오스트리아|빈=비엔나,48.208,16.373;잘츠부르크,47.809,13.055
Europe/Amsterdam|네덜란드|암스테르담,52.368,4.904
Europe/Brussels|벨기에|브뤼셀,50.85,4.352
Europe/Prague|체코|프라하,50.076,14.438
Europe/Budapest|헝가리|부다페스트,47.498,19.04
Europe/Warsaw|폴란드|바르샤바,52.23,21.012
Europe/Zagreb|크로아티아|자그레브,45.815,15.982
Europe/Athens|그리스|아테네,37.984,23.728;산토리니,36.393,25.461
Europe/Copenhagen|덴마크|코펜하겐,55.676,12.568
Europe/Stockholm|스웨덴|스톡홀름,59.329,18.069
Europe/Oslo|노르웨이|오슬로,59.914,10.752
Europe/Helsinki|핀란드|헬싱키,60.17,24.938
Atlantic/Reykjavik|아이슬란드|레이캬비크,64.147,-21.943
Europe/Kyiv|우크라이나|키이우=키예프,50.45,30.523
Europe/Moscow|러시아|모스크바,55.756,37.617;상트페테르부르크,59.939,30.316
Asia/Vladivostok|러시아|블라디보스토크,43.116,131.882
Africa/Cairo|이집트|카이로,30.044,31.236
Africa/Casablanca|모로코|카사블랑카,33.573,-7.59
Africa/Lagos|나이지리아|라고스,6.524,3.379
Africa/Nairobi|케냐|나이로비,-1.292,36.822
Africa/Johannesburg|남아프리카 공화국|요하네스버그,-26.204,28.047;케이프타운,-33.925,18.424
America/New_York|미국|뉴욕,40.713,-74.006;워싱턴 D.C.,38.907,-77.037;보스턴,42.36,-71.059;마이애미,25.762,-80.192;애틀랜타,33.749,-84.388;필라델피아,39.953,-75.165;올랜도,28.538,-81.379
America/Chicago|미국|시카고,41.878,-87.63;댈러스,32.777,-96.797;휴스턴,29.76,-95.37;오스틴,30.267,-97.743
America/Denver|미국|덴버,39.739,-104.99
America/Los_Angeles|미국|로스앤젤레스=LA=엘에이,34.052,-118.244;샌프란시스코,37.775,-122.419;시애틀,47.606,-122.332;라스베이거스,36.17,-115.14;샌디에이고,32.716,-117.161;새너제이=실리콘밸리,37.338,-121.886
America/Anchorage|미국|앵커리지=알래스카,61.218,-149.9
Pacific/Honolulu|미국|호놀룰루=하와이,21.307,-157.858
Pacific/Guam|미국|괌,13.444,144.794
Pacific/Saipan|미국|사이판,15.178,145.751
America/Toronto|캐나다|토론토,43.653,-79.383;몬트리올,45.502,-73.567;오타와,45.421,-75.697
America/Vancouver|캐나다|밴쿠버,49.283,-123.121
America/Mexico_City|멕시코|멕시코시티,19.433,-99.133
America/Cancun|멕시코|칸쿤,21.162,-86.852
America/Havana|쿠바|아바나,23.113,-82.366
America/Bogota|콜롬비아|보고타,4.711,-74.072
America/Lima|페루|리마,-12.046,-77.043
America/Santiago|칠레|산티아고,-33.449,-70.669
America/Argentina/Buenos_Aires|아르헨티나|부에노스아이레스,-34.604,-58.382
America/Sao_Paulo|브라질|상파울루,-23.551,-46.633;리우데자네이루,-22.907,-43.173
Australia/Sydney|오스트레일리아|시드니=호주,-33.869,151.209
Australia/Melbourne|오스트레일리아|멜버른,-37.814,144.963
Australia/Brisbane|오스트레일리아|브리즈번,-27.47,153.025;골드코스트,-28.017,153.4;케언스,-16.919,145.778
Australia/Perth|오스트레일리아|퍼스,-31.951,115.861
Pacific/Auckland|뉴질랜드|오클랜드,-36.848,174.763;퀸스타운,-45.031,168.663
Pacific/Fiji|피지|수바,-18.142,178.442`;

/** 도시: { name, region, lat, lon, zone, also: 별명 } */
export const PLACES = DATA.split('\n').flatMap((line) => {
  const [zone, region, cities] = line.split('|');
  return cities.split(';').map((c) => { const [names, lat, lon] = c.split(','), [name, ...also] = names.split('='); return { name, also, region, lat: +lat, lon: +lon, zone }; });
});
const POPULAR = { weather: '서울 부산 인천 대구 대전 광주 울산 제주', world: '서울 도쿄 베이징 싱가포르 두바이 파리 런던 뉴욕 로스앤젤레스 시드니' };
export const popular = (kind) => POPULAR[kind].split(' ').map((n) => PLACES.find((p) => p.name === n));

/** 이름이나 별명이 똑같은 도시. 나라 이름이면 대표 도시. */
export const named = (name) => PLACES.find((p) => p.name === name || p.also.includes(name)) ?? PLACES.find((p) => p.region === name);
/** 그 시간대의 지금 시각. */
export const timeAt = (zone, h24) => new Intl.DateTimeFormat('ko-KR', { timeZone: zone, hour: h24 ? '2-digit' : 'numeric', minute: '2-digit', hourCycle: h24 ? 'h23' : 'h12' }).format(new Date());
/** 날씨 도시와 세계 시각 도시. 예전 설정에는 세계 시각의 시간대만 있다. */
export function chosen(kind, s) {
  if (kind === 'weather') return { region: PLACES.find((p) => p.name === s.city && Math.abs(p.lat - s.latitude) < .5)?.region ?? s.city_region ?? '', name: s.city, lat: s.latitude, lon: s.longitude, zone: s.city_zone };
  return s.world_city ?? PLACES.find((p) => p.zone === s.world_zone) ?? PLACES[0];
}

/* ---------- 동네 ---------- */
const SHORT = [[/^(서울|부산|대구|인천|대전|울산)광역시|^서울특별시/, (m) => m.slice(0, 2)], [/^세종특별자치시 세종시/, () => '세종'], [/^전남광주통합특별시/, () => '전남광주'], [/^(강원|전북|제주)특별자치도/, (m) => m.slice(0, 2)], [/^(경상|전라|충청)([남북])도/, (m) => m[0] + m[2]], [/^경기도/, () => '경기'], [/시(?=[가-힣]+구$)/, () => '시 ']];
const shorten = (region) => SHORT.reduce((s, [re, to]) => s.replace(re, to), region);
let dongs = [];
/** 동네 자료는 도시를 고를 때 한 번만 읽는다. 시·군·구는 속한 동네의 가운데로 둔다. */
export const loadDongs = () => (loadDongs.once ??= import('./dong.js').then(({ default: text }) => {
  dongs = text.split('\n').flatMap((line) => {
    const [full, list] = line.split('|'), region = shorten(full);
    const all = list.split(';').map((d) => { const [name, lat, lon] = d.split(','); return { name, region, full, plain: plain(name), lat: +lat, lon: +lon, zone: 'Asia/Seoul' }; });
    const cut = region.lastIndexOf(' '), own = region.slice(cut + 1), mean = (k) => +(all.reduce((s, d) => s + d[k], 0) / all.length).toFixed(3);
    return cut < 0 ? all : [{ whole: true, name: own, region: region.slice(0, cut), full, plain: own, lat: mean('lat'), lon: mean('lon'), zone: 'Asia/Seoul' }, ...all];
  });
}));
/** '역삼1동'은 '역삼동'으로도, '종로1.2.3.4가동'은 '종로가동'으로도 찾는다. */
const plain = (name) => name.replace(/제?[\d.·,]+(?=[동가])/g, '');

/** 두 곳 사이의 거리(km). 가까운 곳끼리 견주는 데만 쓴다. */
export const apart = (a, b) => Math.hypot((a.lat - b.lat) * 111.2, (a.lon - b.lon) * 111.2 * Math.cos(a.lat * Math.PI / 180));
/** 좌표에서 가장 가까운 동네. 오차가 크면 시·군·구까지만, 우리나라 밖이면 가까운 도시로 답한다. */
export async function placeAt(spot) {
  await loadDongs();
  const closest = (list) => list.reduce((best, p) => { const far = apart(spot, p); return far < best.far ? { p, far } : best; }, { p: null, far: Infinity });
  const { p: dong, far } = closest(dongs.filter((d) => !d.whole));
  if (far < 25) return spot.accuracy > 1000 ? dongs.find((d) => d.whole && d.full === dong.full) ?? dong : dong;
  const town = closest(PLACES);
  // 이름은 가까운 도시를 빌리고, 날씨는 1km쯤으로 뭉갠 지금 자리의 것을 본다.
  const lat = +spot.lat.toFixed(2), lon = +spot.lon.toFixed(2);
  return town.far < 80 ? { ...town.p, lat, lon } : { name: '현재 위치', region: '', lat, lon, zone: Intl.DateTimeFormat().resolvedOptions().timeZone };
}

/** '강남 역삼동'처럼 지역을 앞에 붙여도 된다. 가장 뒤 낱말이 동네 이름이다. */
export function hood(query) {
  const typed = /[가-힣]/.test(query) ? query : toHangul(query);
  // 조합 중인 마지막 낱자는 아직 없는 글자로 본다.
  const words = typed.replace(/[ㄱ-ㅎㅏ-ㅣ]+$/, '').trim().split(/\s+/), name = words.pop();
  if (!name || !/^[가-힣]/.test(name)) return [];
  const rank = (d) => (d.name === name || d.plain === name ? 0 : d.name.startsWith(name) || d.plain.startsWith(name) ? 1 : name.length > 1 && d.name.includes(name) ? 3 : -1);
  return dongs.map((d) => [rank(d), d]).filter(([r, d]) => r >= 0 && words.every((w) => d.region.includes(w) || d.full.includes(w)))
    .sort((a, b) => a[0] - b[0] || a[1].name.length - b[1].name.length).map(([, d]) => d);
}

function cities(query) {
  const q = query.trim().replace(/(특별시|광역시|시)$/, (end, _, at) => (at > 1 ? '' : end));
  const best = (p) => Math.min(...[p.name, ...p.also].map((n) => score(n, q)).filter((s) => s >= 0), score(p.region, q) >= 0 ? 5000 : Infinity);
  return PLACES.map((p) => [best(p), p]).filter(([s]) => s < Infinity).sort((a, b) => a[0] - b[0]);
}
/** 앞이 맞는 도시, 동네, 가운데가 맞는 도시 차례로 보인다. */
export function near(query) {
  const found = cities(query), of = (test) => found.filter(([s]) => test(s)).map(([, p]) => p);
  return [...of((s) => s < 1000), ...hood(query), ...of((s) => s >= 1000)].slice(0, 40);
}

const asked = new Map();
/** 법정동(익선동, 백현동 등)과 리는 OpenStreetMap에서 찾는다. */
async function askHood(q) {
  const res = await fetch(`https://photon.komoot.io/api/?q=${encodeURIComponent(q)}&limit=10&bbox=124,33,132,39&osm_tag=place&osm_tag=boundary`);
  if (!res.ok) throw new Error(res.status);
  const last = q.split(/\s+/).pop();
  return ((await res.json()).features ?? []).filter(({ properties: p }) => p.countrycode === 'KR' && p.name?.includes(last)).map(({ properties: p, geometry }) => ({
    name: p.name, region: shorten([...new Set([p.state, p.city ?? p.county, p.district])].filter((v) => v && v !== p.name).join(' ')), lat: geometry.coordinates[1], lon: geometry.coordinates[0], zone: 'Asia/Seoul',
  }));
}
async function ask(name) {
  const res = await fetch(`https://geocoding-api.open-meteo.com/v1/search?name=${encodeURIComponent(name)}&count=10&language=ko`);
  if (!res.ok) throw new Error(res.status);
  return (await res.json()).results ?? [];
}
/** 온라인에서 더 찾는다. 산·공항은 빼고 큰 도시부터 보인다. */
export function far(query) {
  const q = query.trim();
  if (!asked.has(q)) {
    // 국내 도시는 '수원시'처럼 행정 이름이라야 나오는 곳이 많다.
    // 동·읍·면·리로 끝나면 우리나라 동네로 보고, 이름이 같은 북한 지명은 뺀다.
    const local = /[가-힣][동읍면리구]$/.test(q);
    const names = /[가-힣]$/.test(q) && !/[시군구읍면동]$/.test(q) ? [q, `${q}시`, `${q}군`] : [q];
    const world = Promise.all(names.map(ask)).then((lists) => lists.flat()
      .filter((r) => /^(PPL|ADM)/.test(r.feature_code) && r.timezone && (!local || r.country_code === 'KR'))
      .sort((a, b) => (b.population ?? 0) - (a.population ?? 0))
      .map((r) => ({ name: r.name, region: [r.admin1 === r.name ? '' : r.admin1, r.country].filter(Boolean).join(', '), lat: r.latitude, lon: r.longitude, zone: r.timezone })));
    // 한쪽 서비스가 멈춰도 다른 쪽 결과는 보여 준다.
    const found = Promise.allSettled([/[가-힣]/.test(q) ? askHood(q) : Promise.resolve([]), world]).then((both) => {
      if (both.some((r) => r.status === 'rejected')) asked.delete(q);
      if (both.every((r) => r.status === 'rejected')) throw both[0].reason;
      return both.flatMap((r) => r.value ?? []);
    });
    asked.set(q, found);
    found.catch(() => asked.delete(q));
  }
  return asked.get(q);
}
const base = (p) => plain(p.name).replace(/[시군]$/, '');
const same = (a, b) => { const far = Math.max(Math.abs(a.lat - b.lat), Math.abs(a.lon - b.lon)); return far < .005 || (far < (/[동읍면리가]$/.test(a.name) ? .03 : .15) && base(a) === base(b)); };
/** 이미 있는 도시와 겹치는 온라인 결과는 뺀다. */
export const join = (close, more) => more.reduce((out, p) => (out.some((o) => same(o, p)) ? out : [...out, p]), close);
