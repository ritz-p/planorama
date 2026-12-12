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
