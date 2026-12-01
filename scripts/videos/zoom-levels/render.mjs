import {chromium} from '@playwright/test';
import {mkdir,writeFile,copyFile,rm} from 'node:fs/promises';
import {cpus} from 'node:os';
import {spawn} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {serve} from './server.mjs';
import {timeline,duration} from './src/timeline.js';
process.chdir(fileURLToPath(new URL('.',import.meta.url)));
const started=performance.now(),args=process.argv.slice(2);
let fps=60,workers=Math.max(1,Math.min(16,Math.floor(cpus().length/2))),from=0,to=duration,stillsOnly=false;
for(let i=0;i<args.length;i++){const flag=args[i];if(flag==='--stills-only'){stillsOnly=true;continue;}if(!['--fps','--workers','--from','--to'].includes(flag))throw Error(`Unknown flag: ${flag}`);const n=Number(args[++i]);if(!Number.isFinite(n))throw Error(`Invalid ${flag}`);if(flag==='--fps')fps=n;if(flag==='--workers')workers=n;if(flag==='--from')from=n;if(flag==='--to')to=n;}
if(fps<=0||!Number.isInteger(workers)||workers<1||from<0||to>duration||to<=from)throw Error('Invalid render range, fps or worker count');
const run=(command,args)=>new Promise((resolve,reject)=>{const p=spawn(command,args,{stdio:'inherit'});p.on('error',reject);p.on('exit',code=>code===0?resolve():reject(Error(`${command} exited ${code}`)));});
await mkdir('out/stills',{recursive:true});
const {server,url}=await serve();let browser;
try{
 browser=await chromium.launch({headless:true});
 const stills=timeline.filter(s=>s.still).map(s=>({name:s.still,t:(s.from+s.to)/2}));
 let jobs;
 if(stillsOnly)jobs=stills.map(s=>({...s,path:`out/stills/${s.name}.png`}));
 else{await rm('out/frames',{recursive:true,force:true});await mkdir('out/frames',{recursive:true});jobs=Array.from({length:Math.ceil((to-from)*fps)},(_,i)=>({t:from+i/fps,path:`out/frames/${String(i).padStart(5,'0')}.png`}));}
 let next=0,done=0;const count=jobs.length;
 await Promise.all(Array.from({length:Math.min(workers,count)},async()=>{const page=await browser.newPage({viewport:{width:1920,height:1080},deviceScaleFactor:1});page.on('pageerror',e=>{console.error(e);});await page.route('**/*',route=>new URL(route.request().url()).origin===new URL(url).origin?route.continue():route.abort());await page.goto(url);await page.evaluate(()=>document.fonts.ready);await page.waitForFunction(()=>typeof window.renderFrame==='function');for(;;){const j=next++;if(j>=count)break;const job=jobs[j];await page.evaluate(t=>window.renderFrame(t),job.t);await writeFile(job.path,await page.screenshot({type:'png',animations:'disabled'}));done++;if(done%60===0||done===count)console.log(`${done}/${count} frames · ${((performance.now()-started)/1000).toFixed(1)} s`);}await page.close();}));
 if(!stillsOnly){await run('ffmpeg',['-y','-framerate',String(fps),'-i','out/frames/%05d.png','-c:v','libx264','-pix_fmt','yuv420p','-crf','18','-preset','slow','-movflags','+faststart','-an','out/zoom-levels.mp4']);for(const s of stills){if(s.t>=from&&s.t<to){const i=Math.min(count-1,Math.round((s.t-from)*fps));await copyFile(`out/frames/${String(i).padStart(5,'0')}.png`,`out/stills/${s.name}.png`);}}}
 if(stillsOnly||(from<=32.3&&to>32.3))await run('ffmpeg',['-y','-i','out/stills/7-end.png','-vf','scale=1280:-1','-frames:v','1','-update','1','out/poster.jpg']);
 console.log(`Total render time: ${((performance.now()-started)/1000).toFixed(1)} s`);
}finally{await browser?.close();await new Promise(r=>server.close(r));}
