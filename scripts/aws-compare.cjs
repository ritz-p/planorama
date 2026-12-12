const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {execFile} = require('node:child_process');
const exec = require('node:util').promisify(execFile);
const {catalog, generate, select} = require('./aws-cases.cjs');
const {inspect} = require('./aws-gallery.cjs');
const read = file => JSON.parse(fs.readFileSync(file));
const write = (file,data) => fs.writeFileSync(file,JSON.stringify(data,null,2)+'\n');
const hash = data => createHash('sha256').update(data).digest('hex');
const percentile = (values,p) => values.toSorted((a,b) => a-b)[Math.ceil(values.length*p)-1];
const split = id => id.endsWith('-4') ? 'holdout' : 'tuning';

async function capture(binary, dir, search, id) {
  const entries = select(catalog(),id);
  const build = (await exec(binary,['--version'])).stdout.trim();
  const settings = {format:'svg', diagnostics:'layout', repeats:3, workers:4};
  fs.mkdirSync(dir);
  if (!/^[a-z0-9_-]+$/i.test(search)) throw Error('Invalid experiment name');
  const cases = entries.map(entry => {
    const {metadata,json} = generate(entry);
    const folder = path.join(dir,entry.id);
    fs.mkdirSync(folder);
    fs.writeFileSync(path.join(folder,'plan.json'),json);
    write(path.join(folder,'case.json'),metadata);
    return {...metadata,sha256:hash(json),split:split(entry.id),times:[]};
  });
  const queue = [...cases];
  async function worker() {
    while (queue.length) {
      const c = queue.shift();
      const folder = path.join(dir,c.id);
      const file = name => path.join(folder,name);
      try {
        for (let i=0;i<settings.repeats;i++) {
          const start = performance.now();
          const {stderr} = await exec(binary,[file('plan.json'),'-o',file('diagram.svg'),'--layout-diagnostics-json',file('layout.json')]);
          c.times.push(performance.now()-start);
          const shape = hash(fs.readFileSync(file('layout.json')));
          if (i && c.shape !== shape) throw Error('Non-deterministic layout');
          c.shape = shape;
          if (stderr.includes('experiment=')) fs.writeFileSync(file('search.log'),stderr);
        }
        c.ms = percentile(c.times,0.5);
        write(file('timing.json'),c.times);
      } catch (error) { Object.assign(c,{stage:'render',error:error.message}); }
    }
  }
  await Promise.all(Array.from({length:settings.workers},worker));
  await inspect(dir,cases,build);
  for (const c of cases.filter(c => !c.stage)) {
    const file = name => path.join(dir,c.id,name);
    const layout = read(file('layout.json'));
    const {bends,length} = layout.summary.raw_polyline;
    Object.assign(c.metrics,{bends,length,area:c.metrics.width*c.metrics.height,
      parallel:layout.summary.visible_straight_sections.parallel_deficit});
    const blocked = new Set(read(file('occlusion.json')).findings.map(f=>f.id));
    c.edges = edgeMetrics(layout,blocked);
  }
  const times = cases.filter(c=>!c.stage).map(c=>c.ms);
  const stats = {success:times.length,median:percentile(times,0.5),p95:percentile(times,0.95)};
  write(path.join(dir,'run.json'),{settings,build,binaryHash:hash(fs.readFileSync(binary)),search,stats,cases});
  console.log(stats);
  if (times.length!==cases.length) process.exitCode=1;
}

function edgeMetrics(layout,blocked) {
  const edges = Object.fromEntries(layout.edges.map(e => [e.id,{...e.raw_polyline,occluded:Number(blocked.has(e.id)),
    parallel:0,overlap:0,crossings:0}]));
  for (const f of layout.findings) {
    if (!['crossing','independent_overlap','parallel_proximity'].includes(f.category)) continue;
    for (const key of [f.edge,f.peer]) {
      if (f.category === 'crossing') edges[key].crossings++;
      else if (f.category === 'parallel_proximity') {
        const {interval,coordinates}=f.location;
        edges[key].parallel+=(interval[1]-interval[0])*(layout.policy.parallel_centerline_preference-Math.abs(coordinates[1]-coordinates[0]));
      } else edges[key].overlap+=f.location.interval[1]-f.location.interval[0];
    }
  }
  return edges;
}

