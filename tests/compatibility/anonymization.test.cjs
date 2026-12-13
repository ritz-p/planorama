'use strict';

const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const test = require('node:test');
const { render } = require('../../scripts/plan-trials.cjs');
const { check, sample } = require('../../scripts/anonymization-matrix.cjs');

test('Protected exports retain directed links and actions across ten marker categories', async () => {
  const categories = new Set(), refusals = new Set();
  for (let i = 0; i < 12; i++) {
    const index = i + 640 * (i % 5) + (i % 2 ? 630 : 170);
    const { plan } = sample(index);
    const row = await check(index);
    categories.add(row.category);
    refusals.add(row.option);
    const expected = plan.resource_changes.map(({ type, change }) => {
      const action = change.actions.length === 2 ? 'replace' :
        change.actions[0] === 'no-op' ? 'unchanged' : change.actions[0];
      return type + '=' + action;
    });
    assert.deepEqual(row.actions, expected.sort());
  }
  assert.equal(categories.size, 10);
  assert.equal(refusals.size, 6);
});

test('Anonymization refuses diagnostic and coverage file outputs before any write', async () => {
  const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'planorama-privacy-'));
  try {
    for (const flag of ['--coverage-report', '--coverage-report-json', '--layout-diagnostics-json']) {
      const { plan } = sample(637);
      const result = await render(plan, 'svg', ['--anonymize', flag, path.join(directory, 'report')]);
      assert.equal(result.code, 1);
      assert.equal(result.stdout, '');
      assert.match(result.stderr, /anonymize/);
      assert.deepEqual(fs.readdirSync(directory), []);
    }
  } finally {
    fs.rmSync(directory, { recursive: true, force: true });
  }
});

test('Anonymized unknown and ambiguous focus errors withhold the requested address', async () => {
  const name = 'private_focus_marker';
  const address = 'terraform_data.' + name;
  const entry = { address, type: 'terraform_data', name, mode: 'managed', change: { actions: ['no-op'], after: {} } };
  const plan = { format_version: '1.2', resource_changes: [entry,
    { ...entry, deposed: 'deadbeef', change: { actions: ['delete'], before: {}, after: null } }] };
  for (const [focus, reason] of [[address, 'ambiguous'], [address + '_absent', 'unknown']]) {
    for (const flags of [[], ['--anonymize'], ['--anonymize', '--no-anonymize']]) {
      const result = await render(plan, 'svg', [...flags, '--focus', focus]);
      assert.equal(result.code, 1);
      assert.equal(result.stdout, '');
      assert.ok(result.stderr.includes(reason + ' focus address'));
      assert.ok(result.stderr.includes('STATE:ADDRESS'));
      assert.equal(result.stderr.includes(name), flags.at(-1) !== '--anonymize');
    }
  }
});
