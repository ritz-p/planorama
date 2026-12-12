'use strict';

const assert = require('node:assert/strict');
const test = require('node:test');
const { cases, evaluate, score, metrics } = require('../../scripts/provider-accuracy.cjs');

test('Provider links distinguish scopes, aliases and ambiguous or missing evidence', async () => {
  const rows = cases();
  assert.equal(rows.length, 192);
  for (const row of rows) {
    const result = await evaluate(row);
    assert.equal(result.fp + result.fn, 0, row.name + ' ' + result.input);
  }
});

test('Accuracy accounting distinguishes direction, evidence and duplicate relationships', () => {
  const a = { from: 'a', to: 'b', kind: 'dependency', direction: 'directed', evidence: ['reference'] };
  const reversed = { ...a, from: 'b', to: 'a' };
  const wrong = { ...a, evidence: [] };
  const result = metrics([score([a], [a, a]), score([a], [reversed, wrong]), score([], [])]);
  assert.deepEqual(result, { tp: 1, fp: 3, fn: 1, tn: 1, precision: 0.25, recall: 0.5 });
  assert.equal(metrics([score([], [])]).recall, null);
  assert.equal(metrics([score([], [])]).precision, null);
  assert.equal(score([{ ...a, direction: 'undirected' }], [{ ...reversed, direction: 'undirected' }]).tp, 1);
});
