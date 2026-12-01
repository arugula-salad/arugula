import http from 'node:http';
import {readFile} from 'node:fs/promises';
import {fileURLToPath} from 'node:url';
import path from 'node:path';
const root=fileURLToPath(new URL('.',import.meta.url));
export async function serve(){
 const server=http.createServer(async(req,res)=>{
  try {
   let pathname=decodeURIComponent(new URL(req.url,'http://localhost').pathname);
   if(pathname==='/') pathname='/src/index.html';
   const file=path.resolve(root,'.'+pathname);
   if(!file.startsWith(root)||!/^\/(src|node_modules)\//.test(pathname)) {res.writeHead(403).end();return;}
   const body=await readFile(file);
   res.setHeader('Content-Type',({'.html':'text/html','.js':'text/javascript','.mjs':'text/javascript','.css':'text/css','.woff2':'font/woff2'})[path.extname(file)]||'application/octet-stream');res.end(body);
  }catch{res.writeHead(404).end();}
 });
 await new Promise(r=>server.listen(0,'127.0.0.1',r));
 return {server,url:`http://127.0.0.1:${server.address().port}/src/index.html`};
}
if(process.argv[1]===fileURLToPath(import.meta.url)){const {url}=await serve();console.log(`Preview: ${url}?scrub`);}
