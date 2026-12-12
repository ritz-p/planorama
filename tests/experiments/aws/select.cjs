const fs=require('node:fs');
const path=require('node:path');
const read=file=>JSON.parse(fs.readFileSync(file));
function decision(row,a,b) {
  const reason=[];
  if(!['same','changed','regressed'].includes(row.status)) return {id:row.id,choice:'control',reason:[row.status]};
  if (row.status==='same') return {id:row.id,choice:'control',reason:['same']};
  for(const key of ['independent','occluded','crossings','overlap','badge-frame-intersection','content-overflow','header-overflow','badge-text-overflow','border','bends','parallel']){
    if(row.changes[key]>0) reason.push(key);
  }
  for(const e of row.edges)if(e.delta.occluded>0 || e.delta.overlap>0 || e.delta.crossings>0 || e.delta.parallel>0)reason.push(e.edge);
  if(row.status==='regressed' && !reason.length) reason.push('regression');
  const skew=r=>Math.max(r,1/r);
  if (skew(b.aspect_ratio)>Math.max(3,skew(a.aspect_ratio))) reason.push('aspect');
  if(row.changes.area>=0 && row.changes.length>=0 && row.changes.occluded>=0 && row.changes.independent>=0 && row.changes.crossings>=0) reason.push('no gain');
  return {id:row.id,choice:reason.length?'control':'trial',reason};
}
if(require.main===module){
  const [before,after,report]=process.argv.slice(2);
  const rows=read(path.join(report,'comparison.json'));
  const data=dir=>new Map(read(path.join(dir,'run.json')).cases.map(c=>[c.id,c.metrics]));
  const a=data(before),b=data(after);
  const choices=rows.map(row=>decision(row,a.get(row.id),b.get(row.id)));
  fs.writeFileSync(path.join(report,'selection.json'),JSON.stringify(choices,null,2)+'\n');
  console.log(choices.filter(c=>c.choice==='trial').map(c=>c.id));
}
module.exports={decision};
