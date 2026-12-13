const {spawnSync} = require('node:child_process');
const {createHash} = require('node:crypto');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

function plan(nodes) {
  return JSON.stringify({
    format_version: '1.2',
    resource_changes: nodes.map(({expressions, ...node}) => ({
      ...node,
      provider_name: 'registry.terraform.io/hashicorp/' + node.type.split('_')[0],
      change: {actions: ['create'], before: null, after: {}, after_unknown: {id: true}},
    })),
    configuration: {root_module: {resources: nodes}},
  });
}

function bipartite(size) {
  const name = i => 'n' + String(i).padStart(3, '0');
  const address = i => 'aws_s3_bucket.' + name(i);
  const references = Array.from({length: size}, (_, i) => address(i) + '.id');
  return plan(Array.from({length: 2 * size}, (_, i) => ({
    address: address(i), type: 'aws_s3_bucket', name: name(i), mode: 'managed',
    expressions: i < size ? {} : {tags: {references}},
  })));
}

function azureNetwork() {
  const nodes = [];
  function add(type, fields = {}) {
    const name = 'r' + nodes.length;
    const expressions = {};
    for (const [key, value] of Object.entries(fields)) {
      const [index, attr] = value.split('.');
      const {address} = nodes[index];
      expressions[key] = {references: [address + '.' + attr, address]};
    }
    nodes.push({address: type + '.' + name, type, name, mode: 'managed', expressions});
  }
  const group = {resource_group_name: '1.name'};
  const named = {...group, name: '0.result'};
  const regional = {...named, location: '1.location'};
  add('random_string');
  add('azurerm_resource_group', {name: '0.result'});
  add('azurerm_iothub', regional);
  add('azurerm_iothub_shared_access_policy', {...group, iothub_name: '2.name'});
  add('azurerm_iothub_dps', regional);
  add('azurerm_virtual_network', regional);
  add('azurerm_subnet', {...named, virtual_network_name: '5.name'});
  for (let i = 0; i < 3; i++) add('azurerm_private_dns_zone', group);
  for (const zone of [7, 8, 9]) {
    add('azurerm_private_dns_zone_virtual_network_link', {
      ...named, private_dns_zone_name: zone + '.name', virtual_network_id: '5.id',
    });
  }
  for (let i = 0; i < 2; i++) add('azurerm_private_endpoint', {...regional, subnet_id: '6.id'});
  add('azurerm_private_dns_a_record', {
    ...group, name: '2.event_hub_events_namespace', records: '13.custom_dns_configs', zone_name: '8.name',
  });
  return plan(nodes);
}

function measure(binary, input, report) {
  const result = spawnSync(binary, ['-', '--format', 'svg', '--timings',
    '--layout-diagnostics-json', report, '-o', '-'], {
    input, encoding: 'utf8', timeout: 60000, killSignal: 'SIGKILL', maxBuffer: 8 * 1024 * 1024,
  });
  if (result.error?.code === 'ETIMEDOUT') return {status: 'timeout', limitMs: 60000};
  if (result.error) throw result.error;
  if (result.status !== 0) throw Error(result.signal || result.stderr);
  const {summary} = JSON.parse(fs.readFileSync(report, 'utf8'));
  const stages = Object.fromEntries([...result.stderr.matchAll(/stage=(\w+) inclusive_ms=([\d.]+)/g)]
    .map(([, key, value]) => [key, Number(value)]));
  const totalMs = Number(result.stderr.match(/timings: total_ms=([\d.]+)/)?.[1]);
  const {crossings, independent_overlap_length: overlap} = summary.visible_straight_sections;
  const metrics = {totalMs, routingMs: stages.routing, spacingMs: stages.routing_spacing,
    paths: summary.routed_paths, crossings, overlap};
  if (!Object.values(metrics).every(Number.isFinite) || !metrics.paths) throw Error('Incomplete routing metrics');
  return {status: 'ok', ...metrics, sha256: createHash('sha256').update(result.stdout).digest('hex')};
}

const cases = {k55: () => bipartite(5), k66: () => bipartite(6), azure16: azureNetwork};
module.exports = Object.keys(cases);

if (require.main === module) {
  const binary = process.argv[2] || 'target/release/planorama';
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'planorama-routing-'));
  try {
    for (const [name, generate] of Object.entries(cases)) {
      const input = generate();
      const hashes = new Set();
      for (let trial = 1; trial <= 3; trial++) {
        const row = measure(binary, input, path.join(directory, name + '-' + trial + '.json'));
        console.log(JSON.stringify({name, trial, ...row}));
        if (name === 'k66' && row.status === 'ok' && row.overlap !== 0) {
          throw Error('Independent visible sections overlap by ' + row.overlap + ' px');
        }
        if (row.status === 'ok') hashes.add(row.sha256);
        else process.exitCode = 1;
      }
      if (hashes.size > 1) throw Error('Inconsistent SVG output for ' + name);
    }
  } finally {
    fs.rmSync(directory, {recursive: true, force: true});
  }
}
