const assert = require('node:assert/strict');
const fs = require('node:fs');
const {diagrams} = require('./diagram.cjs');

const service = 'kubernetes_service_v1.api';
const api = 'kubernetes_deployment_v1.app["api"]';
const expected = [api, 'kubernetes_deployment_v1.app["worker"]', 'kubernetes_ingress_v1.entry',
  'kubernetes_namespace_v1.app', service].sort();

for (const phase of ['before', 'refreshed']) {
  const {resource_changes: changes} = JSON.parse(fs.readFileSync(phase + '.json'));
  assert.deepEqual(changes.map(resource => resource.address).sort(), expected);
  const change = changes.find(resource => resource.address === service).change;
  if (phase === 'before') assert.equal(change.after_unknown.spec[0].cluster_ip, true);
  else {
    assert.ok(change.after.spec[0].cluster_ip);
    assert.ok(changes.every(resource => resource.change.actions.join() === 'no-op'));
  }
  for (const diagram of diagrams(phase)) {
    assert.deepEqual(diagram.cards, expected);
    assert.deepEqual(diagram.targets(service), [api]);
  }
}
