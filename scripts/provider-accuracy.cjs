'use strict';

const assert = require('node:assert/strict');
const { graph, hash, run } = require('./plan-trials.cjs');

const providers = {
  aws: [
    ['aws_vpc', 'aws_subnet', 'vpc_id', 'owner'],
    ['aws_vpc', 'aws_route_table', 'vpc_id', 'owner'],
    ['aws_route_table', 'aws_route', 'route_table_id'],
    ['aws_iam_role', 'aws_lambda_function', 'role'],
    ['aws_lb', 'aws_lb_listener', 'load_balancer_arn'],
    ['aws_ecs_cluster', 'aws_ecs_service', 'cluster'],
  ],
  azurerm: [
    ['azurerm_virtual_network', 'azurerm_subnet', 'virtual_network_name'],
    ['azurerm_network_security_group', 'azurerm_subnet_network_security_group_association', 'network_security_group_id', 'link'],
    ['azurerm_subnet', 'azurerm_private_endpoint', 'subnet_id', 'link'],
    ['azurerm_resource_group', 'azurerm_role_assignment', 'scope', 'link'],
  ],
  google: [
    ['google_compute_network', 'google_compute_subnetwork', 'network'],
    ['google_compute_shared_vpc_host_project', 'google_compute_shared_vpc_service_project', 'host_project'],
    ['google_project', 'google_project_iam_member', 'project', 'scope'],
    ['google_compute_network', 'google_container_cluster', 'network'],
    ['google_cloud_run_v2_service', 'google_cloud_run_v2_service_iam_member', 'name'],
  ],
  cloudflare: [
    ['cloudflare_zone', 'cloudflare_dns_record', 'zone_id'],
    ['cloudflare_worker', 'cloudflare_worker_version', 'worker_id'],
    ['cloudflare_zero_trust_access_policy', 'cloudflare_zero_trust_access_application', 'policies'],
  ],
};

function referencePlan(provider, [origin, child, field], enabled) {
  const provider_name = 'registry.terraform.io/' + (provider === 'cloudflare' ? 'cloudflare' : 'hashicorp') + '/' + provider;
  const resources = [origin, origin, child].map((type, index) => {
    const name = ['source', 'unrelated', 'target'][index];
    return { address: type + '.' + name, type, name, mode: 'managed', provider_config_key: provider };
  });
  if (enabled) resources[2].expressions = { [field]: { references: [origin + '.source.id', origin + '.source'] } };
  const resource_changes = resources.map(({ address, mode, type, name }, i) => ({
    address, mode, type, name, provider_name,
    change: { actions: ['create'], before: null, after: {}, after_unknown: { [i === 2 ? field : 'id']: true } },
  }));
  const provider_config = { [provider]: { full_name: provider_name, name: provider } };
  return { format_version: '1.2', configuration: { provider_config, root_module: { resources } }, resource_changes };
}

function edge(from, to, kind, evidence = []) {
  return { from, to, kind, direction: kind === 'connection' ? 'undirected' : 'directed', evidence };
}

function explicit(provider, pair, enabled) {
  const [source, target, field, policy] = pair;
  const make = (kind, evidence) => edge(source + '.source', target + '.target', kind, evidence);
  const expected = [];
  if (enabled) {
    if (policy === 'scope') expected.push(make('containment'));
    else expected.push(make(policy === 'owner' ? 'containment' : 'dependency', ['reference']));
    if (policy === 'link') expected.push(make('connection'));
  }
  return { name: [source, target, field].join('/'), provider, plan: referencePlan(provider, pair, enabled), expected };
}

const kube = [
  ['kubernetes_ingress_v1.entry', 'kubernetes_service_v1.api'],
  ['kubernetes_ingress_v1.entry', 'kubernetes_secret_v1.tls'],
  ['kubernetes_service_v1.api', 'kubernetes_deployment_v1.api'],
  ['kubernetes_namespace_v1.app', 'kubernetes_service_v1.api'],
];

function kubernetes([from, to], enabled) {
  const plan = structuredClone(require('../tests/fixtures/kubernetes/ingress.json'));
  const keep = r => r.address === from || r.address === to;
  plan.resource_changes = plan.resource_changes.filter(keep);
  plan.configuration.root_module.resources = plan.configuration.root_module.resources.filter(keep);
  if (!enabled) plan.resource_changes.find(r => r.address === to).change.after.metadata[0].namespace = 'other';
  const relation = from.startsWith('kubernetes_namespace') ?
    edge(from, to, 'containment') : edge(from, to, 'association', ['resource']);
  return { name: from + '/' + to, provider: 'kubernetes', plan, expected: enabled ? [relation] : [] };
}

