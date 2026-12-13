const test = require('node:test');
const assert = require('node:assert/strict');
const {cases, inspect, differences} = require('../../scripts/corpus-replay.cjs');

test('replay binds ordered unique IDs to exact plan inputs', () => {
  const entries = Array.from({length:80}, (_,i) => JSON.stringify({id:String(i),plan:{i}}));
  assert.equal(cases(entries.join('\n'), 'pr').length, 75);
  assert.equal(cases(entries.join('\n'), 'full').length, 80);
  assert.throws(() => cases([entries[0],entries[0]].join('\n'), 'full'));
  assert.throws(() => cases('{}', 'pr'));
  assert.throws(() => cases(entries.join('\n'), 'other'));
  assert.throws(() => differences({id:'a',digest:'1'}, {id:'a',digest:'2'}));
});

test('replay reports rewired edges missing addresses and timeout recovery independently', () => {
  const graph = edges => ({status:'ok', ...inspect('json', JSON.stringify({resources:[1,2],relationships:edges}))});
  const svg = {status:'ok', ...inspect('svg','<svg viewBox="0 0 1 1"><g data-terraform-address="a"/></svg>')};
  const base = {json:graph(['a','b']),svg};
  assert.deepEqual(differences(base,{json:graph(['b','a']),svg}),[]);
  assert.deepEqual(differences(base,{json:graph(['b','c']),svg}),['json.relations']);
  assert.deepEqual(differences(base,{...base,svg:{...svg,addresses:'other'}}),['svg.addresses']);
  const late = {...base,svg:{status:'timeout'}};
  assert.deepEqual(differences(base,late),['svg.timeout']);
  assert.deepEqual(differences(late,base),['svg.recovered']);
  assert.throws(() => inspect('svg','oops'));
});

test('synthetic replay checks actual counts and rejects incomplete runs', () => {
  const {sample, check} = require('../../scripts/synthetic-corpus.cjs');
  const rows = Array.from({length:75}, (_,i) => {
    const {id, plan} = sample(i);
    const edges = plan.configuration.root_module.resources.flatMap(r => r.expressions.input.references).length;
    return {id,json:{status:'ok',resources:plan.resource_changes.length,edges},svg:{status:'ok',visible:7}};
  });
  const data = {tier:'pr',version:1,rows,ms:1};
  assert.match(check(data,'pr'), /75/);
  assert.throws(() => check(data,'full'));
  rows.at(-1).json.edges++;
  assert.throws(() => check(data,'pr'));
});

test('SVG timeout selection preserves manifest order and rejects mismatched inputs', () => {
  const replay = require('../../scripts/corpus-replay.cjs');
  const manifest = ['x','z','b'].map(id => JSON.stringify({id,plan:{id}})).join('\n');
  const rows = replay.cases(manifest, 'full').map(({id,digest}) =>
    ({id,digest,json:{status:'timeout'},svg:{status:id === 'z' ? 'error' : 'timeout'}}));
  const report = {version:1,tier:'full',rows};
  assert.deepEqual(replay.svgTimeouts(manifest,report).map(r => r.id), ['x','b']);
  assert.throws(() => replay.svgTimeouts(manifest,{...report,rows:rows.slice(1)}), /differ/);
  rows[1].digest = 'changed';
  assert.throws(() => replay.svgTimeouts(manifest,report), /differ/);
});
