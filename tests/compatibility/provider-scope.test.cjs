const assert = require('node:assert/strict');
const { execFileSync } = require('node:child_process');
const path = require('node:path');
const test = require('node:test');

const binary = process.env.PLANORAMA_BIN || path.resolve(__dirname, '../../target/debug/planorama');

function check(plan, expected) {
  const input = JSON.stringify(plan);
  const graph = JSON.parse(execFileSync(binary, ['-', '--format', 'json', '-o', '-'], { input, timeout: 30000 }));
  const addresses = new Map(graph.resources.map(node => [node.identity.id, node.address]));
  assert.equal(graph.resources.length, addresses.size);
  assert.deepEqual([...addresses.values()].sort(), plan.resource_changes.map(r => r.address).sort());
  const connections = graph.relationships.map(({ from, to, kind, direction, evidence }) => {
    assert.equal(direction, kind === 'connection' ? 'undirected' : 'directed');
    return [addresses.get(from.id), addresses.get(to.id), kind, evidence];
  });
  assert.deepEqual(connections.sort(), [...expected].sort());
}

function configured(plan, address) {
  return plan.configuration.root_module.resources.find(r => r.address === address);
}

function synthetic(provider, entries) {
  const resource_changes = entries.map(([address, after]) => ({
    address, type: address.split('.')[0], name: address.split('.')[1], mode: 'managed',
    provider_name: 'registry.terraform.io/hashicorp/' + provider,
    change: { actions: ['create'], before: null, after },
  }));
  return { format_version: '1.2', resource_changes };
}

test('Kubernetes alias isolates matching namespaces and selectors', () => {
  const plan = structuredClone(require('../fixtures/kubernetes/provider-aliases.json'));
  const service = 'kubernetes_service_v1.east';
  const deployment = 'kubernetes_deployment_v1.east';
  const own = (alias, target) => ['kubernetes_namespace_v1.' + alias, target, 'containment', []];
  const keep = r => !['kubernetes_service_v1.west', 'kubernetes_deployment_v1.west'].includes(r.address);
  plan.resource_changes = plan.resource_changes.filter(keep);
  plan.configuration.root_module.resources = plan.configuration.root_module.resources.filter(keep);
  const serviceChange = plan.resource_changes.find(r => r.address === service).change;
  const template = plan.resource_changes.find(r => r.address === deployment).change.after.spec[0].template[0];
  assert.deepEqual(serviceChange.after.spec[0].selector, template.metadata[0].labels);
  check(plan, [own('east', service), own('east', deployment), [service, deployment, 'association', ['resource']]]);
  configured(plan, deployment).provider_config_key = 'kubernetes.west';
  check(plan, [own('east', service), own('west', deployment)]);
  configured(plan, deployment).provider_config_key = 'kubernetes.east';
  delete serviceChange.after.spec[0].selector;
  serviceChange.after_unknown = { spec: [{ selector: true }] };
  check(plan, [own('east', service), own('east', deployment)]);
});

test('AWS regional override requires a VPC reference for an unknown subnet owner', () => {
  const plan = structuredClone(require('../fixtures/compatibility/1.9.8/overrides/plan.json'));
  const subnet = 'aws_subnet.paris';
  assert.equal(plan.resource_changes.find(r => r.address === subnet).change.after_unknown.vpc_id, true);
  check(plan, [['aws_vpc.paris', subnet, 'containment', ['reference']]]);
  delete configured(plan, subnet).expressions.vpc_id;
  check(plan, []);
});

test('Cloudflare zone references remain dependencies when the ID is unknown', () => {
  const plan = structuredClone(require('../fixtures/cloudflare-captured/create.json'));
  const dns = 'cloudflare_dns_record.www';
  assert.equal(plan.resource_changes.find(r => r.address === dns).change.after_unknown.zone_id, true);
  const worker = ['cloudflare_d1_database.content', 'cloudflare_r2_bucket.assets',
    'cloudflare_workers_kv_namespace.cache', 'cloudflare_worker.api']
    .map(source => [source, 'cloudflare_worker_version.api', 'dependency', ['reference']]);
  check(plan, [...worker, ['cloudflare_zone.example', dns, 'dependency', ['reference']]]);
  delete configured(plan, dns).expressions.zone_id;
  check(plan, worker);
});

test('Azure ARM identity disambiguates same-name resource groups', () => {
  const prefix = '/subscriptions/00000000-0000-0000-0000-00000000000';
  const group = n => prefix + n + '/resourceGroups/demo';
  const target = 'azurerm_virtual_network.net';
  const plan = synthetic('azurerm', [
    ['azurerm_resource_group.first', { name: 'demo', id: group(1) }],
    ['azurerm_resource_group.second', { name: 'demo', id: group(2) }],
    [target, { id: group(2) + '/providers/Microsoft.Network/virtualNetworks/v', resource_group_name: 'demo' }],
  ]);
  check(plan, [['azurerm_resource_group.second', target, 'containment', []]]);
  const { change } = plan.resource_changes.find(r => r.address === target);
  delete change.after.id;
  change.after_unknown = { id: true };
  check(plan, []);
});

test('Google network identity requires the exact project and a known value', () => {
  const id = project => 'projects/' + project + '/global/networks/demo';
  const target = 'google_compute_subnetwork.subnet';
  const plan = synthetic('google', [
    ['google_compute_network.first', { id: id('demo-east') }],
    ['google_compute_network.second', { id: id('demo-west') }],
    [target, { network: id('demo-west') }],
  ]);
  check(plan, [['google_compute_network.second', target, 'connection', ['configured-value']]]);
  const { change } = plan.resource_changes.find(r => r.address === target);
  delete change.after.network;
  change.after_unknown = { network: true };
  check(plan, []);
});
