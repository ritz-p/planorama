'use strict';

const assert = require('node:assert/strict');
const { execFile } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { promisify } = require('node:util');
const { graph, hash, run } = require('./plan-trials.cjs');

const size = 2048;
const leaf = [
  'variable "payload" {}',
  'resource "terraform_data" "item" { input = var.payload }',
  'output "value" { value = terraform_data.item.output }',
].join('\n');
const nested = [
  'variable "payload" {}',
  'module "inner" {',
  '  source = "./inner"',
  '  payload = var.payload',
  '}',
  'output "value" { value = module.inner.value }',
].join('\n');

function cardinality(n, keyed) {
  return keyed ? 'for_each = toset(' + JSON.stringify(Array.from({ length: n }, (_, i) => 'k' + i)) + ')' : 'count = ' + n;
}

function source(index) {
  if (!Number.isInteger(index) || index < 0 || index >= size) throw Error('Invalid Terraform case');
  const seeds = 1 + (index & 3), copies = 1 + ((index >> 2) & 3);
  const keyed = index & 16, keyedModule = index & 32;
  const seed = keyed ? 'values(terraform_data.seed)' : 'terraform_data.seed';
  const producers = keyedModule ? 'values(module.producer)' : 'module.producer';
  const input = (index & 64) ? 'sensitive("demo")' : 'null';
  const local = Boolean(index & 1024);
  const sourceIds = local ? 'local.ids' : seed + '[*].output';
  const expr = (index & 128) ? 'length(' + sourceIds + ') > 0 ? ' + sourceIds + ' : []' : sourceIds;
  const via = (index & 256) ? 'reverse(' + producers + '[*].value)' : producers + '[*].value';
  return {
    seeds, copies, local, explicit: Boolean(index & 512),
    hcl: [
      'resource "terraform_data" "seed" {',
      '  ' + cardinality(seeds, keyed),
      '  input = ' + input,
      '}',
      'locals { ids = ' + seed + '[*].output }',
      'module "producer" {',
      '  source = "./producer"',
      '  ' + cardinality(copies, keyedModule),
      '  payload = ' + expr,
      '}',
      'module "consumer" {',
      '  source = "./consumer"',
      '  payload = ' + via,
      '}',
      'resource "terraform_data" "sink" {',
      '  input = module.consumer.value',
      (index & 512) ? '  depends_on = [terraform_data.seed]' : '',
      '}',
    ].join('\n'),
  };
}

