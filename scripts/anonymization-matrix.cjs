'use strict';

const assert = require('node:assert/strict');
const { hash, render, run } = require('./plan-trials.cjs');

const size = 10000;
const types = ['aws_s3_bucket', 'aws_cloudwatch_log_group', 'aws_iam_role', 'terraform_data'];
const operations = [['create'], ['update'], ['delete'], ['create', 'delete'], ['no-op']];

function sample(index) {
  if (!Number.isInteger(index) || index < 0 || index >= size) throw Error('Invalid privacy sample');
  const num = String(index).padStart(5, '0');
  const markers = {
    account: '9000000' + num,
    subscription: '10000000-2222-3333-4444-5000000' + num,
    project: 'test-project-' + num,
    ip: '192.0.2.' + (1 + index % 253),
    domain: 'tenant-' + num + '.invalid',
    email: 'contact-' + num + '@example.invalid',
    tag: 'test_tag_' + num,
    japanese: '検証専用' + num,
    special: 'escape' + num + '<&>"',
    secret: 'FICTIONAL_CREDENTIAL_' + num,
  };
  const category = Object.keys(markers)[index % 10];
  const token = markers[category];
  const resources = [], resource_changes = [], expected = [];
  let mask = Math.floor(index / 10) % 64;
  for (const [i, type] of types.entries()) {
    const name = 'hidden_' + num + '_' + i;
    const address = type + '.' + name;
    const references = [];
    for (const parent of resources) {
      if (mask & 1) {
        references.push(parent.address + '.id');
        expected.push(parent.type + '>' + type);
      }
      mask >>= 1;
    }
    const item = { mode: 'managed', type, name, address };
    resources.push({ ...item, expressions: { input: { references } } });
    const actions = operations[(i + Math.floor(index / 640)) % operations.length];
    const value = { ...markers, tags: { [markers.tag]: token } };
    const change = { actions, before: actions[0] === 'create' && actions.length === 1 ? null : value,
      after: actions[0] === 'delete' ? null : value, after_sensitive: { secret: true } };
    resource_changes.push({ ...item, address: address + '[' + JSON.stringify(token) + ']', index: token,
      provider_name: type === 'terraform_data' ? 'terraform.io/builtin/terraform' : 'registry.terraform.io/hashicorp/aws',
      change });
  }
  const plan = { format_version: '1.2', resource_changes, configuration: { root_module: { resources } } };
  return { category, markers, expected: expected.sort(), plan };
}
const rejected = ['--diagnostics', '--layout-diagnostics', '--timings', '--html-diagnostics',
  '--html-semantic-diagnostics', '--list-modules'];

function encodings(marker) {
  const bytes = Buffer.from(marker);
  return [...new Set([marker, bytes.toString('hex'), bytes.toString('base64'), encodeURIComponent(marker),
    marker.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;'),
    JSON.stringify(marker).slice(1, -1)])];
}

function inspectGraph(text, expected) {
  const parsed = JSON.parse(text);
  const ids = new Map(parsed.resources.map(r => [r.identity.id, r.type]));
  assert.equal(ids.size, types.length);
  assert.deepEqual([...ids.values()].sort(), [...types].sort());
  assert.ok(parsed.relationships.every(r => r.kind === 'dependency' && r.direction === 'directed'));
  assert.deepEqual(parsed.relationships.map(r => ids.get(r.from.id) + '>' + ids.get(r.to.id)).sort(), expected);
  return ids;
}

function inspectDiagram(text, ids, expected, html) {
  const match = text.match(/<metadata id="architecture-relationships">([^<]*)<\/metadata>/);
  const edges = match ? JSON.parse(match[1].replaceAll('&quot;', '"').replaceAll('&lt;', '<')
    .replaceAll('&gt;', '>').replaceAll('&amp;', '&')) : [];
  assert.ok(edges.every(e => e.kind === 'dependency' && e.directionality === 'directed'));
  assert.deepEqual(edges.map(e => ids.get(e.from) + '>' + ids.get(e.to)).sort(), expected);
  const counts = [...text.matchAll(/>([a-z-]+) \((\d+)\)<\/text>/g)].map(m => m[1] + '=' + m[2]);
  assert.ok(counts.length >= 5);
  const actions = [];
  if (html) {
    const data = text.match(/<script id="viewer-data" type="application\/json">([^<]*)<\/script>/);
    for (const node of JSON.parse(data[1])) actions.push(ids.get(node.identity) + '=' + node.action);
    assert.equal(actions.length, types.length);
  }
  return { counts, actions: actions.sort() };
}

async function check(index) {
  const { plan, expected, category, markers } = sample(index);
  const active = markers[category];
  const forbidden = [...Object.values(markers), plan.resource_changes[0].name].flatMap(encodings);
  const positive = encodings(category === 'special' ? active.split('<')[0] : active);
  const clean = text => assert.ok(!forbidden.some(token => text.includes(token)), 'Exposed marker at ' + index);
  const baseline = {};
  for (const anonymize of [false, true]) {
    let ids;
    for (const format of ['json', 'svg', 'html']) {
      const { stdout, stderr, code } = await render(plan, format, anonymize ? ['--anonymize'] : []);
      assert.equal(code, 0);
      if (anonymize) {
        clean(stdout);
        clean(stderr);
      } else {
        assert.ok(positive.some(token => stdout.includes(token)), 'Missing positive control at ' + index + '/' + format);
      }
      if (format === 'json') ids = inspectGraph(stdout, expected);
      else {
        const result = inspectDiagram(stdout, ids, expected, format === 'html');
        if (anonymize) assert.deepEqual(result, baseline[format]);
        else baseline[format] = result;
      }
    }
  }
  const option = rejected[index % rejected.length];
  const report = await render(plan, option.startsWith('--html') ? 'html' : 'svg', ['--anonymize', option]);
  assert.equal(report.code, 1);
  assert.equal(report.stdout, '');
  assert.match(report.stderr, /anonymize/);
  clean(report.stderr);
  return { category, option, input: hash(JSON.stringify(plan)), edges: expected.length, actions: baseline.html.actions };
}

async function main() {
  const inputs = new Set();
  const categories = {}, refusals = {}, lifecycle = {};
  let edges = 0;
  const summary = await run(size, async index => {
    const item = await check(index);
    inputs.add(item.input);
    categories[item.category] = (categories[item.category] || 0) + 1;
    refusals[item.option] = (refusals[item.option] || 0) + 1;
    for (const action of item.actions) {
      const label = action.split('=')[1];
      lifecycle[label] = (lifecycle[label] || 0) + 1;
    }
    edges += item.edges;
  });
  assert.equal(inputs.size, size);
  console.log(JSON.stringify({ ...summary, unique: inputs.size, edges, categories, refusals, lifecycle }, null, 2));
}

module.exports = { check, encodings, sample, size };
if (require.main === module) main().catch(error => { console.error(error); process.exitCode = 1; });
