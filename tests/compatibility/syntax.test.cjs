'use strict';

const assert = require('node:assert/strict');
const test = require('node:test');
const { graph } = require('../../scripts/plan-trials.cjs');
const matrix = require('../../scripts/syntax-matrix.cjs');
const terraform = require('../../scripts/terraform-combinations.cjs');

test('Nested indexed references merge with explicit dependencies across lifecycle operations', async () => {
  assert.equal(matrix.size, 110592);
  for (let i = 0; i < 36; i++) {
    const index = (i % 3) + 3 * (i % 4) + 12 * i + 432 * ((i * 59) % 256);
    await matrix.check(index);
  }
  await matrix.check(matrix.size - 1);
});

test('Terraform generator spans local and direct module inputs without external providers', () => {
  const inputs = Array.from({ length: terraform.size }, (_, index) => terraform.source(index).hcl);
  assert.equal(new Set(inputs).size, 2048);
  assert.ok(inputs.every(hcl => !hcl.includes('provider ') && hcl.includes('module.consumer.value')));
  assert.equal(inputs.filter(hcl => hcl.includes('payload = local.ids')).length, 512);
  assert.equal(inputs.filter(hcl => hcl.includes('depends_on')).length, 1024);
  assert.throws(() => terraform.source(terraform.size), /Invalid Terraform case/);
});

test('AWS aliases preserve regions without converting unverified role hints into account evidence', async () => {
  const plan = require('../fixtures/accounts-plan.json');
  const { nodes } = await graph(plan);
  for (const name of ['east', 'west', 'other', 'alias']) {
    const scope = nodes.find(r => r.address === 'aws_s3_bucket.' + name).scope;
    assert.equal(scope.region, name === 'west' ? 'us-west-2' : 'us-east-1');
    assert.equal(scope.account, null);
  }
});
