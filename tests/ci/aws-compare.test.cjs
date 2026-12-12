const test = require('node:test');
const assert = require('node:assert/strict');
const {compare,split} = require('../../scripts/aws-compare.cjs');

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
  assert.equal(split('sns-5-3'),'tuning');
  assert.equal(split('sns-5-4'),'holdout');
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
  assert.equal(decision(z).choice,'control');
  assert.equal(decision({...x,edges:[{edge:'blocked',delta:{occluded:1}}]},frame,frame).choice,'control');
});
