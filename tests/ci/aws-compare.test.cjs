const test = require('node:test');
const assert = require('node:assert/strict');
const {compare,split,edgeMetrics} = require('../../scripts/aws-compare.cjs');

test('AWS comparisons flag a single regressed edge despite unchanged totals', () => {
  const row = {id:'sns-5-3',sha256:'abc',shape:'stable',metrics:{independent:12},edges:{a:{overlap:0},b:{overlap:12}}};
  const run = (...cases) => ({cases,settings:{format:'svg'}});
  const [same] = compare(run(row),run(structuredClone(row)));
  assert.equal(same.status,'same');
  const [worse] = compare(run(row),run({...row,shape:'other',edges:{a:{overlap:3},b:{overlap:9}}}));
  assert.equal(worse.status,'regressed');
  assert.equal(worse.edges[0].delta.overlap,3);
  assert.equal(compare(run(row),run())[0].status,'missing');
  assert.equal(compare(run(row),run({...row,stage:'render'}))[0].status,'failed');
  assert.equal(compare(run(row),run({...row,sha256:'other'}))[0].status,'incomparable');
  const measured = pairs => edgeMetrics({policy:{parallel_centerline_preference:8},
    edges:['a','b','c'].map(id=>({id,raw_polyline:{}})),
    findings:pairs.map(([peer,gap])=>({category:'parallel_proximity',edge:'a',peer,
      location:{interval:[10,20],coordinates:[20,20+gap]}}))},new Set());
  const trial=edges=>run({...row,edges,metrics:{parallel:60}});
  const [shift]=compare(trial(measured([['b',4],['c',6]])),trial(measured([['b',6],['c',4]])));
  assert.equal(shift.status,'regressed');
  assert.equal(shift.edges.find(e=>e.edge==='c').delta.parallel,20);
  assert.equal(split('sns-5-3'),'tuning');
  assert.equal(split('sns-5-4'),'holdout');
});

test('AWS shared paths distinguish branch clearance and backward travel', () => {
  const {branch,measure}=require('../experiments/aws/branches.cjs');
  const first=[[0,0],[20,0],[20,20]];
  const second=[[0,0],[32,0],[32,20]];
  assert.deepEqual(branch(first,second,8),{shared:20,gap:Math.hypot(8,8)});
  assert.deepEqual(branch(first,[[0,0],[16,0]],8),{shared:16,termination:true});
  assert.equal(branch(first,[[0,0],[0,20]],8),undefined);
  const identity={kind:'dependency',directionality:'directed',source:'a',target:'b'};
  assert.equal(measure({edges:[{identity,polyline:[...first,[12,20]]}],policy:{}}).backtrack,8);
});

test('AWS experiment summaries keep regressions and unavailable runs separate', () => {
  const {summarize} = require('../experiments/aws/report.cjs');
  const {decision} = require('../experiments/aws/select.cjs');
  const x = {id:'az-8-4',status:'changed',changes:{area:-40,crossings:0},edges:[]};
  const y = {id:'alb-8-3',status:'regressed',changes:{area:-80,independent:12},edges:[]};
  const z = {id:'unmeasured',status:'failed'};
  const summary=summarize([x,y,z]);
  assert.deepEqual(summary.counts,{improved:1,regressed:1,same:0,neutral:0,unavailable:1});
  assert.deepEqual(summary.worst.independent,{id:'alb-8-3',delta:12});
  const frame={aspect_ratio:1};
  assert.equal(decision(x,frame,frame).choice,'trial');
  assert.equal(decision(x,frame,{aspect_ratio:5}).choice,'control');
  assert.equal(decision(y,frame,frame).choice,'control');
  assert.equal(decision({...x,edges:[{edge:'close',delta:{parallel:1}}]},frame,frame).choice,'control');
  assert.equal(decision(z).choice,'control');
  assert.equal(decision({...x,edges:[{edge:'blocked',delta:{occluded:1}}]},frame,frame).choice,'control');
});
