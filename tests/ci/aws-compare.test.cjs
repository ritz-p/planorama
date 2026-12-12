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
