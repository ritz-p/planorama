const test = require('node:test');
const assert = require('node:assert/strict');
const {catalog, select, generate, validateInput} = require('../../scripts/aws-cases.cjs');

test('AWS case IDs select reproducible plans with explicit relationships', () => {
  const entries = catalog();
  assert.equal(select(entries).length, 100);
  for (const id of ['alb-5-2', 'lambda-6-1', 'az-7-3', 'sns-8-4', 'module-9-4']) {
    const [entry] = select(entries, id);
    const {json, metadata} = generate(entry);
    assert.equal(metadata.sha256, generate(catalog().find(c => c.id === id)).metadata.sha256);
    assert.ok(metadata.description && metadata.question && metadata.expected.length);
    assert.ok(JSON.parse(json).resource_changes.length);
  }
  const {metadata} = generate(select(entries, 'alb-5-2')[0]);
  assert.ok(metadata.expected.some(e => e.source === 'aws_ecs_service.app_1' &&
    e.field === 'load_balancer.target_group_arn' && e.target === 'aws_lb_target_group.pool_1'));
  assert.throws(() => select([entries[0], entries[0]]), /Duplicate/);
  assert.throws(() => select(entries, 'missing'), /Unknown/);
});

test('AWS cases reject absent targets, missing references and mismatched evidence', () => {
  const {json, metadata:{expected}} = generate(select(catalog(), 'lambda-5-2')[0]);
  function reject(mutate) {
    const plan = JSON.parse(json);
    mutate(plan);
    assert.throws(() => validateInput({plan, expected}), /Invalid|Missing/);
  }
  reject(plan => plan.resource_changes.shift());
  reject(plan => delete plan.configuration.root_module.resources[2].expressions.dead_letter_config);
  reject(plan => { plan.resource_changes[2].change.after.dead_letter_config[0].target_arn = 'errors-1'; });
  reject(plan => { plan.configuration.root_module.resources[2].expressions.dead_letter_config[0]
    .target_arn.references = ['aws_sqs_queue.absent.arn']; });
});