function scoped(provider, enabled) {
  const azure = provider === 'azurerm';
  const pair = azure ? ['azurerm_resource_group', 'azurerm_virtual_network', 'id'] :
    ['google_compute_network', 'google_compute_subnetwork', 'network'];
  const plan = referencePlan(provider, pair, false);
  const [first, second, child] = plan.resource_changes;
  const id = n => azure ? '/subscriptions/00000000-0000-0000-0000-00000000000' + n + '/resourceGroups/demo' :
    'projects/project-' + n + '/global/networks/demo';
  for (const [i, resource] of [first, second].entries()) {
    resource.change.after = { id: id(i + 1), name: 'demo' };
    delete resource.change.after_unknown;
  }
  const target = id(enabled ? 1 : 3);
  child.change.after = azure ?
    { resource_group_name: 'demo', id: target + '/providers/Microsoft.Network/virtualNetworks/app' } :
    { network: target };
  delete child.change.after_unknown;
  const relation = azure ? edge(first.address, child.address, 'containment') :
    edge(first.address, child.address, 'connection', ['configured-value']);
  return { name: pair.join('/') + '/identity', provider, plan, expected: enabled ? [relation] : [] };
}

function cases() {
  const rows = [];
  for (const enabled of [true, false]) {
    for (const [provider, pairs] of Object.entries(providers)) {
      for (const pair of pairs) rows.push(explicit(provider, pair, enabled));
    }
    for (const pair of kube) rows.push(kubernetes(pair, enabled));
    for (const provider of ['azurerm', 'google']) rows.push(scoped(provider, enabled));
  }
  const challenges = structuredClone(rows);
  for (const row of challenges) {
    row.challenge = true;
    const resources = row.plan.configuration.root_module.resources;
    if (row.provider === 'kubernetes') {
      const key = 'secondary';
      row.plan.configuration.provider_config[key] = {
        full_name: 'registry.terraform.io/hashicorp/kubernetes', alias: key,
      };
      for (const resource of resources) resource.provider_config_key = key;
      if (!row.expected.length) {
        resources[0].provider_config_key = 'primary';
        for (const item of row.plan.resource_changes) {
          if (item.change.after.metadata[0].namespace) item.change.after.metadata[0].namespace = 'app';
        }
      }
    } else if (row.name.endsWith('/identity')) {
      const [a, b, child] = row.plan.resource_changes;
      [a.change, b.change] = [b.change, a.change];
      if (row.expected.length) row.expected[0].from = b.address;
      else {
        const field = row.provider === 'google' ? 'network' : 'id';
        delete child.change.after[field];
        child.change.after_unknown = { [field]: true };
      }
    } else {
      const [origin, , field] = row.name.split('/');
      const address = row.expected.length ? resources[1].address : origin + '.absent';
      resources[2].expressions = { [field]: { references: [address, address + '.id'] } };
      for (const relation of row.expected) relation.from = address;
    }
  }
  rows.push(...challenges);
  const reverse = structuredClone(rows);
  for (const row of reverse) {
    row.plan.configuration.root_module.resources.reverse();
    row.plan.resource_changes.reverse();
    row.reversed = true;
  }
  return rows.concat(reverse);
}

function key(r) {
  const endpoints = [r.from, r.to];
  if (r.direction === 'undirected') endpoints.sort();
  return JSON.stringify([endpoints, r.kind, r.direction, r.evidence]);
}

function score(expected, actual) {
  const remaining = expected.map(key);
  let tp = 0;
  for (const edge of actual) {
    const position = remaining.indexOf(key(edge));
    if (position < 0) continue;
    remaining.splice(position, 1);
    tp++;
  }
  return { tp, fp: actual.length - tp, fn: remaining.length, tn: Number(!expected.length && !actual.length) };
}

async function evaluate(row) {
  const { nodes, edges } = await graph(row.plan);
  assert.deepEqual(nodes.filter(n => n.kind === 'resource').map(n => n.address).sort(),
    row.plan.resource_changes.map(r => r.address).sort());
  const byKind = {};
  for (const kind of new Set([...row.expected, ...edges].map(e => e.kind))) {
    byKind[kind] = score(row.expected.filter(e => e.kind === kind), edges.filter(e => e.kind === kind));
  }
  return { name: row.name, provider: row.provider, challenge: Boolean(row.challenge), reversed: Boolean(row.reversed),
    input: hash(JSON.stringify(row.plan)), positive: Boolean(row.expected.length),
    ...score(row.expected, edges), byKind, expected: row.expected, edges };
}

function metrics(rows) {
  const totals = {};
  for (const key of ['tp', 'fp', 'fn', 'tn']) totals[key] = rows.reduce((n, row) => n + row[key], 0);
  const { tp, fp, fn } = totals;
  return { ...totals, precision: tp + fp ? tp / (tp + fp) : null, recall: tp + fn ? tp / (tp + fn) : null };
}

async function main() {
  const rows = cases(), results = [];
  const summary = await run(rows.length, async i => { results[i] = await evaluate(rows[i]); });
  assert.equal(new Set(results.map(r => r.input)).size, rows.length);
  const provider = {}, kind = {};
  for (const name of [...Object.keys(providers), 'kubernetes']) {
    provider[name] = metrics(results.filter(r => r.provider === name));
  }
  for (const name of ['containment', 'connection', 'association', 'dependency']) {
    kind[name] = metrics(results.map(r => r.byKind[name]).filter(Boolean));
  }
  const total = metrics(results);
  console.log(JSON.stringify({ ...summary, total, provider, kind, results }, null, 2));
  if (total.fp || total.fn) process.exitCode = 1;
}

module.exports = { cases, evaluate, score, metrics };
if (require.main === module) main().catch(error => { console.error(error); process.exitCode = 1; });