function compare(a,b) {
  const index = run => new Map(run.cases.map(c=>[c.id,c]));
  const left=index(a), right=index(b);
  const delta = (x,y) => Object.fromEntries(Object.keys(x).map(k=>[k,Number.isFinite(x[k]) && Number.isFinite(y[k]) ? y[k]-x[k] : null]));
  return [...new Set([...left.keys(),...right.keys()])].map(id=>{
    const x=left.get(id),y=right.get(id);
    const row={id,split:split(id)};
    if (!x || !y) return {...row,status:'missing'};
    if (x.stage || y.stage) return {...row,status:'failed',errors:[x.error,y.error]};
    if (x.sha256!==y.sha256 || JSON.stringify(a.settings)!==JSON.stringify(b.settings) ||
        JSON.stringify(Object.keys(x.edges))!==JSON.stringify(Object.keys(y.edges)) ||
        Object.keys(x.edges).some(k=>JSON.stringify(Object.keys(x.edges[k]))!==JSON.stringify(Object.keys(y.edges[k]))) ||
        [x,y].some(c=>Object.values(c.metrics).some(v=>!Number.isFinite(v))))
      return {...row,status:'incomparable'};
    const changes=delta(x.metrics,y.metrics);
    const edges=Object.entries(x.edges).map(([edge,v])=>({edge,delta:delta(v,y.edges[edge])}))
      .filter(e=>Object.values(e.delta).some(Boolean));
    const ignored = ['nodes','edges','width','height','occupancy_ratio','aspect_ratio'];
    const worse=edges.some(e=>Object.values(e.delta).some(v=>v>0)) ||
      Object.entries(changes).some(([key,v])=>!ignored.includes(key) && v>0);
    return {...row,status:worse?'regressed':x.shape===y.shape?'same':'changed',
      changes,edges,ms:[x.ms,y.ms],width:Math.max(x.metrics.width,y.metrics.width)};
  });
}

function report(before,after,dir) {
  const runs=[before,after].map(folder=>read(path.join(folder,'run.json')));
  const rows=compare(...runs);
  fs.mkdirSync(dir);
  write(path.join(dir,'comparison.json'),rows);
  const body=rows.map(r=>{
    const imgs=r.width ? [before,after].map(folder=>{
      const url=path.relative(dir,path.join(folder,r.id,'diagram.svg')).split(path.sep).map(encodeURIComponent).join('/');
      return '<a href="'+url+'"><img src="'+url+'" loading="lazy" style="width:'+100*read(path.join(folder,r.id,'layout.json')).canvas.width/r.width+'%"></a>';
    }).join(''):'';
    const edges=(r.edges||[]).filter(e=>Object.values(e.delta).some(v=>v>0));
    const details=JSON.stringify({ms:r.ms,delta:r.changes,worseEdges:edges},null,2).replaceAll('&','&amp;').replaceAll('<','&lt;');
    return '<section data-status="'+r.status+'" data-edge="'+Boolean(edges.length)+'"><h2>'+r.id+' · '+r.split+' · '+r.status+'</h2><div>'+imgs+'</div><details><summary>計測差と悪化した辺 '+edges.length+' 件</summary><pre>'+details+'</pre></details></section>';
  }).join('');
  fs.writeFileSync(path.join(dir,'index.html'),`<!doctype html><html lang="ja"><meta charset="utf-8"><title>AWS 配置・配線比較</title>
<style>body{font:16px system-ui;margin:2em;color:#123449}div{display:grid;grid-template-columns:1fr 1fr;gap:12px}a{min-width:0;background:#eef4fa}pre{white-space:pre-wrap;overflow-wrap:anywhere}section{border-bottom:1px solid #abc;padding-bottom:1em}</style>
<h1>AWS 配置・配線比較</h1><p>左が基準、右が候補。図ごとに同じ倍率で表示します。差は候補から基準を引いた値、時間は描画3回の中央値（ms）です。</p>
<select><option value="">全件</option><option value="regressed">悪化あり</option><option value="edges">悪化した辺あり</option><option value="same">形状不変</option><option value="changed">その他の変化</option><option value="incomparable">比較不能</option><option value="failed">失敗</option><option value="missing">欠損</option></select>
${body}<script>document.querySelector('select').onchange=function(){for(const s of document.querySelectorAll('section'))s.hidden=this.value==='edges'?s.dataset.edge!=='true':!!this.value&&s.dataset.status!==this.value}</script></html>`);
  console.log(Object.fromEntries([...new Set(rows.map(r=>r.status))].map(s=>[s,rows.filter(r=>r.status===s).length])));
}

async function main([action,a,b,c,id]) {
  if (action==='capture' && c) return capture(a,b,c,id);
  if (action==='compare' && c) return report(a,b,c);
  throw Error('capture BINARY NEW_DIRECTORY SEARCH [ID] or compare BEFORE AFTER NEW_DIRECTORY');
}
if (require.main === module) main(process.argv.slice(2)).catch(e=>{console.error(e);process.exitCode=2});
module.exports={compare,split,edgeMetrics};
