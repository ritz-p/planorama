const assert = require('node:assert/strict');
const {diagrams} = require('./diagram.cjs');

for (const diagram of diagrams(process.argv[2])) {
  const service = 'kubernetes_service_v1.api';
  assert.ok(diagram.text.includes('/api'));
  assert.ok(diagram.cards.includes('kubernetes_deployment_v1.app["worker"]'));
  assert.deepEqual(diagram.targets('kubernetes_ingress_v1.entry'), [service]);
  assert.deepEqual(diagram.targets(service), ['kubernetes_deployment_v1.app["api"]']);
}
