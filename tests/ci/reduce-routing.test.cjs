'use strict';

const {test} = require('node:test');
const assert = require('node:assert/strict');
const {project,reduce} = require('../../scripts/reduce-routing.cjs');

function sample() {
  const rows = ['a','ab','c','d'].map(name => ({
    address:'x.'+name, type:'x', name, mode:'managed'
  }));
  return {
    format_version:'1.2',
    resource_changes:rows.map(r => ({...r,change:{actions:['create']}})),
    configuration:{root_module:{resources:rows.map(r => ({...r,expressions:r.name === 'd'
      ? {value:{references:['x.a.id','x.ab']},name:{references:['x.a']}} : {}}))}}
  };
}

test('routing projection removes exact addresses from both plan sections and references', () => {
  const plan = sample();
  const projected = project(plan,new Set(['x.a']));
  assert.deepEqual(projected.resource_changes.map(c => c.name),['ab','c','d']);
  const resources = projected.configuration.root_module.resources;
  assert.deepEqual(resources.map(c => c.name),['ab','c','d']);
  assert.deepEqual(resources.at(-1).expressions,{value:{references:['x.ab']}});
  assert.deepEqual(plan,sample());
  plan.configuration.root_module.resources[0].depends_on = ['x.c'];
  assert.throws(() => project(plan,new Set()),/matching managed/);
});

test('routing reduction respects trial limits and requires a successful final replay', () => {
  const plan = sample();
  const run = p => ({ms:100*p.resource_changes.length});
  const result = reduce(plan,200,1,run);
  assert.equal(result.attempts,1);
  assert.equal(result.best.resource_changes.length,2);
  assert.equal(result.after.ms,200);
  assert.throws(() => reduce(plan,500,2,run),/not reproduced/);
  assert.throws(() => reduce(plan,200,1,p => p === plan ? run(p) : null),/No reduction/);
  let calls = 0;
  assert.throws(() => reduce(plan,200,1,p => ++calls === 3 ? null : run(p)),/Final replay/);
});
