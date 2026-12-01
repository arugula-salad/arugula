// Optional frame QA: determinism, move samples, and boundary pairs.
import {chromium} from '@playwright/test';
import {mkdir,writeFile} from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {serve} from './server.mjs';
import {timeline,views} from './src/timeline.js';
const {server,url}=await serve();let browser;
const out=new URL('./out/qa/',import.meta.url);await mkdir(out,{recursive:true});
try{
 browser=await chromium.launch();const page=await browser.newPage({viewport:{width:1920,height:1080},deviceScaleFactor:1});
 const errors=[];page.on('pageerror',e=>errors.push(e.message));page.on('response',r=>{if(r.status()>=400)errors.push(`${r.status()} ${r.url()}`);});
 await page.goto(url);await page.evaluate(()=>document.fonts.ready);
 const frame=async t=>{await page.evaluate(t=>window.renderFrame(t),t);return page.screenshot({type:'png'});};
 const hash=b=>createHash('sha256').update(b).digest('hex');
 const cold=hash(await frame(20));await frame(3);await frame(31);const revisit=hash(await frame(20));if(cold!==revisit)throw Error('Frame history changed pixels');
 const fresh=await browser.newPage({viewport:{width:1920,height:1080},deviceScaleFactor:1});await fresh.goto(url);await fresh.evaluate(()=>document.fonts.ready);await fresh.evaluate(()=>window.renderFrame(20));if(hash(await fresh.screenshot())!==cold)throw Error('Cold page changed pixels');await fresh.close();
 for(const t of [26,26.8,27.6,28.4,29.2,30,30.5,3.7,8.0,11.8,15.6,16.7,20.5,21.6,25.8,26.5,26.6,27.4,28,28.2,29,29.4,29.5,29.8,30.2,30.4])await writeFile(new URL(`move-${t}.png`,out),await frame(t));
 for(const {from:t} of timeline.slice(1)){await writeFile(new URL(`boundary-${t}-before.png`,out),await frame(t-1/60));await writeFile(new URL(`boundary-${t}-after.png`,out),await frame(t));}
 const geometry=await page.evaluate(views=>{
  const rect=id=>{const r=document.querySelector(id).getBoundingClientRect();return {x:r.x,y:r.y,w:r.width,h:r.height,bottom:r.bottom,right:r.right};};
  const sample=t=>{window.renderFrame(t);const m=new DOMMatrix(document.getElementById('map').style.transform);return {t,width:1920/m.a,cx:(960-m.e)/m.a,cy:(540-m.f)/m.a};};
  const pull=[25.6,25.8,26.6,27.4,28.2,29,29.4,29.8,29.85,30.1,30.2,30.4,30.6].map(sample);
  const map=rect('#map'),landing=document.getElementById('map').style.transform;
  window.renderFrame(32.3);const rested=document.getElementById('map').style.transform;
  window.renderFrame(20.5);
  const pr={firstLine:rect('#pr .pr-id'),lastCheck:rect('#check-4').bottom,merge:rect('.merge-row'),deploy:rect('#deploy'),site:rect('#site'),card:rect('#pr'),disabled:document.getElementById('merge').disabled};
  window.renderFrame(15.6);const work={pane:rect('#work'),agent:rect('.agent'),pr:rect('#pr')};
  window.renderFrame(1.4);const idea={bullets:rect('#doc ul'),embed:rect('#embed'),doc:rect('#doc')};
  window.renderFrame(5.9);const objective={statsOpacity:+document.getElementById('stats').style.opacity,embed:rect('#embed'),title:rect('#board h1')};
  window.renderFrame(10.8-1/60);
  const plan={lanes:rect('.lanes'),card:rect('#search-card'),hud:rect('#label'),gap:document.querySelector('.lanes').offsetTop-document.getElementById('stats').offsetTop-document.getElementById('stats').offsetHeight,padding:parseFloat(getComputedStyle(document.getElementById('board')).paddingTop)};
  const crumbs=[3.7,8,26.6,28.2].map(t=>{window.renderFrame(t);return [...document.querySelectorAll('#crumbs > div')].map(e=>e.getBoundingClientRect().y);});
  const anchors=[25.6,26,26.8,27.6,28.4,29.2,30,30.5,30.6].map(t=>{
   const camera=sample(t),m=new DOMMatrix(document.getElementById('site').style.transform);
   return {...camera,px:views.shipped.cx*m.a+m.e,py:views.shipped.cy*m.a+m.f};
  });
  const pathFrames=[];
  for(let i=0;i<=4080;i++){
   const t=i/120;window.renderFrame(t);const e=document.getElementById('crumbs');
   pathFrames.push({t,text:e.textContent,alpha:+e.style.opacity,rows:e.querySelectorAll(':scope > div').length,transform:e.style.transform});
  }
  return {pull,map,landing,rested,pr,work,idea,objective,plan,crumbs,anchors,pathFrames};
 },views);
 const assert=(ok,message)=>{if(!ok)throw Error(message);};
 const samples=geometry.pull,start=samples[0],end=samples.at(-1);
 for(let i=1;i<samples.length;i++){
  const p=samples[i],previous=samples[i-1],u=(p.t-25.6)/5,e=u<.5?2*u*u:1-2*(1-u)*(1-u);
  assert(p.width>previous.width,'Pull-back stopped or zoomed in');
  assert((p.cx-previous.cx)*Math.sign(end.cx-start.cx)>=-.002&&(p.cy-previous.cy)*Math.sign(end.cy-start.cy)>=-.002,'Pull-back center reversed');
  assert(Math.abs(Math.log(p.width/start.width)/Math.log(end.width/start.width)-e)<.00001,'Pull-back is not log-uniform');
 }
 const anchorEnd=geometry.anchors.at(-1);
 for(const a of geometry.anchors){
  const u=(a.t-25.6)/5,e=u<.5?2*u*u:1-2*(1-u)*(1-u);
  assert(a.px>=0&&a.px<=1920&&a.py>=0&&a.py<=1080,'Pull-back anchor left screen');
  assert(Math.abs(a.px-(960+e*(anchorEnd.px-960)))<.01&&Math.abs(a.py-(540+e*(anchorEnd.py-540)))<.01,'Anchor screen path differs from eased straight line');
 }
 for(let i=1;i<geometry.pathFrames.length;i++){
  const a=geometry.pathFrames[i-1],b=geometry.pathFrames[i];
  assert(b.rows===0&&!b.transform,'Breadcrumb paths overlap or move');
  if(a.text!==b.text)assert(a.alpha<.06||b.alpha<.06,'Path changes while visible');
 }
 assert(Math.abs((geometry.plan.lanes.y+geometry.plan.lanes.bottom)/2-540)<3,'Plan lanes not vertically centered');
 assert(geometry.plan.gap===40&&geometry.plan.padding===48,'Board spacing differs from direction');
 assert(geometry.plan.lanes.x>=96&&geometry.plan.lanes.right<=1824,'Plan lacks 96px side air');
 assert(geometry.plan.card.y>96&&geometry.plan.card.bottom<geometry.plan.hud.y,'Plan card overlaps HUD');
 for(const ys of geometry.crumbs)assert(ys.every(y=>Math.abs(y-48)<.01),'Crumbs leave their single baseline');
 assert(geometry.pr.card.y>96&&geometry.pr.card.bottom<984,'PR card is not fully framed');
 assert(geometry.landing===geometry.rested,'Map re-centered after landing');
 assert(geometry.map.x>=96&&geometry.map.right<=1824,'Map lacks side clearance');
 assert(geometry.pr.firstLine.y>=120,'PR first line under HUD');
 assert(geometry.pr.disabled,'Merged button must remain disabled and visible');
 assert(geometry.pr.merge.y>geometry.pr.lastCheck&&geometry.pr.deploy.y>geometry.pr.merge.bottom,'PR sections overlap');
 assert(geometry.objective.statsOpacity===1,'Stats missing at objective midpoint');
 assert(geometry.objective.title.y>96&&geometry.objective.embed.y<0,'Objective frames embed chrome');
 await writeFile(new URL('geometry.json',out),JSON.stringify(geometry,null,2));
 console.log('PASS: log-uniform monotone pull-back, visible pull-back anchor, centered lanes, sequential path swaps, HUD clearance, merged PR layout, and objective stats.');
 if(errors.length)throw Error(errors.join('\n'));console.log('PASS: cold/revisited frame pixels identical; no page or resource errors; move samples and 12 boundary pairs saved in out/qa.');
}finally{await browser?.close();await new Promise(r=>server.close(r));}
