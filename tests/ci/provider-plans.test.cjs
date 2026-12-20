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

test('nested schema flags and type changes include structural values', () => {
  const schema=a=>({resource_schemas:{vm:{block:{attributes:{network:{nested_type:{attributes:{id:a}}}}}}}});
  const a={type:'string',required:false,sensitive:true,description:'old'};
  const b={type:['set','number'],required:true,sensitive:false,description:'new'};
  assert.deepEqual(schemaChanges(schema(a),schema(b)),['required','sensitive','type'].map(key=>({
    path:'/resource_schemas/vm/block/attributes/network/nested_type/attributes/id/'+key,
    kind:'changed',before:a[key],after:b[key]
  })));
});

test('provider relationship checks require exact endpoints and evidence', () => {
  const {checkLink}=require('../../scripts/provider-relationships.cjs');
  const edge={from:'terraform:61-current',to:'terraform:62-current',kind:'containment',
    provenance:[{kind:'reference',from:'a',to:'b'}]};
  const check=(...edges)=>checkLink('<metadata id="architecture-relationships">'+JSON.stringify(edges)+'</metadata>',
    {from:'a',to:'b'},'containment');
  check(edge);
  for (const change of [{from:edge.to},{to:edge.from},{kind:'dependency'},{provenance:[]}]) {
    assert.throws(()=>check({...edge,...change}),/Expected/);
  }
  assert.throws(()=>check(edge,edge),/Expected/);
  assert.throws(()=>check(),/Expected/);
});
