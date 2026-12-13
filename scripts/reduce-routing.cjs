'use strict';

const fs = require('node:fs');
const {spawnSync} = require('node:child_process');
const {createHash} = require('node:crypto');

function project(plan, removed) {
  const changes = plan.resource_changes;
  const resources = plan.configuration?.root_module?.resources;
  if (!Array.isArray(changes) || !Array.isArray(resources) || changes.length !== resources.length ||
      Object.keys(plan).some(k => !['format_version','configuration','resource_changes'].includes(k)) ||
      Object.keys(plan.configuration).join() !== 'root_module' ||
      Object.keys(plan.configuration.root_module).join() !== 'resources')
    throw Error('Expected a flat synthetic corpus plan');
  const byAddress = new Map(changes.map(c => [c.address,c]));
  if (byAddress.size !== changes.length || new Set(resources.map(r => r.address)).size !== resources.length)
    throw Error('Duplicate address');
  const keep = r => !removed.has(r.address);
  const projected = resources.map(r => {
    const change = byAddress.get(r.address);
    if (!change || r.mode !== 'managed' || change.mode !== r.mode || r.address !== r.type+'.'+r.name ||
        change.type !== r.type || change.name !== r.name || !/^[\w-]+\.[\w-]+$/.test(r.address) ||
        change.change?.actions?.join() !== 'create' ||
        Object.keys(r).some(k => !['type','name','address','mode','expressions'].includes(k)))
      throw Error('Expected matching managed creates');
    const expressions = Object.entries(r.expressions ?? {}).map(([key,value]) => {
      if (Object.keys(value).join() !== 'references' || !Array.isArray(value.references))
        throw Error('Expected only reference lists');
      const references = value.references.filter(ref => {
        const address = ref.split('.').slice(0,2).join('.');
        if (!byAddress.has(address)) throw Error('External reference');
        return !removed.has(address);
      });
      return [key,{references}];
    });
    return {...r,expressions:Object.fromEntries(expressions.filter(([,v]) => v.references.length))};
  });
  return {...plan,resource_changes:changes.filter(keep),configuration:{root_module:{resources:projected.filter(keep)}}};
}

function measure(binary, plan) {
  const result = spawnSync(binary, ['-','--format','svg','--timings','-o','-'], {
    input:JSON.stringify(plan), encoding:'utf8', maxBuffer:40000000, timeout:35000, killSignal:'SIGKILL'
  });
  if (result.error?.code === 'ETIMEDOUT') return null;
  if (result.error || result.status !== 0 || !result.stdout.includes('<svg'))
    throw Error('Renderer failed');
  const timings = Object.fromEntries([...result.stderr.matchAll(/ stage=(\w+) inclusive_ms=([\d.]+)/g)]
    .map(m => [m[1],Number(m[2])]));
  const ms = timings.routing + timings.routing_spacing;
  if (!Number.isFinite(ms)) throw Error('Missing routing timings');
  return {ms,resources:plan.resource_changes.length,sha256:createHash('sha256').update(result.stdout).digest('hex')};
}

function reduce(plan, threshold, budget, run) {
  project(plan, new Set());
  const before = run(plan);
  if (!before || before.ms < threshold) throw Error('Routing time not reproduced');
  let attempts = 0, best = plan;
  for (let width = Math.floor(plan.resource_changes.length / 2); width && attempts < budget; width = Math.floor(width / 2)) {
    for (let end = best.resource_changes.length; end > 0 && attempts < budget;) {
      const start = Math.max(0,end-width);
      const removed = new Set(best.resource_changes.slice(start,end).map(r => r.address));
      end = start;
      if (removed.size === best.resource_changes.length) continue;
      const trial = project(best,removed);
      attempts++;
      if (run(trial)?.ms >= threshold) best = trial;
    }
  }
  if (best === plan) throw Error('No reduction within budget');
  const after = run(best);
  if (!after || after.ms < threshold) throw Error('Final replay failed');
  return {before,after,attempts,best};
}

if (require.main === module) {
  const [binary,input,output,ms,trials = '24',...extra] = process.argv.slice(2);
  if (!binary || !input || !output || extra.length || !/^[1-9]\d*$/.test(ms) || +ms >= 35000 ||
      !/^[1-9]\d*$/.test(trials) || +trials > 128)
    throw Error('Usage: node scripts/reduce-routing.cjs BINARY SYNTHETIC_PLAN NEW_OUTPUT MIN_MS [TRIALS 1..128]');
  const {best,...summary} = reduce(JSON.parse(fs.readFileSync(input,'utf8')), +ms, +trials, p => measure(binary,p));
  fs.writeFileSync(output, JSON.stringify(best)+'\n', {flag:'wx',mode:0o600});
  console.log(JSON.stringify(summary));
}
module.exports = {project,reduce};
