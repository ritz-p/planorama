const fs=require('node:fs');
const {execFileSync}=require('node:child_process');
const {createHash}=require('node:crypto');

const archive=process.env.PLANORAMA_MERMAID_TGZ || 'output/mermaid-11.12.0.tgz';
const digest='93492e4d609be83653a41c435f4cbd7e74419f7fa6b4fc90a8c983195f64af82';
if(!fs.existsSync(archive) && !process.env.PLANORAMA_MERMAID_TGZ){
  execFileSync('curl',['-fsSL','--retry','3','https://registry.npmjs.org/mermaid/-/mermaid-11.12.0.tgz','-o',archive]);
}
if(createHash('sha256').update(fs.readFileSync(archive)).digest('hex')!==digest) throw Error('Mermaid archive checksum mismatch');
function read(file){
  return execFileSync('tar',['-xOzf',archive,'package/'+file],{encoding:'utf8',maxBuffer:8*1024*1024});
}
const script=read('dist/mermaid.min.js').replace(/<\/script/gi,'<\\/script');
fs.appendFileSync('output/browser/app.js','\nconst mermaidBundle='+JSON.stringify(script)+';\n');
fs.writeFileSync('output/browser/MERMAID-LICENSE.txt',read('LICENSE'));
