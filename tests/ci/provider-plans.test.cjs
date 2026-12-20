const test = require('node:test');
const assert = require('node:assert/strict');
const {execFileSync} = require('node:child_process');
const {checkSchema,schemaChanges} = require('../../scripts/verify-provider-plans.cjs');

test('provider support table matches all registered rules', () => {
  execFileSync(process.execPath,['scripts/provider-catalog.cjs']);
});

test('provider schema comparison detects drift and checks nested paths', () => {
  const entry={types:['vm'],rules:[['vm','target.id','data.lookup'],['vm','config.subnet','network']]};
  const baseline={resource_schemas:{vm:{block:{
    attributes:{target:{type:['list',['object',{id:'string'}]]}},
    block_types:{config:{block:{attributes:{subnet:{type:'string'}}}}}
  }}},data_source_schemas:{lookup:{}}};
  assert.deepEqual(checkSchema(entry,baseline),[]);
  const next=structuredClone(baseline);
  next.resource_schemas.new_type={};
  next.resource_schemas.vm.block.attributes.target.deprecated=true;
  delete next.resource_schemas.vm.block.block_types.config.block.attributes.subnet;
  assert.deepEqual(checkSchema(entry,next),['vm.config.subnet']);
  assert.deepEqual(schemaChanges(baseline,next),[
    {path:'/resource_schemas/new_type',kind:'added'},
    {path:'/resource_schemas/vm/block/attributes/target/deprecated',kind:'deprecated'},
    {path:'/resource_schemas/vm/block/block_types/config/block/attributes/subnet',kind:'removed'}
  ]);
});
