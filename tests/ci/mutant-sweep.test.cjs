'use strict';

const {test} = require('node:test');
const assert = require('node:assert/strict');
const {combine,validate} = require('../../scripts/mutant-sweep.cjs');
const {pilots} = require('../../scripts/rust-mutant-filter.cjs');

test('sweep keeps name-based matches within the selected pilot files', () => {
  const suite = combine([pilots.reference]);
  const pattern = new RegExp(suite.filter);
  const mutation = ':12:4: replace compatible -> bool with true';
  assert.match('src/provider/aws/elbv2_tls.rs'+mutation, pattern);
  assert.doesNotMatch('src/plan/drift.rs'+mutation, pattern);
  assert.doesNotMatch('src/provider/aws/elbv2_tlsXrs'+mutation, pattern);
  assert.equal(suite.expected,3);
});

test('sweep combines pinned test targets without exact-only filtering', () => {
  const suite = combine(Object.values(pilots));
  assert.equal(suite.expected,33);
  assert.deepEqual(suite.targets,['--lib','--test=cli']);
  assert.equal(suite.files.length,new Set(suite.files).size);
  assert.equal(suite.tests.length,new Set(suite.tests).size);
  assert.ok(suite.tests.includes('plan::'));
  assert.ok(suite.tests.includes('diff_'));
  assert.ok(!suite.tests.some(test => test.startsWith('--')));
  assert.ok(new RegExp(suite.filter).test('src/view/anonymize.rs:20:2: replace Projection::metadata with ()'));
});

test('sweep rejects same-size selections that replace or duplicate a pilot', () => {
  const a = {source:'a.rs',filter:'alpha$', tests:[]};
  const b = {source:'b.rs',filter:'beta$', tests:[]};
  const first = 'a.rs:1:1: alpha';
  const second = 'b.rs:1:2: beta';
  validate([a,b],[first,second]);
  assert.throws(() => validate([a,b],[first,'a.rs:2:3: alpha']),/Wrong selection/);
  assert.throws(() => validate([a,b],[first,first]),/Duplicate/);
  assert.throws(() => validate([a,a],[first,second]),/Overlapping/);
});
