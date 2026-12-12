'use strict';

const assert = require('node:assert/strict');
const { graph, hash, run } = require('./plan-trials.cjs');

const shapes = [undefined, 0, 'east'];
const paths = ['', 'module.stack', 'module.stack[0].module.app', 'module.stack["east"].module.app[0]'];
const operations = ['create', 'update', 'delete', 'replace', 'no-op', 'moved', 'import', 'deposed', 'create-first'];
const values = ['known', 'null', 'unknown', 'sensitive'];
const size = 256 * shapes.length * paths.length * operations.length * values.length;

function sample(index) {
  if (!Number.isInteger(index) || index < 0 || index >= size) throw Error('Invalid syntax sample');
  function choose(items) {
    const item = items[index % items.length];
    index = Math.floor(index / items.length);
    return item;
  }
  const instance = choose(shapes);
  const module = choose(paths);
  const operation = choose(operations);
  const value = choose(values);
  const suffix = instance === undefined ? '' : '[' + JSON.stringify(instance) + ']';
  const prefix = module ? module + '.' : '';
  const resources = [], resource_changes = [], references = [], depends_on = [], sources = [];
  const base = name => ({ address: 'terraform_data.' + name, name, mode: 'managed', type: 'terraform_data' });
  const provider_name = 'terraform.io/builtin/terraform';
  for (const name of ['a', 'b', 'c', 'd']) {
    const ref = index & 3;
    index >>= 2;
    const item = base(name);
    const address = prefix + item.address + suffix;
    resources.push(item);
    resource_changes.push({ ...item, address, provider_name, module_address: module || undefined, index: instance,
      change: { actions: ['create'], before: null, after: {}, after_unknown: { output: true } } });
    if (ref & 1) references.push(item.address + suffix + '.output');
    if (ref & 2) depends_on.push(item.address);
    if (ref) sources.push(address);
  }
  const input = resource_changes[0].change;
  if (value === 'unknown') input.after_unknown.input = true;
  else input.after.input = value === 'null' ? null : 'example';
  if (value === 'sensitive') input.after_sensitive = { input: true };
  const sink = base('sink');
  resources.push({ ...sink, expressions: { input: { references } }, depends_on });
  const target = prefix + sink.address;
  const actions = { replace: ['delete', 'create'], 'create-first': ['create', 'delete'],
    moved: ['no-op'], import: ['no-op'], deposed: ['no-op'] }[operation] || [operation];
  const change = { actions, before: { input: 'before' }, after: { input: 'after' } };
  if (actions[0] === 'no-op') change.before = change.after;
  if (operation === 'delete') change.after = null;
  if (operation === 'create') change.before = null;
  if (operation === 'import') change.importing = { id: 'example' };
  const current = { ...sink, address: target, provider_name, change, module_address: module || undefined };
  if (operation === 'moved') current.previous_address = prefix + 'terraform_data.previous';
  resource_changes.push(current);
  if (operation === 'deposed') {
    resource_changes.push({ ...current, deposed: 'deadbeef', change: { actions: ['delete'], before: {}, after: null } });
  }
  let root_module = { resources };
  if (module.includes('module.app')) root_module = { module_calls: { app: { module: root_module } } };
  if (module) root_module = { module_calls: { stack: { module: root_module } } };
  const plan = { format_version: '1.2', resource_changes, configuration: { root_module } };
  return { plan, operation, value, target, sources };
}

async function check(index) {
  const { plan, operation, value, sources, target } = sample(index);
  const { nodes, edges } = await graph(plan);
  const expected = plan.resource_changes.map(r => [r.address, r.deposed || null]);
  assert.deepEqual(nodes.map(r => [r.address, r.deposed]).sort(), expected.sort(), 'Identities at ' + index);
  assert.equal(new Set(nodes.map(r => r.identity.id)).size, nodes.length);
  assert.deepEqual(edges.map(e => e.from).sort(), sources.sort(), 'References at ' + index);
  assert.ok(edges.every(e => e.to === target && e.direction === 'directed' && e.kind === 'dependency' &&
    e.evidence.length === 1 && e.evidence[0] === 'reference'));
  return { operation, value, input: hash(JSON.stringify(plan)), edges: edges.length };
}

async function main() {
  const inputs = new Set();
  const rows = {};
  let edges = 0;
  const summary = await run(size, async index => {
    const entry = await check(index);
    inputs.add(entry.input);
    edges += entry.edges;
    const key = entry.operation + '/' + entry.value;
    rows[key] = (rows[key] || 0) + 1;
  });
  assert.equal(inputs.size, size);
  console.log(JSON.stringify({ ...summary, unique: inputs.size, edges, rows }, null, 2));
}

module.exports = { check, sample, size };
if (require.main === module) main().catch(error => { console.error(error); process.exitCode = 1; });
