const fs=require('node:fs');
const path=require('node:path');
const assert=require('node:assert/strict');
const {execFileSync:exec}=require('node:child_process');
const {createHash}=require('node:crypto');
const [binary,folder,...ids]=process.argv.slice(2);
if (!binary || !folder || !ids.length) throw Error('Expected BINARY RUN_DIRECTORY CASE_ID...');
const run=JSON.parse(fs.readFileSync(path.join(folder,'run.json')));
for(const id of ids){
  const dir=path.join(folder,id);
  const plan=JSON.parse(fs.readFileSync(path.join(dir,'plan.json')));
  plan.resource_changes.reverse();
  plan.configuration.root_module.resources.reverse();
  const layout=path.join(dir,'reordered.json');
  const render=format=>exec(binary,['-','--format',format,'-o','-',...(format==='svg'?['--layout-diagnostics-json',layout]:[])],
    {input:JSON.stringify(plan),encoding:'utf8',maxBuffer:8*1024*1024});
  const svg=render('svg');
  const html=render('html');
  const routes=text=>[...text.matchAll(/<path [^>]*data-directionality="([^"]+)" data-source="([^"]+)" data-target="([^"]+)"/g)]
    .map(m=>m.slice(1)).sort();
  assert.deepEqual(routes(svg),routes(html));
  const row=run.cases.find(c=>c.id===id);
  assert.equal(routes(svg).length,row.metrics.edges);
  assert.equal(createHash('sha256').update(fs.readFileSync(layout)).digest('hex'),row.shape);
  console.log(id, 'stable',row.metrics.edges);
}
