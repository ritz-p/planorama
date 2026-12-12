const assert = require('node:assert/strict');
const fs = require('node:fs');
const {execFileSync} = require('node:child_process');

const binary = process.argv[2];
const cases = JSON.parse(fs.readFileSync('tests/fixtures/azure/render-cases.json'));
for (const scenario of cases) {
  const changes = [], bindings = [];
  const providers = {};
  for (const row of scenario.nodes) {
    const {address, values = {}, refs = {}, provider, alias, tenant, change} = row;
    const mode = address.startsWith('data.') ? 'data' : 'managed';
    const type = address.split('.')[mode === 'data' ? 1 : 0];
    const prefix = type.split('_')[0];
    const source = 'registry.terraform.io/' + (provider ?? (prefix === 'azapi' ? 'azure/azapi' : 'hashicorp/' + prefix));
    const key = alias ?? prefix;
    providers[key] = {full_name: source, expressions: tenant ? {tenant_id: {constant_value: tenant}} : {}};
    changes.push({address, type, mode, provider_name: source, change: change ?? {actions: [mode === 'data' ? 'read' : 'create'], after: values}});
    bindings.push({address,type,mode,provider_config_key:key,expressions:Object.fromEntries(Object.entries(refs).map(([key,references])=>[key,{references}]))});
  }
  const input = JSON.stringify({format_version:'1.2',resource_changes:changes,configuration:{provider_config:providers,root_module:{resources:bindings}}});
  for (const format of ['svg','html']) {
    const render = (...flags) => execFileSync(binary,['-','-o','-','--format',format,...flags],{input,encoding:'utf8',maxBuffer:16*1024*1024});
    const diagram = render();
    for (const value of [...changes.map(n=>n.address),...scenario.labels ?? []]) assert.ok(diagram.includes(value),scenario.name+' missing '+value+' in '+format);
    for (const value of scenario.absent ?? []) assert.ok(!diagram.includes(value),scenario.name+' unexpected '+value+' in '+format);
    const edges = [...diagram.matchAll(/<(?:path|g) [^>]*data-edge-kind="([^"]+)"[^>]*><title>([^<]+)<\/title>/g)].map(m=>[m[1],m[2]]);
    for(const [kind,from,to] of scenario.edges ?? []) {
      const matches=edges.filter(([k,title])=>k===kind && title.startsWith('module.root.'+from+' ') && title.includes(' module.root.'+to+' ('));
      assert.equal(matches.length,1,scenario.name+' '+format+' '+JSON.stringify([kind,from,to,edges]));
    }
    for(const [kind,from,to] of scenario.forbidden ?? []) assert.ok(!edges.some(([k,title])=>k===kind && title.includes('module.root.'+from+' ') && title.includes('module.root.'+to+' ')),scenario.name+' false '+kind);
    if (scenario.private) {
      const anonymous = render('--anonymize');
      for(const value of scenario.private) assert.ok(!anonymous.includes(value),scenario.name+' disclosed '+value);
    }
  }
}
console.log(cases.length+' Azure relationship scenarios verified in SVG and HTML');
const os = require('node:os');
const path = require('node:path');
const temporary = fs.mkdtempSync(path.join(os.tmpdir(),'azure-states-'));
try {
  const id = '/subscriptions/00000000-0000-0000-0000-000000000001/resourceGroups/lab';
  function write(name, address, type, change) {
    const file = path.join(temporary,name+'.json');
    fs.writeFileSync(file, JSON.stringify({format_version:'1.2',resource_changes:[{address,type,mode:'managed',provider_name:'registry.terraform.io/azure/azapi',change}]}));
    return name+'='+file;
  }
  const parent = write('owner','azapi_resource.outside','azapi_resource',{actions:['no-op'],before:{id},after:{id}});
  const child = write('consumer','azapi_update_resource.patch','azapi_update_resource',{actions:['create'],after:{resource_id:id}});
  for(const format of ['svg','html']) {
    const args=['--state',parent,'--state',child,'-o','-','--format',format];
    const output=execFileSync(binary,args,{encoding:'utf8'});
    assert.ok(output.includes('azapi_resource.outside') && output.includes('azapi_update_resource.patch'));
    assert.ok(!output.includes('data-edge-kind="association"'),'Matched an ARM ID across state boundaries');
    const filtered=execFileSync(binary,[...args,'--changed-only'],{encoding:'utf8'});
    assert.ok(filtered.includes('azapi_update_resource.patch') && !filtered.includes('data-terraform-address="azapi_resource.outside"'));
  }
} finally {
  fs.rmSync(temporary,{recursive:true,force:true});
}
