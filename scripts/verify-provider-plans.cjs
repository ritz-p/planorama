const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const {execFileSync} = require('node:child_process');
const {catalog} = require('./provider-catalog.cjs');
const {changes,structural} = require('./provider-schema-diff.cjs');

const {checkLink,sample,verifyRules}=require('./provider-relationships.cjs');

function schemaChanges(previous, current) {
  if (!previous.resource_schemas || !current.resource_schemas) throw Error('Missing managed schemas');
  const metadata=/\/(type|required|sensitive|optional|computed|nesting_mode)$/;
  return changes(structural(previous),structural(current))
    .filter(c=>c.kind!=='changed' || c.path.endsWith('/deprecated') || metadata.test(c.path))
    .map(c=>metadata.test(c.path) && !/\/(attributes|block_types)\/[^/]+$/.test(c.path)
      ? c : {path:c.path,kind:c.path.endsWith('/deprecated') && c.after===true?'deprecated':c.kind});
}

function objectSchema(type) {
  while (Array.isArray(type) && ['list','set','map'].includes(type[0])) type=type[1];
  if (type?.[0]==='object') return {attributes:Object.fromEntries(Object.entries(type[1]).map(([k,v])=>[k,{type:v}]))};
}

function checkSchema(entry, schema) {
  const errors = [];
  for (const type of entry.types) if (!schema.resource_schemas[type]) errors.push(type);
  for (const [type,attr,target] of entry.rules) {
    if (target.startsWith('data.') && !schema.data_source_schemas?.[target.slice(5)]) errors.push(target);
    let block=schema.resource_schemas[type]?.block;
    for (const field of attr.split('.')) {
      const a=block?.attributes?.[field], b=block?.block_types?.[field];
      if (!a && !b) {errors.push(type+'.'+attr);break;}
      block=a?.nested_type ?? b?.block ?? objectSchema(a?.type);
    }
  }
  return errors;
}

function verify(entry,binary,compare) {
  const root=fs.mkdtempSync(path.join(os.tmpdir(),'planorama-tf-'));
  const key=entry.source.split('/')[1];
  const env={PATH:process.env.PATH,HOME:root,CHECKPOINT_DISABLE:'1',TF_IN_AUTOMATION:'1'};
  if (process.env.TF_PLUGIN_CACHE_DIR) env.TF_PLUGIN_CACHE_DIR=process.env.TF_PLUGIN_CACHE_DIR;
  const tf=(cwd,...args)=>execFileSync('terraform',args,{cwd,env,encoding:'utf8',maxBuffer:256*1024*1024,timeout:300000});
  const write=(cwd,file,data)=>fs.writeFileSync(path.join(cwd,file),JSON.stringify(data));
  function install(version) {
    const cwd=path.join(root,version || 'latest');
    fs.mkdirSync(cwd);
    write(cwd,'versions.tf.json',{terraform:{required_providers:{[key]:{source:entry.source,version}}}});
    tf(cwd,'init','-no-color','-input=false','-backend=false');
    const installed=JSON.parse(tf(cwd,'version','-json')).provider_selections['registry.terraform.io/'+entry.source];
    const schema=JSON.parse(tf(cwd,'providers','schema','-json')).provider_schemas['registry.terraform.io/'+entry.source];
    if (!schema || !installed || (version && installed!==version)) throw Error('Schema mismatch for '+key);
    return {cwd,installed,schema};
  }
  try {
    const {cwd,schema}=install(entry.version);
    const missing=checkSchema(entry,schema);
    if (missing.length) throw Error('Unsupported by pinned schema: '+missing.join(', '));
    const resources={[entry.type]:{sample:entry.values}};
    if (key==='digitalocean') resources.digitalocean_droplet={web:{name:'planorama',region:'nyc3',image:'ubuntu-24-04-x64',size:'s-1vcpu-1gb',vpc_uuid:'${digitalocean_vpc.sample.id}'}};
    write(cwd,'sample.tf.json',{resource:resources});
    fs.writeFileSync(path.join(cwd,'plan.tftest.hcl'),'mock_provider "'+key+'" {}\nrun "verify" {\n command = plan\n}\n');
    const stream=tf(cwd,'test','-json','-verbose');
    const line=stream.split('\n').find(l=>l.includes('"test_plan":'));
    const plan=JSON.parse(line).test_plan;
    const input={format_version:plan.plan_format_version,resource_changes:plan.resource_changes};
    if (!input.resource_changes.some(row=>row.type===entry.type && row.change.actions.includes('create'))) throw Error(entry.source);
    let pair;
    if (key==='digitalocean') {
      pair=sample(entry.source,['digitalocean_droplet','vpc_uuid','digitalocean_vpc'],'sample','web');
      if (!input.resource_changes.some(r=>r.address===pair.to && r.change.after_unknown?.vpc_uuid)) throw Error('Missing mock VPC reference');
      input.configuration=pair.input.configuration;
    }
    write(cwd,'plan.json',input);
    for (const format of ['svg','html']) {
      const file='diagram.'+format;
      execFileSync(binary,['plan.json','--format',format,'-o',file],{cwd,env,stdio:'pipe'});
      const content=fs.readFileSync(path.join(cwd,file),'utf8');
      if (pair) checkLink(content,pair,'containment');
      if (!content.includes(entry.name) || !content.includes(entry.type+'.sample')) throw Error('Missing '+entry.name);
    }
    verifyRules(entry,binary);
    const result={source:entry.source,pinned:entry.version,references:entry.rules.length,boundaries:entry.groups};
    if (compare) {
      const candidate=install();
      result.latest=candidate.installed;
      result.changes=schemaChanges(schema,candidate.schema);
      result.missing=checkSchema(entry,candidate.schema);
    }
    return result;
  } finally {
    fs.rmSync(root,{recursive:true,force:true});
  }
}

if (require.main===module) {
  const selected=process.argv[2] || 'all';
  const entries=catalog().filter(p=>selected==='all' || p.source===selected);
  if (!entries.length) throw Error('Unknown provider');
  const binary=path.resolve(process.env.PLANORAMA_BIN || 'target/release/planorama');
  let failed=false;
  for (const entry of entries) {
    try {
      const report=verify(entry,binary,process.argv.includes('--compare'));
      console.log(JSON.stringify(report));
      if (report.missing?.length || report.changes?.length) failed=true;
    } catch(e) {
      console.error(entry.source+': '+e.message.split('\n')[0].slice(0,450));
      failed=true;
    }
  }
  if (failed) process.exitCode=1;
}
module.exports = {schemaChanges,checkSchema};