async function main() {
  const terraform = path.resolve(process.env.TERRAFORM);
  assert.equal(hash(fs.readFileSync(terraform)), '7386e89a97d0f24024955acc79ccf693b75b97f7c6383cb9d966e7d59aa5b223',
    'Expected Terraform 1.9.8 for linux_amd64');
  assert.deepEqual(Object.keys(os.networkInterfaces()).filter(name => name !== 'lo'), [],
    'Use an isolated network namespace');
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'planorama-combinations-'));
  const results = Array(size);
  const inputs = new Set();
  try {
    const summary = await run(size, async (index, worker) => {
      const cwd = path.join(root, String(worker));
      const runTerraform = async args => (await promisify(execFile)(terraform, args, {
        cwd, timeout: 30000, maxBuffer: 4 * 1024 * 1024,
        env: { HOME: cwd, CHECKPOINT_DISABLE: '1', TF_IN_AUTOMATION: '1', PATH: '/usr/bin:/bin', GOMAXPROCS: '1' },
      })).stdout;
      const { hcl, seeds, copies, local, explicit } = source(index);
      const first = !fs.existsSync(cwd);
      if (first) {
        fs.mkdirSync(path.join(cwd, 'producer/inner'), { recursive: true });
        fs.mkdirSync(path.join(cwd, 'consumer'));
        fs.writeFileSync(path.join(cwd, 'producer/main.tf'), nested);
        fs.writeFileSync(path.join(cwd, 'producer/inner/main.tf'), leaf);
        fs.writeFileSync(path.join(cwd, 'consumer/main.tf'), leaf);
      }
      fs.writeFileSync(path.join(cwd, 'main.tf'), hcl);
      inputs.add(hash(hcl));
      if (first) await runTerraform(['init', '-backend=false', '-input=false', '-no-color']);
      await runTerraform(['plan', '-refresh=false', '-parallelism=1', '-input=false', '-out=saved', '-no-color']);
      const plan = JSON.parse(await runTerraform(['show', '-json', 'saved']));
      assert.ok(plan.complete && !plan.errored && plan.terraform_version === '1.9.8');
      const addresses = plan.resource_changes.map(r => r.address).sort();
      assert.equal(addresses.length, seeds + copies + 2);
      assert.ok(plan.resource_changes.every(r => r.provider_name === 'terraform.io/builtin/terraform'));
      const { nodes, edges } = await graph(plan);
      assert.deepEqual(nodes.map(r => r.address).sort(), addresses, 'Identities at ' + index);
      assert.ok(edges.every(e => addresses.includes(e.from) && addresses.includes(e.to)));
      const rootModule = plan.configuration.root_module;
      const payload = rootModule.module_calls.producer.expressions.payload.references;
      assert.equal(payload.includes('local.ids'), local);
      assert.equal(Object.hasOwn(rootModule, 'locals'), false);
      const consumers = edges.filter(e => e.from.startsWith('module.producer[') &&
        e.to === 'module.consumer.terraform_data.item');
      const direct = edges.filter(e => e.from.startsWith('terraform_data.seed[') && e.to === 'terraform_data.sink');
      const upstream = edges.filter(e => e.from.startsWith('terraform_data.seed[') && e.to.startsWith('module.producer['));
      const expected = new Set(['module.consumer.terraform_data.item>terraform_data.sink']);
      const producers = addresses.filter(address => address.startsWith('module.producer['));
      for (const producer of producers) expected.add(producer + '>module.consumer.terraform_data.item');
      for (const address of addresses.filter(a => a.startsWith('terraform_data.seed['))) {
        if (!local) for (const producer of producers) expected.add(address + '>' + producer);
        if (explicit) expected.add(address + '>terraform_data.sink');
      }
      const identified = edges.filter(e => !(local && upstream.includes(e)));
      assert.deepEqual(identified.map(e => e.from + '>' + e.to).sort(), [...expected].sort(), 'Endpoints at ' + index);
      assert.ok(edges.every(e => e.kind === 'dependency' && e.direction === 'directed'));
      assert.equal(consumers.length, copies);
      assert.equal(direct.length, explicit ? seeds : 0);
      assert.equal(edges.filter(e => e.from === 'module.consumer.terraform_data.item' && e.to === 'terraform_data.sink').length, 1);
      results[index] = { index, local, upstream: upstream.length, expectedUpstream: seeds * copies, nodes: nodes.length, edges: edges.length, copies, linked: consumers.length,
        explicit, expectedDirect: explicit ? seeds : 0, direct: direct.length };
    });
    assert.equal(inputs.size, size);
    const sum = key => results.reduce((n, r) => n + r[key], 0);
    console.log(JSON.stringify({ ...summary, unique: inputs.size, nodes: sum('nodes'), edges: sum('edges'),
      moduleEdges: sum('linked'), potentialModuleEdges: sum('copies'),
      explicitEdges: sum('direct'), potentialExplicitEdges: sum('expectedDirect'),
      upstream: [false, true].map(local => {
        const selected = results.filter(r => r.local === local);
        return { local, expected: selected.reduce((n, r) => n + r.expectedUpstream, 0),
          observed: selected.reduce((n, r) => n + r.upstream, 0) };
      }),
      digest: hash(JSON.stringify(results)), results }));
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

module.exports = { source, size };
if (require.main === module) main().catch(error => { console.error(error); process.exitCode = 1; });
