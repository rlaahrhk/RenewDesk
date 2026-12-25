// 데모에 쓰는 예시 자료. 실제 사용자 정보가 아니다.
const now=Date.now(), sec=now/1000|0;
const I=(n)=>`ic/${n}.png`;
const app=(id,name,win=0,active=false)=>({id,name,icon:I(id),active,windows:Array(win).fill(1)});
const NAMES={edge:'Microsoft Edge',explorer:'파일 탐색기',discord:'Discord',spotify:'Spotify',terminal:'터미널',notepad:'메모장',settings:'설정',calc:'계산기',photos:'사진',outlook:'Outlook',teams:'Microsoft Teams',store:'Microsoft Store',paint:'그림판',snip:'캡처 도구',clock:'시계',player:'미디어 플레이어',weather:'날씨',steam:'Steam'};
const svg=(s)=>'data:image/svg+xml,'+encodeURIComponent(s);
// 곡 이름, 가수, 앨범 그림은 모두 데모용으로 지어낸 것이다.
const art=svg('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200"><defs><linearGradient id="g" x2="0" y2="1"><stop stop-color="#23356f"/><stop offset=".6" stop-color="#d8799b"/><stop offset="1" stop-color="#f7bf7d"/></linearGradient></defs><rect width="200" height="200" fill="url(#g)"/><circle cx="132" cy="96" r="30" fill="#ffe9c4"/><path d="M0 150 60 112l44 30 40-22 56 36v44H0z" fill="#1b2450"/></svg>');
const art2=svg('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 200 200"><rect width="200" height="200" fill="#0f5c63"/><circle cx="100" cy="112" r="78" fill="#17858a"/><circle cx="100" cy="112" r="54" fill="#35b3a6"/><circle cx="100" cy="112" r="30" fill="#ffe27a"/><path d="M0 128q25-16 50 0t50 0 50 0 50 0v72H0z" fill="#0b3f4c"/><path d="M0 156q25-14 50 0t50 0 50 0 50 0v44H0z" fill="#08303b"/></svg>');
const songs=[{title:'새벽 산책',artist:'하루',album:'느린 계절',art,duration:214000},{title:'파도 정거장',artist:'하루',album:'여름 끝',art:art2,duration:187000}];
let r=7; const rnd=()=>(r=r*16807%2147483647)/2147483647;
const days=Array.from({length:365},(_,i)=>rnd()<.2&&i<350?0:Math.floor(rnd()*rnd()*15)+1), levels=days.map(d=>d?Math.min(4,Math.ceil(d/3.5)):0);
const gh=(name,stars,pulls,state,check,ago)=>({name,url:'',stars,pulls,pushed:sec-ago,state,check});
const pull=(title,repo,number,ago)=>({title,repo,number,url:'',draft:false,updated:sec-ago});
const github={login:'haneul',url:'',total:days.reduce((a,b)=>a+b),first:new Date(now-364*864e5).toISOString().slice(0,10),days,levels,stars:128,
 repos:[gh('haneul/notes',84,2,'pass',null,1500),gh('haneul/weather-map',44,1,'run','build',300)],review:{count:1,items:[pull('검색 결과 정렬 수정','haneul/notes',42,3600)]},mine:{count:1,items:[pull('지도 확대 단추 추가','haneul/weather-map',18,7200)]},at:sec-30};
const lim=(percent,minutes,left)=>({percent,minutes,resets_at:sec+left});
const widgets={claude:{plan:'pro',limits:[lim(32,300,9000),lim(41,10080,320000)]},codex:{plan:'plus',limits:[lim(18,300,12000),lim(27,10080,410000)]},github};
const buds={name:'Galaxy Buds3 Pro',left:92,right:88,case:74,single:null};
const N=(id,app,title,body,ago,buttons=[])=>({id,app,name:NAMES[app],title,body,at:now-ago,picture:null,buttons});
const tray=['discord','steam','spotify'].map(id=>({id,tip:NAMES[id],image:I(id)}));
const apps=[app('explorer','파일 탐색기',1),app('edge','Microsoft Edge',2,true),app('terminal','터미널',1),app('discord','Discord',1),app('spotify','Spotify',1),app('notepad','메모장'),app('photos','사진')];
const rec=(name,ic,m)=>({name,path:name,at:now-m*6e4,icon:I(ic)});
const mini=(bg,bar,body)=>svg(`<svg xmlns="http://www.w3.org/2000/svg" width="404" height="244" viewBox="0 0 404 244"><rect width="404" height="244" fill="${bg}"/><rect width="404" height="26" fill="${bar}"/>${body}</svg>`);
const lines=(x,y,ws,c,h=8,g=17)=>ws.map((v,i)=>`<rect x="${x}" y="${y+i*g}" width="${v}" height="${h}" rx="${h/2}" fill="${c}"/>`).join('');
const wins=[['edge','제주 여행 코스 - Edge',mini('#fff','#e8ecf2',`<rect x="24" y="44" width="356" height="86" rx="8" fill="#9cc7e8"/><path d="M24 130v-24l80-34 70 40 90-52 116 70z" fill="#4d8f7c"/>${lines(24,148,[210,330,300,250],'#cdd3dc')}`)],
['explorer','사진',mini('#fafafa','#e9eef6',`<rect y="26" width="92" height="218" fill="#eef1f6"/>${lines(14,46,[60,50,64,44],'#c3cad6')}`+[0,1,2,3,4,5].map(i=>`<rect x="${112+(i%3)*94}" y="${44+(i/3|0)*92}" width="80" height="74" rx="6" fill="${['#f2b48c','#8fb8e8','#a9d3b0','#d3a8df','#f0d27f','#8ccbd0'][i]}"/>`).join(''))],
['terminal','터미널',mini('#14161c','#22252e',`${lines(20,44,[150],'#7fd6a0')}${lines(20,61,[260,220,300],'#8a90a0')}${lines(20,118,[130],'#7fd6a0')}${lines(20,135,[280,190],'#8a90a0')}`)],
['notepad','회의 메모.txt - 메모장',mini('#fff','#f0f0f0',lines(24,46,[120,300,280,320,0,260,310,180],'#c5c8ce'))],
['spotify','새벽 산책 - 하루',mini('#121212','#000',`<image href="${art}" x="24" y="46" width="96" height="96"/>${lines(140,66,[190,120],'#e6e6e6',12,28)}${lines(24,166,[356,330,350],'#3a3a3a',12,24)}`)],
['discord','작업실 - Discord',mini('#313338','#1e1f22',`<rect y="26" width="52" height="218" fill="#1e1f22"/><rect x="52" y="26" width="92" height="218" fill="#2b2d31"/>${lines(66,48,[60,50,64,40],'#5c5f68')}${lines(196,54,[80,170,60,140,90,160],'#6d717c',8,28)}${[0,1,2].map(i=>`<circle cx="172" cy="${66+i*56}" r="13" fill="${['#e79ab3','#8fb0f0','#a5d6a0'][i]}"/>`).join('')}`)]];
