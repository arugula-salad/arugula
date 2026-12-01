import {interpolateZoom} from 'd3-interpolate';
import {easeCubicInOut,easeQuadInOut,easeSinInOut,easeCubicOut} from 'd3-ease';
import {timeline,views,layers,duration} from './timeline.js';
const $=id=>document.getElementById(id);
const clamp=x=>Math.max(0,Math.min(1,x));
const ramp=(t,start,length=.3)=>clamp((t-start)/length);
function avatar(name){
 const colors={ruth:'#d75b97',eli:'#d5a345',hannah:'#8571dd',owen:'#35bcb5'};
 let seed=[...name].reduce((h,c)=>(h*31+c.charCodeAt(0))>>>0,7),rects='';
 for(let y=0;y<5;y++)for(let x=0;x<3;x++){seed=(Math.imul(seed,1664525)+1013904223)>>>0;if(seed&0x80000000){rects+=`<rect x="${x}" y="${y}" width="1" height="1"/>`;if(x<2)rects+=`<rect x="${4-x}" y="${y}" width="1" height="1"/>`;}}
 return `<svg class="avatar" viewBox="0 0 5 5" aria-label="${name}" fill="${colors[name]}">${rects}</svg>`;
}
const ids=['map','doc','board','work','pr','site'];
ids.forEach((id,i)=>{const e=document.createElement('section');e.id=id;e.className='layer';e.style.width=layers[i].w+'px';e.style.height=layers[i].h+'px';e.style.zIndex=i;$('world').append(e);});
$('map').innerHTML=`<h1>Acme</h1><div class="members">${['ruth','eli','hannah','owen'].map(avatar).join('')}</div><div class="region" style="left:120px;top:250px">Docs</div><div class="region" style="left:1160px;top:250px">Boards</div><div class="region" style="left:120px;top:840px">Machines</div><div class="region" style="left:1600px;top:840px">Chat</div><svg style="position:absolute;inset:0;width:2400px;height:1350px"><path d="M 405 500 H 1020 Q 1070 500 1070 450 V 410 H 1160" fill="none" stroke="#35cebc" stroke-opacity=".25" stroke-width="2" stroke-dasharray="7 8"/></svg><div id="doc-ring" style="position:absolute;left:118px;top:308px;width:289px;height:384px;border:2px solid var(--accent);border-radius:8px"></div>${['Pricing ideas','Onboarding notes'].map((n,i)=>`<div class="maptile" style="left:${460+i*330}px;top:310px;width:285px;height:380px"><h3>${n}</h3><div class="paperlines"></div></div>`).join('')}${['Launch 2.4','Mobile checkout'].map((n,i)=>`<div class="maptile" style="left:1160px;top:${310+i*240}px;width:1000px;height:200px"><h3>▦ ${n}</h3><div class="bar"><i></i></div><p class="muted">Next　　Doing　　Review　　Done</p></div>`).join('')}${['ruth-laptop','eli-laptop','hannah-laptop','build-box'].map((n,i)=>`<div class="maptile" style="left:${120+i*350}px;top:900px;width:320px;height:230px"><h3>${n}</h3><small>${i===2?'◉ working':'○ idle'}</small><div class="minipanes"><i><code>~/shop $<br>npm test<br>✓ 14 passed<br>█</code></i><i><code>~/shop $<br>git status<br>on main<br>clean</code></i></div></div>`).join('')}<div class="maptile" style="left:1600px;top:900px;width:560px;height:230px"><h3># general</h3><p>ruth <small>2.4 freeze is Tuesday</small></p><p>eli <small>search cache PR is up</small></p><p>owen <small>nice</small></p></div>`;
$('doc').innerHTML=`<h1>Launch plan: 2.4</h1><div class="byline muted">${avatar('ruth')}　ruth · Dec 1</div><hr><h2>What ships</h2><ul><li><b>Saved carts</b>: a cart outlives the session, for 30 days.</li><li><b id="highlight">Faster search</b>: results cached per catalog version.</li><li><b>Refunds</b> from the order page, no support ticket.</li></ul><div class="embed-frame" id="embed">▦ Launch 2.4 · board</div><div class="doc-lower"><h2>Risks</h2><table><tr><th>Risk</th><th>Owner</th><th>Plan</th></tr><tr><td>Orders migration locks the table</td><td>eli</td><td>Backfill in batches; switch reads behind a flag</td></tr><tr><td>Search cache serves stale prices</td><td>hannah</td><td>Key by catalog version; drop on publish</td></tr></table><h2>Timeline</h2><ol><li>Freeze on Tuesday.</li><li>Staging soak Wednesday and Thursday.</li><li>Release Friday morning, notes the same hour.</li></ol></div>`;
const row=(n,title,sub,extra='')=>`<div class="row" ${n===5?'id="search-card"':''}><div class="id">${n>6?'✓':'○'} #${n}</div><div>${title}</div><small>${sub}</small>${extra}</div>`;
$('board').innerHTML=`<div class="board-header"><h1><span style="color:#8bdc6a;font:32px Arimo">■</span> Launch 2.4</h1><div class="boardcount">2/8</div><p class="goal">Shoppers can save carts and find products fast.<br>The 2.4 release goes out with notes.</p><div class="bar"><i id="progress"></i></div><div class="stats" id="stats">25% · 2 of 8 done · 1 proven · 1 in review</div></div><div class="lanes"><div class="lane"><div class="lane-head"><span class="pill">⌄ Next</span>3</div>${row(1,'Saved carts survive a sign-out','no agent yet')}${row(2,'Rate-limit the public search API','no agent yet')}${row(3,'Dark mode for the order page','no agent yet')}</div><div class="lane"><div class="lane-head"><span class="pill">⌄ Doing</span>2</div>${row(4,'Orders money columns',"eli’s agent · working")}${row(5,'Cache product search',`${avatar('hannah')} hannah’s agent · <span class="teal">◉ working</span>`)}</div><div class="lane"><div class="lane-head"><span class="pill">⌄ Review</span>1</div>${row(6,'Node 22 in CI','PR acme/shop#482 · open')}</div><div class="lane"><div class="lane-head"><span class="pill">⌄ Done</span>2 · 1 proven</div>${row(7,'Release notes for 2.4','closed · proven')}${row(8,'Per-route auth','closed')}</div></div><div class="preview-border"></div>`;
const tools=['Read src/search/products.ts','Grep &quot;facetCounts&quot;','Edit src/search/cache.ts　<span class="green">+38</span>','Edit src/search/products.ts　<span class="green">+6 −2</span>','$ npm test -- search'];
const terminalLines=['hannah@hannah-laptop:~/src/shop$ npm test -- search','',' RUN  search','✓ src/search/cache.test.ts (6 tests) 12ms','  ✓ caches by catalog version','✓ src/search/products.test.ts (5 tests) 18ms','  ✓ returns facets from cache','✓ src/search/publish.test.ts (3 tests) 9ms','  ✓ drops the cache on publish','','Test Files 3 passed (3)','Tests 14 passed (14)','Duration 1.84s','','hannah@hannah-laptop:~/src/shop$ <i class="cursor"></i>'];
$('work').innerHTML=`<div class="pane agent"><header>✻ Claude · hannah-laptop · ~/src/shop <span>◉ working</span></header><div class="transcript"><div class="bubble">Product search is slow on big catalogs. Cache the results.</div><p class="thought">The query is fine; it’s the facet counts. Cache results per catalog version.</p>${tools.map((s,i)=>`<div class="tool" id="tool-${i}">${s}<span id="tool-state-${i}">✓ completed</span></div>`).join('')}<div class="tool-output" id="tool-output">✓ caches by catalog version<br>✓ drops the cache on publish<br>✓ returns facets from cache<br>Tests 14 passed (14)</div><div id="final-message">Search results are cached per catalog version and dropped on publish. Opened acme/shop#483.</div></div></div><div class="pane terminal"><header>hannah@hannah-laptop: ~/src/shop</header><pre>${terminalLines.map((s,i)=>`<span class="terminal-line ${i>2&&i<13?'green':''}" id="terminal-${i}">${s}</span>`).join('')}</pre></div>`;
$('pr').innerHTML=`<span class="pr-id">acme/shop#483</span><span class="pill" id="open">open</span><h1>Cache product search results</h1><p class="muted">hannah wants to merge <code>cache-search</code> into <code>main</code></p><p><span class="green">+212</span> −18 · 6 files</p><div id="check-dots" aria-label="Five checks">${Array.from({length:5},(_,i)=>`<i id="check-dot-${i}"></i>`).join('')}</div><h3>Checks</h3>${['build','unit tests','e2e (chromium)','lint','typecheck'].map((s,i)=>`<div class="check">${s}<span id="check-${i}"></span></div>`).join('')}<div class="merge-row"><button id="merge">Merge</button><span class="pill merged-pill" id="merged-row">✓ Merged</span></div><span class="pill merged-pill" id="merged">✓ Merged</span><div id="deploy">● Deployed to shop.acme.example</div><div id="deploy-frame"></div>`;
const names=['Trail Runner 2','Road Lite','Tempo 9','Cloud Stride','Ridge Run','Everyday Pace','Track Air','Forest Runner'];
const colors=['#6a8c70','#d6a46f','#7896ac','#bd7b76','#a698b8','#c1b16f','#649e96','#7d868b'];
$('site').innerHTML=`<div class="browser"><i></i><i></i><i></i><div class="address">https://shop.acme.example/search?q=running+shoes</div></div><div class="shop"><header>Acme Shop <small>New arrivals　　Running　　Your cart (0)</small></header><div class="searchbox">⌕　<span id="query"></span></div><div class="meta" id="meta">24 results · 38 ms　<span class="pill">cached</span></div><div class="products">${names.map((n,i)=>`<article class="product" id="product-${i}"><svg viewBox="0 0 300 190"><ellipse cx="152" cy="149" rx="110" ry="9" fill="#ccd5cd"/><path d="M47 118 Q66 110 83 58 L110 70 L139 93 Q165 101 185 108 L248 124 Q262 131 251 144 L55 144 Q34 139 47 118Z" fill="${colors[i]}"/><path d="M46 131 Q135 145 254 132 L252 145 Q147 160 49 145Z" fill="#fff"/><path d="M93 76 L132 105 M104 78 L144 108 M116 86 L156 111" stroke="#f1f4ef" stroke-width="5"/><path d="M164 116 L207 125 L176 131 L143 113" fill="#fff" opacity=".65"/></svg><p>${n}<b>$${[128,98,115,140,132,88,110,124][i]}</b><small>Running · ${['Moss','Sand','Slate','Clay'][i%4]}</small></p></article>`).join('')}</div></div>`;
// Every camera interpolation is in the closest common ancestor's coordinates.
function inAncestor(v,ancestor){let {cx,cy,width,level}=v;while(level!==ancestor){const l=layers[level];cx=l.x+cx*l.s;cy=l.y+cy*l.s;width*=l.s;level=l.parent;}return [cx,cy,width];}
function common(a,b){const ancestors=new Set();for(let n=a;n!==null;n=layers[n].parent)ancestors.add(n);while(!ancestors.has(b))b=layers[b].parent;return b;}
function camera(t){
 const segment=timeline.find(s=>t<s.to)||timeline.at(-1);
 const u=clamp((t-segment.from)/(segment.to-segment.from));
 if(segment.hold){const v=views[segment.hold];return {...v,width:v.width/(segment.hold==='map'?1:1+.03*easeSinInOut(u))};}
 const [a,b]=segment.move.map(n=>views[n]);
 const level=common(a.level,b.level);
 const start=inAncestor({...a,width:a.width/1.03},level),end=inAncestor(b,level);
 if(segment.id==='L'){
  // A constant rate in log(width), eased only at the ends of the five-second move.
  // Keep P (the shipped final-view center) on screen throughout the pull-back.
  // Its screen position interpolates from screen center to its end-card position.
  const eased=easeQuadInOut(u);
  const width=start[2]*Math.exp(Math.log(end[2]/start[2])*eased);
  const px=960+eased*(start[0]-end[0])*1920/end[2];
  const py=540+eased*(start[1]-end[1])*1920/end[2];
  return {level,cx:start[0]-(px-960)*width/1920,cy:start[1]-(py-540)*width/1920,width};
 }
 const [cx,cy,width]=interpolateZoom(start,end)(easeCubicInOut(u));
 return {level,cx,cy,width};
}
// Compute in JS doubles; the browser receives a single, flat matrix per layer.
function transform(i,cam){const ancestor=common(i,cam.level);const origin=inAncestor({level:i,cx:0,cy:0,width:1},ancestor);const c=inAncestor(cam,ancestor);const scale=1920*origin[2]/c[2];return {scale,x:960+(origin[0]-c[0])*1920/c[2],y:540+(origin[1]-c[1])*1920/c[2]};}
function opacity(id,v){$(id).style.opacity=v;}
const crumbNames=['Acme','Launch plan: 2.4','Launch 2.4','#5 Cache product search','acme/shop#483','shop.acme.example'];
function depthAt(t){const cam=camera(t);let d=0;for(let i=1;i<layers.length;i++){if(transform(i,cam).scale*layers[i].w>=960)d=i;}return d;}
// Find threshold crossings once. HUD state is still a pure function of requested time.
const crossings=[];let last=depthAt(0);for(let t=1/120;t<=duration;t+=1/120){const d=depthAt(t);if(d!==last){crossings.push({t,from:last,to:d});last=d;}}
// Nearby crossings share one swap: fade the visible old path out once, then
// fade only the newest path in after the last crossing. Never draw two paths.
const pathSwaps=[];
for(const crossing of crossings){
 const previous=pathSwaps.at(-1);
 if(previous&&crossing.t-previous.last<.3){previous.last=crossing.t;previous.to=crossing.to;}
 else pathSwaps.push({...crossing,last:crossing.t});
}
window.renderFrame=function(t){t=Math.max(0,Math.min(duration,t));const cam=camera(t);const work=ramp(t,15,.4),deploy=ramp(t,20.1,.3);
 ids.forEach((id,i)=>{const tr=transform(i,cam),l=layers[i],e=$(id);const visible=tr.scale*l.w>=2&&tr.x<1920&&tr.y<1080&&tr.x+tr.scale*l.w>0&&tr.y+tr.scale*l.h>0;e.style.display=visible?'block':'none';e.style.transform=`matrix(${tr.scale},0,0,${tr.scale},${tr.x},${tr.y})`;e.style.opacity=i===4?work:i===5?work*deploy:1;});
 $('highlight').style.backgroundSize=`${100*easeCubicOut(ramp(t,.8,.5))}% 3px`;
 // Highlights retire by the child hold even when a tall child fits below 90% width.
 const slotHighlight=(child,amount)=>amount*(1-clamp((transform(child,cam).scale*layers[child].w/1920-.5)/.4))*(1-ramp(t,[0,0,4.6,12.8,17.6,22.6][child]-.3,.3));
 const slotBorder=(id,child,amount)=>$(id).style.borderColor=`color-mix(in srgb,var(--accent) ${100*slotHighlight(child,amount)}%,var(--strong))`;
 slotBorder('embed',2,ramp(t,1.4,.4));
 slotBorder('search-card',3,ramp(t,9,.3));
 slotBorder('pr',4,work);
 slotBorder('deploy-frame',5,deploy);
 $('progress').style.width=25*easeCubicOut(ramp(t,4.8,.8))+'%';opacity('stats',ramp(t,5.6,.25));
 for(let i=0;i<5;i++)opacity(`tool-${i}`,i<2?1:ramp(t,12.8+(i-2)*.4,.16));
 const complete=t>=14.15;$('tool-state-4').innerHTML=complete?'✓ completed':`<i class="spinner" style="transform:rotate(${t*360}deg)"></i> running`;
 opacity('tool-output',ramp(t,13.35,.15));opacity('final-message',work);
 $('tool-output').innerHTML=['✓ caches by catalog version','✓ drops the cache on publish','✓ returns facets from cache','Tests 14 passed (14)'].map((line,i)=>`<div style="opacity:${ramp(t,i===3?14.15:13.35+i*.2,.15)}">${line}</div>`).join('');
 terminalLines.forEach((_,i)=>opacity(`terminal-${i}`,ramp(t,i===0?13:i>=10?14.15:13+i*.1,.12)));
 for(let i=0;i<5;i++)$('check-'+i).innerHTML=t>=17.9+i*.35?'<b class="green">✓ passed</b>':`<i class="spinner" style="transform:rotate(${t*300}deg)"></i> <small>running</small>`;
 for(let i=0;i<5;i++)$('check-dot-'+i).style.background=t>=17.9+i*.35?'var(--green)':'var(--amber)';
 const merged=ramp(t,19.7,.3);opacity('open',1-merged);$('merge').disabled=t>=19.8;$('merge').style.background=t>=19.8?'var(--card)':'var(--accent)';$('merge').style.color=t>=19.8?'var(--muted)':'#002b26';opacity('merged-row',merged);$('merge').style.filter=t>=19.7&&t<19.8?'brightness(.7)':'none';opacity('merged',merged);opacity('deploy',deploy);opacity('deploy-frame',deploy);
 $('query').textContent='running shoes'.slice(0,Math.floor(Math.max(0,t-22.8)/.06));for(let i=0;i<8;i++){const a=easeCubicOut(ramp(t,23.58+i*.05,.3));opacity('product-'+i,a);$('product-'+i).style.transform=`translateY(${(1-a)*14}px)`;}opacity('meta',ramp(t,24.23,.25));
 const d=depthAt(t),swap=pathSwaps.find(c=>t>=c.t&&t<Math.max(c.t+.15,c.last)+.15);
 const pathHTML=depth=>{let path=crumbNames.slice(0,depth+1);if(path.length>=4)path=['…',...path.slice(-2)];return path.map((n,i)=>`<span>${i?'<b>›</b>':''}${n}</span>`).join('');};
 let pathDepth=d,pathAlpha=1;
 if(swap){
  const incomingAt=Math.max(swap.t+.15,swap.last);
  if(t<swap.t+.15){pathDepth=swap.from;pathAlpha=1-ramp(t,swap.t,.15);}
  else {pathDepth=swap.to;pathAlpha=ramp(t,incomingAt,.15);}
 }
 $('crumbs').innerHTML=pathHTML(pathDepth);opacity('crumbs',pathAlpha);
 $('crumbs').style.whiteSpace='nowrap';
 const holds=timeline.filter(s=>s.label);let current=0;holds.forEach((s,i)=>{if(t>=s.from)current=i;});const hold=holds[current],labelAlpha=ramp(t,hold.from,.3);const pull=t>=25.6;const dots=Array.from({length:6},(_,i)=>{const active=pull?(d===2?(transform(2,cam).scale*layers[2].w>=1920?2:1):d>=3?d:d-1):current;return `<i style="background:${i===active?'var(--accent)':'white'};opacity:${i===active?1:i<active?.6:.2}"></i>`;}).join('');$('label').innerHTML=dots+(pull?'':`<span style="display:grid"><span style="grid-area:1/1;margin:0;opacity:${labelAlpha}">${hold.label}</span><span style="grid-area:1/1;margin:0;opacity:${current?1-labelAlpha:0}">${holds[Math.max(0,current-1)].label}</span></span>`);opacity('label',1-ramp(t,30,.6));
 $('world').style.backgroundSize='24px 24px';$('world').style.backgroundImage=`radial-gradient(var(--strong) .7px,transparent .7px)`;$('map').style.backgroundImage='none';opacity('doc-ring',ramp(t,30.6,.4));$('world').style.filter=`brightness(${1-.7*ramp(t,31,.6)})`;const dim=1-.7*ramp(t,31,.6);$('stage').style.backgroundColor=`rgb(${5*dim} ${21*dim} ${25*dim})`;opacity('end',easeCubicOut(ramp(t,31,.6)));$('end').style.transform=`translateY(${16*(1-easeCubicOut(ramp(t,31,.6)))}px)`;$('end').querySelector('small').style.opacity=ramp(t,31.5,.5);
};
window.renderFrame(0);
if(new URLSearchParams(location.search).has('scrub')){ $('controls').hidden=false;let playing=false,time=0,previous;const draw=()=>{window.renderFrame(time);$('scrub').value=time;$('time').textContent=time.toFixed(2)+' s';};$('scrub').oninput=e=>{time=+e.target.value;draw();};$('play').onclick=()=>{playing=!playing;previous=undefined;$('play').textContent=playing?'Pause':'Play';};function tick(now){if(playing){if(previous!==undefined)time=(time+(now-previous)/1000)%duration;previous=now;draw();}requestAnimationFrame(tick);}requestAnimationFrame(tick);}
