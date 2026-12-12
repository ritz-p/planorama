const fs = require('node:fs');
const path = require('node:path');
const read = file => JSON.parse(fs.readFileSync(file));

function segments(points) {
  return points.slice(1).map(([x,y],i)=>{
    const [a,b]=points[i];
    if ((x===a)===(y===b)) throw Error('Expected nonempty orthogonal segment');
    return {axis:a===x?1:0, sign:Math.sign(x-a+y-b), length:Math.abs(x-a+y-b)};
  });
}

function branch(a,b,preference) {
  if (a[0][0]!==b[0][0] || a[0][1]!==b[0][1]) return;
  const left=segments(a), right=segments(b);
  let shared=0;
  while (left.length && right.length && left[0].axis===right[0].axis && left[0].sign===right[0].sign) {
    const length=Math.min(left[0].length,right[0].length);
    shared+=length;
    for(const side of [left,right]) if ((side[0].length-=length)===0) side.shift();
  }
  if(!shared) return;
  if(!left.length || !right.length) return {shared,termination:true};
  const sample=side=>{
    const offset=[0,0];
    let remaining=preference;
    for(const {axis,sign,length} of side) {
      const run=Math.min(remaining,length);
      offset[axis]+=sign*run;
      remaining-=run;
      if(!remaining) return offset;
    }
  };
  const x=sample(left), y=sample(right);
  return {shared,gap:x && y ? Math.hypot(x[0]-y[0],x[1]-y[1]) : null};
}

function measure({edges,policy}) {
  const groups=new Map(), pairs=[];
  let backtrack=0;
  for(const e of edges) {
    const p=e.polyline;
    if(p.length<2) continue;
    const distance=(a,b)=>Math.abs(a[0]-b[0])+Math.abs(a[1]-b[1]);
    const length=segments(p).reduce((n,s)=>n+s.length,0);
    backtrack+=(length-distance(p[0],p.at(-1)))/2;
    for(const end of ['source','target']){
      const key=JSON.stringify([end,e.identity[end],e.identity.kind,e.identity.directionality]);
      const line=end==='source'?p:p.slice().reverse();
      if(!groups.has(key)) groups.set(key,[]);
      for(const peer of groups.get(key)){
        const detail=branch(peer.line,line,policy.parallel_centerline_preference);
        if(detail) pairs.push({a:peer.id,b:e.id,end,...detail});
      }
      groups.get(key).push({line,id:e.id});
    }
  }
  return {backtrack,pairs};
}

if(require.main===module) {
  for(const dir of process.argv.slice(2)){
    const rows=read(path.join(dir,'run.json')).cases.map(({id})=>({id,...measure(read(path.join(dir,id,'layout.json')))}));
    const pairs=rows.flatMap(r=>r.pairs);
    const gaps=pairs.map(p=>p.gap).filter(Number.isFinite);
    console.log(dir,JSON.stringify({backtrack:rows.reduce((n,r)=>n+r.backtrack,0),pairs:pairs.length,
      terminations:pairs.filter(p=>p.termination).length,sampled:gaps.length,minimum:gaps.length?Math.min(...gaps):null}));
    fs.writeFileSync(path.join(dir,'branches.json'),JSON.stringify(rows,null,2)+'\n');
  }
}
module.exports={branch,measure};
