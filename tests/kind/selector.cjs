const assert = require('node:assert/strict');
const fs = require('node:fs');
const read = name => JSON.parse(fs.readFileSync(name + '.json'));
const service = 'kubernetes_service_v1.api';
const deployment = color => 'kubernetes_deployment_v1.app["' + color + '"]';

for (const phase of ['before', 'control', 'after']) {
  const changes = read(phase).resource_changes;
  for (const color of ['blue', 'green']) {
    assert.ok(changes.some(resource => resource.address === deployment(color)));
  }
  for (const {address, change} of changes) {
    const update = phase === 'after' && address === service;
    assert.deepEqual(change.actions, [update ? 'update' : 'no-op'], address);
  }
}

const diff = read('switch');
assert.deepEqual(diff.resources.added, []);
assert.deepEqual(diff.resources.removed, []);
for (const [operation, color] of [['removed', 'blue'], ['added', 'green']]) {
  const edges = diff.relationships[operation].map(edge => [edge.kind, edge.from.address, edge.to.address]);
  assert.deepEqual(edges, [['association', service, deployment(color)]]);
}
assert.deepEqual(read('unchanged').relationships, {added: [], removed: []});
