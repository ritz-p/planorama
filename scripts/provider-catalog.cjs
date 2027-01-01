const fs = require('node:fs');
const path = require('node:path');
const cases = require('../tests/fixtures/provider-plans.json');

function catalog() {
  const entries = new Map();
  for (const file of ['platforms','infrastructure']) {
    const code = fs.readFileSync(path.join(__dirname,'../src/provider/additional',file+'.rs'),'utf8');
    const providers = code.split(/\bProvider\s*{/).slice(1);
    for (const block of providers) {
      const [,source,name,types,roles] = block.match(/source:\s*"registry\.terraform\.io\/([^"]+)",\s*service:\s*"([^"]+)",\s*types:\s*&\[([^\]]+)\],\s*roles:\s*&\[([^\]]+)\]/) || [];
      if (!source || entries.has(source)) throw Error('Invalid catalog entry in '+file);
      const strings = text => [...text.matchAll(/"([^"]+)"/g)].map(m=>m[1]);
      const rules = [...roles.matchAll(/\(([^)]+)\)/g)].map(m=>strings(m[1]));
      if (!rules.length || rules.some(r=>r.length!==4) || strings(roles).length!==rules.length*4) throw Error(source);
      entries.set(source,{source,name,types:strings(types),rules});
    }
  }
  const boundaries = fs.readFileSync(path.join(__dirname,'../src/provider/additional/containment.rs'),'utf8').split('pub(crate) fn apply')[0];
  const parents = [...boundaries.matchAll(/\(\s*"([^"]+)",\s*"([^"]+)",?\s*\)/g)].map(m=>m[1]+'.'+m[2]);
  const result = cases.map(item=>{
    const entry = entries.get(item.source);
    if (!entry?.types.includes(item.type) || !entries.delete(item.source)) throw Error('Missing provider sample: '+item.source);
    const boundariesForEntry = entry.rules.filter(([ty,attr])=>parents.includes(ty+'.'+attr));
    return {...entry,...item,groups:boundariesForEntry.length,parents:boundariesForEntry};
  });
  if (entries.size || !parents.length || result.reduce((s,p)=>s+p.groups,0)!==parents.length) throw Error('Unmatched provider or boundary');
  return result;
}

function table() {
  const header = ['| Provider and version | Badge | Managed types | Reference rules | Boundary rules | Display level |',
    '| --- | --- | ---: | ---: | ---: | --- |'];
  return [...header,...catalog().map(p=>
    '| ['+p.source+' '+p.version+'](https://registry.terraform.io/providers/'+p.source+'/'+p.version+'/docs) | '+p.name+
    ' | '+p.types.length+' | '+p.rules.length+' | '+p.groups+' | '+(p.groups?'Containment':'Typed references')+' |')].join('\n');
}

if (require.main===module) {
  const file = path.join(__dirname,'../docs/resource-support.md');
  const original = fs.readFileSync(file,'utf8');
  const start = original.indexOf('| Provider and version |');
  const end = original.indexOf('\n\n',start);
  if (start<0 || end<0) throw Error('Missing provider table');
  const updated = original.slice(0,start)+table()+original.slice(end);
  if (process.argv[2]==='--write') fs.writeFileSync(file,updated);
  else if (updated!==original) throw Error('Run node scripts/provider-catalog.cjs --write');
}
module.exports = {catalog,table};
