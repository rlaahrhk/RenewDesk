// 데모에 쓰는 예시 자료. 실제 사용자 정보가 아니다.
const now=Date.now(), sec=now/1000|0;
const I=(n)=>`ic/${n}.png`;
const app=(id,name,windows=[],active=false)=>({id,name,icon:I(id),active,windows});
const NAMES={edge:'Microsoft Edge',explorer:'파일 탐색기',discord:'Discord',spotify:'Spotify',terminal:'터미널',notepad:'메모장',settings:'설정',calc:'계산기',photos:'사진',outlook:'Outlook',teams:'Microsoft Teams',store:'Microsoft Store',paint:'그림판',snip:'캡처 도구',clock:'시계',player:'미디어 플레이어',weather:'날씨',steam:'Steam'};
const svg=(s)=>'data:image/svg+xml,'+encodeURIComponent(s);
// 곡 이름과 가수는 실제 곡이고, 앨범 그림은 원본 대신 데모용으로 새로 그린 것이다.
const art=svg('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200"><defs><pattern id="p" width="40" height="40" patternUnits="userSpaceOnUse"><rect width="40" height="40" fill="#fff6ee"/><path d="M0 0h20v40H0z" fill="#d8293f" fill-opacity=".55"/><path d="M0 0h40v20H0z" fill="#d8293f" fill-opacity=".55"/></pattern></defs><rect width="200" height="200" fill="url(#p)"/><circle cx="100" cy="104" r="68" fill="#fff6ee"/><g fill="none" stroke="#2f7d55" stroke-width="15" stroke-linecap="round"><circle cx="100" cy="104" r="50"/><circle cx="100" cy="104" r="50" stroke="#4fa273" stroke-width="7" stroke-dasharray="2 13"/></g><g fill="#f6c445"><circle cx="54" cy="86" r="6"/><circle cx="60" cy="133" r="6"/><circle cx="140" cy="133" r="6"/><circle cx="146" cy="86" r="6"/><path d="m100 82 6.500 14 15.500 1.800-11.500 10.500 3.100 15.300-13.600-7.700-13.600 7.700 3.100-15.300L78 97.800l15.500-1.800z"/></g><path d="M96 58 60 36q-8 22 2 42zM104 58l36-22q8 22-2 42zM94 62 78 98l12-3 6 8 6-38zM106 62l16 36-12-3-6 8-6-38z" fill="#b81730"/><rect x="88" y="48" width="24" height="22" rx="8" fill="#e33a50"/></svg>');
const art2=svg(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200"><defs><linearGradient id="n" x2="0" y2="1"><stop stop-color="#0a1238"/><stop offset=".62" stop-color="#2b3f93"/><stop offset="1" stop-color="#8d7fd0"/></linearGradient></defs><rect width="200" height="200" fill="url(#n)"/><g fill="none" stroke-linecap="round">${[22,36,50,64,80,96,112,130,148].map((r,i)=>`<circle cx="138" cy="62" r="${r}" stroke="${['#fff','#ffe9a8','#a9c8ff'][i%3]}" stroke-width="${i%2?1.4:2.2}" stroke-opacity="${.9-i*.06}" pathLength="360" stroke-dasharray="${46+i*7} ${50-i*3} ${24+i*4} 60" stroke-dashoffset="${i*47}"/>`).join('')}</g><path d="m138 42 5 15 15 5-15 5-5 15-5-15-15-5 15-5z" fill="#fff3c4"/><path d="M0 164q34-22 70-8t66-6 64 2v48H0z" fill="#141b4a"/><path d="M0 184q50-16 100-4t100-6v26H0z" fill="#0a0f30"/></svg>`);
const songs=[{title:'FANFARE!',artist:'StelLive',album:'Our Little Christmas',art,duration:160000},{title:'STAR TRAIL',artist:'StelLive',album:'STAR TRAIL',art:art2,duration:225000}];
let r=7; const rnd=()=>(r=r*16807%2147483647)/2147483647;
const days=Array.from({length:365},(_,i)=>rnd()<.2&&i<350?0:Math.floor(rnd()*rnd()*15)+1), levels=days.map(d=>d?Math.min(4,Math.ceil(d/3.5)):0);
const gh=(name,stars,pulls,state,check,ago)=>({name,url:'',stars,pulls,pushed:sec-ago,state,check});
const pull=(title,repo,number,ago)=>({title,repo,number,url:'',draft:false,updated:sec-ago});
const github={login:'chiko',url:'',total:days.reduce((a,b)=>a+b),first:new Date(now-364*864e5).toISOString().slice(0,10),days,levels,stars:128,
 repos:[gh('chiko/notes',84,2,'pass',null,1500),gh('chiko/weather-map',44,1,'run','build',300)],review:{count:1,items:[pull('검색 결과 정렬 수정','chiko/notes',42,3600)]},mine:{count:1,items:[pull('지도 확대 단추 추가','chiko/weather-map',18,7200)]},at:sec-30};
const lim=(percent,minutes,left)=>({percent,minutes,resets_at:sec+left});
const widgets={claude:{plan:'pro',limits:[lim(32,300,9000),lim(41,10080,320000)]},codex:{plan:'plus',limits:[lim(18,300,12000),lim(27,10080,410000)]},github};
const buds={name:'Galaxy Buds3 Pro',left:92,right:88,case:74,single:null};
// Discord 알림에 나오는 프로필 사진. 6장이 반복되는 움직이는 그림이다.
const face='face.svg';
const N=(id,app,title,body,ago,buttons=[],picture=null)=>({id,app,name:NAMES[app],title,body,at:now-ago,picture,buttons});
const tray=['discord','steam','spotify'].map(id=>({id,tip:NAMES[id],image:I(id)}));
// 앱 아이콘에 다는 안 읽은 수
const badge=(n)=>svg(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="8" fill="#e5484d"/><text x="8" y="11.8" text-anchor="middle" font-family="Segoe UI,sans-serif" font-weight="700" font-size="11" fill="#fff">${n}</text></svg>`);
// 창 번호는 아래 wins의 순서(1부터)다.
const apps=[app('explorer','파일 탐색기',[2]),app('edge','Microsoft Edge',[1,7],true),app('terminal','터미널',[3]),{...app('discord','Discord',[6]),badge:badge(2)},app('spotify','Spotify',[5]),app('notepad','메모장',[4]),app('photos','사진')];
const rec=(name,ic,m)=>({name,path:name,at:now-m*6e4,icon:I(ic)});
const mini=(bg,bar,body)=>svg(`<svg xmlns="http://www.w3.org/2000/svg" width="404" height="244" viewBox="0 0 404 244"><rect width="404" height="244" fill="${bg}"/><rect width="404" height="26" fill="${bar}"/>${body}</svg>`);
const lines=(x,y,ws,c,h=8,g=17)=>ws.map((v,i)=>`<rect x="${x}" y="${y+i*g}" width="${v}" height="${h}" rx="${h/2}" fill="${c}"/>`).join('');
const wins=[['edge','제주 여행 코스 - Edge',mini('#fff','#e8ecf2',`<rect x="24" y="44" width="356" height="86" rx="8" fill="#9cc7e8"/><path d="M24 130v-24l80-34 70 40 90-52 116 70z" fill="#4d8f7c"/>${lines(24,148,[210,330,300,250],'#cdd3dc')}`)],
['explorer','사진',mini('#fafafa','#e9eef6',`<rect y="26" width="92" height="218" fill="#eef1f6"/>${lines(14,46,[60,50,64,44],'#c3cad6')}`+[0,1,2,3,4,5].map(i=>`<rect x="${112+(i%3)*94}" y="${44+(i/3|0)*92}" width="80" height="74" rx="6" fill="${['#f2b48c','#8fb8e8','#a9d3b0','#d3a8df','#f0d27f','#8ccbd0'][i]}"/>`).join(''))],
['terminal','터미널',mini('#14161c','#22252e',`${lines(20,44,[150],'#7fd6a0')}${lines(20,61,[260,220,300],'#8a90a0')}${lines(20,118,[130],'#7fd6a0')}${lines(20,135,[280,190],'#8a90a0')}`)],
['notepad','회의 메모.txt - 메모장',mini('#fff','#f0f0f0',lines(24,46,[120,300,280,320,0,260,310,180],'#c5c8ce'))],
['spotify','FANFARE! - StelLive',mini('#121212','#000',`<image href="${art}" x="24" y="46" width="96" height="96"/>${lines(140,66,[190,120],'#e6e6e6',12,28)}${lines(24,166,[356,330,350],'#3a3a3a',12,24)}`)],
['discord','작업실 - Discord',mini('#313338','#1e1f22',`<rect y="26" width="52" height="218" fill="#1e1f22"/><rect x="52" y="26" width="92" height="218" fill="#2b2d31"/>${lines(66,48,[60,50,64,40],'#5c5f68')}${lines(196,54,[80,170,60,140,90,160],'#6d717c',8,28)}${[0,1,2].map(i=>`<circle cx="172" cy="${66+i*56}" r="13" fill="${['#e79ab3','#8fb0f0','#a5d6a0'][i]}"/>`).join('')}`)],
['edge','감자 수프 만들기 - Edge',mini('#fff','#e8ecf2',`<rect x="24" y="44" width="150" height="150" rx="10" fill="#f3d9a4"/><circle cx="99" cy="119" r="56" fill="#fff"/><circle cx="99" cy="119" r="44" fill="#eeb04f"/><path d="M80 112q12-14 24 0t22-2" fill="none" stroke="#fff3d6" stroke-width="6" stroke-linecap="round"/>${lines(194,50,[170],'#59606e',12)}${lines(194,80,[186,160,176,120,0,150,170],'#cdd3dc')}`)]];
// 시간별 예보는 이번 시간부터, 주간 예보는 오늘 0시(서울)부터 채운다.
const midnight=Math.floor((sec+32400)/86400)*86400-32400, hours=Array.from({length:30},(_,i)=>(sec/3600|0)*3600+i*3600), hourOf=(t)=>((t+32400)/3600|0)%24;
const forecast={timezone:'Asia/Seoul',current:{temperature_2m:4,apparent_temperature:1,relative_humidity_2m:48,wind_speed_10m:2.4,weather_code:1,is_day:1},
 hourly:{time:hours,temperature_2m:hours.map(t=>Math.round(2-5*Math.cos((hourOf(t)-3)/12*Math.PI))),weather_code:hours.map((_,i)=>i<5?1:i<11?3:i<17?71:2),is_day:hours.map(t=>+(hourOf(t)>7&&hourOf(t)<18)),precipitation_probability:hours.map((_,i)=>i<5?0:i<11?20:i<17?70:10)},
 daily:{time:Array.from({length:7},(_,i)=>midnight+i*86400),weather_code:[1,71,3,0,2,61,1],temperature_2m_max:[7,3,4,6,8,9,7],temperature_2m_min:[-3,-4,-6,-4,-1,2,-2],precipitation_probability_max:[20,70,20,0,10,60,10]}};
// 시스템 사용률 카드에 나오는 프로그램 순위
const prog=(ic,value,count=1)=>({name:NAMES[ic],icon:I(ic),value,count}), MB=2**20, GB=2**30;
const programs=()=>{const v=(n)=>n*(.85+Math.random()*.3), sort=(l)=>l.sort((a,b)=>b.value-a.value);return {cores:16,memory_used:15.1*GB,memory_total:32*GB,drive:'C:',disk_free:412*GB,
 cpu:sort([prog('edge',v(7.2),14),prog('discord',v(4.1),6),prog('spotify',v(2.4),5),prog('explorer',v(1.3)),prog('terminal',v(.7),2)]),
 gpu:sort([prog('edge',v(9.5),14),prog('discord',v(4.6),6),prog('spotify',v(1.6),5),prog('photos',v(.8))]),
 memory:sort([prog('edge',2.4*GB,14),prog('discord',780*MB,6),prog('spotify',420*MB,5),prog('photos',260*MB),prog('explorer',190*MB)]),
 disk:sort([prog('edge',v(3.8*MB),14),prog('spotify',v(1.4*MB),5),prog('explorer',v(.6*MB))])}};
// 치지직 위젯에 나오는 스트리머. 이름, 그림, 방송 제목은 모두 지어낸 것이다.
const chan=(id,name,bg,ink)=>({id,name,image:svg(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 80 80"><rect width="80" height="80" fill="${bg}"/><path d="M20 36 24 16l14 12h4l14-12 4 20" fill="#fff"/><ellipse cx="40" cy="48" rx="24" ry="21" fill="#fff"/><g fill="${ink}"><circle cx="31" cy="46" r="3.500"/><circle cx="49" cy="46" r="3.500"/><path d="M36 53q4 5 8 0z"/></g></svg>`)+'#'});
const chans=[chan('c1','뿡댕이','#f5b84b','#5a3a10'),chan('c2','피엔나','#8fb0f0','#1d2f5e'),chan('c3','아르냥','#a5d6a0','#22502a'),chan('c4','치코','#e79ab3','#5e1f36')];
const stream=(i,title,category,minutes,viewers)=>({...chans[i],title,category,since:now-minutes*6e4,viewers});
const lives=[stream(0,'오늘은 새 게임 첫 도전!','종합 게임',0,412),stream(1,'그림 그리면서 이야기해요','저스트 채팅',134,1286)];
const chzzk=(n)=>({step:'ok',link:'',live:lives.slice(-n),all:chans});
// 앱 아이콘을 우클릭하면 나오는 점프 목록
const jump=(name,ic='edge')=>({key:name,name,tip:name,icon:I(ic)});
const jumps=()=>({groups:[{kind:'pinned',name:'고정됨',items:[jump('제주 여행 코스')]},{kind:'recent',name:'최근 항목',items:[jump('오늘의 날씨'),jump('주말 전시 안내'),jump('파스타 만드는 법')]},{kind:'tasks',name:'작업',items:[jump('새 창'),jump('새 InPrivate 창')]}],pinned:true,file:true,end:true,zoomed:false,iconic:false,sizable:true});

// 가사 자리에 흐르는 글. 실제 노래 가사가 아니라 기능을 설명하는 문장이다.
const words=['지금 부르는 가사가 여기에 나옵니다','노래에 맞춰 한 줄씩 넘어가고','바 위의 음악 위젯에도 함께 보입니다','지나간 줄로 돌아가고 싶다면','그 줄을 눌러 다시 들어 보세요','♪'];
const stamp=(s)=>`[${String(s/60|0).padStart(2,'0')}:${(s%60).toFixed(2).padStart(5,'0')}]`;
const lyric=(trackName,artistName,seconds)=>({trackName,artistName,duration:seconds,instrumental:false,plainLyrics:'',syncedLyrics:Array.from({length:seconds/1.8|0},(_,i)=>stamp(i*1.8)+words[i%words.length]).join('\n')});
