const fs = require('node:fs');
const path = require('node:path');
const {compare} = require('../../../scripts/aws-compare.cjs');

function outcome(row) {
  if (row.status === 'regressed' || row.status === 'same') return row.status;
  if (row.status !== 'changed') return 'unavailable';
  const quality = ['crossings','independent','occluded','overlap','parallel','bends','length','area','whitespace_ratio'];
  return quality.some(k=>row.changes[k]<0) || row.edges.some(e=>Object.values(e.delta).some(v=>v<0))
    ? 'improved' : 'neutral';
}

function summarize(rows) {
  const counts={improved:0,regressed:0,same:0,neutral:0,unavailable:0};
  const worst={};
  for(const row of rows) {
    counts[outcome(row)]++;
    if(!row.changes) continue;
    for(const key of ['independent','occluded','crossings','bends','length','area','parallel']) {
      if(row.changes[key]>(worst[key]?.delta??0)) worst[key]={id:row.id,delta:row.changes[key]};
    }
  }
  return {counts,worst};
}

function report(control,trial) {
  const rows=compare(control,trial);
  const split=name=>rows.filter(r=>r.split===name);
  const time=trial.cases.filter(c=>Number.isFinite(c.ms)).map(c=>c.ms).sort((a,b)=>a-b);
  return {search:trial.search,build:trial.binaryHash,control:control.binaryHash,
    total:summarize(rows),tuning:summarize(split('tuning')),holdout:summarize(split('holdout')),
    median:time[Math.ceil(time.length/2)-1],p95:time[Math.ceil(time.length*0.95)-1]};
}

if(require.main===module) {
  const [before,...folders]=process.argv.slice(2);
  if (!before || !folders.length) throw Error('Expected CONTROL TRIAL...');
  const read=dir=>JSON.parse(fs.readFileSync(path.join(dir,'run.json')));
  const control=read(before);
  const results=folders.map(dir=>report(control,read(dir)));
  console.log(JSON.stringify(results,null,2));
  if(results.some(r=>r.total.counts.unavailable)) process.exitCode=1;
}
module.exports={report,summarize};
