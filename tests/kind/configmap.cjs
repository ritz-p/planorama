const assert = require('node:assert/strict');
const fs = require('node:fs');
const {diagrams} = require('./diagram.cjs');

const plan = JSON.parse(fs.readFileSync('reads.json'));
const owned = namespace => 'kubernetes_config_map_v1.owned["' + namespace + '"]';
const lookup = namespace => 'data.kubernetes_config_map_v1.lookup["' + namespace + '"]';
for (const [address, mode, namespace, owner] of [
  [owned('app'), 'managed', 'app', 'app'],
  [owned('other'), 'managed', 'other', 'other'],
  [lookup('app'), 'data', 'app', 'app'],
  [lookup('default'), 'data', 'default', 'cluster'],
]) {
  const module = mode === 'data' ? plan.prior_state.values.root_module : plan.planned_values.root_module;
  const resource = module.resources.find(resource => resource.address === address);
  assert.ok(resource, address);
  assert.equal(resource.mode, mode);
  assert.equal(resource.values.metadata[0].name, 'shared');
  assert.equal(resource.values.metadata[0].namespace, namespace);
  assert.equal(resource.values.data.owner, owner);
}
for (const diagram of diagrams('reads')) {
  assert.deepEqual(diagram.cards, [
    'kubernetes_namespace_v1.app', 'kubernetes_namespace_v1.other',
    owned('app'), owned('other'), lookup('app'), lookup('default'),
  ].sort());
  assert.deepEqual(diagram.targets(lookup('app')), [owned('app')]);
  assert.deepEqual(diagram.targets(lookup('default')), []);
}
