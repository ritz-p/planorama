'use strict';

const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {execFile} = require('node:child_process');
const {promisify} = require('node:util');
const execute = promisify(execFile);

function sample(text) {
  const field = key => text.match(new RegExp('^' + key + ':\\s+(\\d+) kB$', 'm'))?.[1];
  const rss = Number(field('Rss')), anonymous = Number(field('Anonymous'));
  if (!Number.isFinite(anonymous) || !Number.isFinite(rss) || anonymous > rss) return null;
  return {rss, anonymous, nonAnonymous: rss - anonymous};
}

function summary(rows) {
  const result = {runs: rows.length};
  for (const key of ['peakKiB','wallMs','cpuMs','routingMs','spacingMs','routingPeakKiB','spacingPeakKiB',
    'samples','rss','anonymous','nonAnonymous']) {
    const values = rows.map(r => r[key]).filter(Number.isFinite).sort((a,b) => a-b);
    const n = values.length;
    result[key] = n ? {n, min: values[0], median: (values[(n-1)>>1] + values[n>>1])/2, max: values[n-1]} : null;
  }
  return result;
}

function timings(stderr) {
  const result = {};
  for (const [stage,name] of [['routing','routing'],['routing_spacing','spacing']]) {
    const lines = stderr.split('\n').filter(s => s.includes(' stage=' + stage + ' '));
    if (!lines.length) continue;
    const times = lines.map(s => Number(s.match(/ inclusive_ms=([\d.]+)/)?.[1]));
    const peaks = lines.map(s => Number(s.match(/ process_peak_rss_kib_at_end=(\d+)/)?.[1]));
    result[name+'Ms'] = times.reduce((a,b) => a+b,0);
    result[name+'PeakKiB'] = Math.max(...peaks);
  }
  return result;
}

function observe(processId, executable) {
  let peak = null, samples = 0, failed = false;
  const timer = setInterval(() => {
    try {
      const id = fs.readFileSync('/proc/'+processId+'/task/'+processId+'/children','utf8').trim();
      if (!/^\d+$/.test(id)) return;
      const proc = '/proc/'+id;
      if (fs.readlinkSync(proc+'/exe') !== executable) return;
      const row = sample(fs.readFileSync(proc+'/smaps_rollup','utf8'));
      if (!row || !row.rss) return;
      samples++;
      if (!peak || row.rss > peak.rss) peak = row;
    } catch (e) {
      if (!['ENOENT','ESRCH'].includes(e.code)) failed = true;
    }
  }, 8);
  return () => {
    clearInterval(timer);
    if (failed) throw Error('Unable to read smaps_rollup');
    return {samples,...peak};
  };
}

async function measure(root, binary, input, cpu, variant, expected) {
  const directory = fs.mkdtempSync(path.join(root, 'run-'));
  const output = path.join(directory, variant === 'longName' ? 'output-extended-00.svg' : 'output.svg');
  const usage = path.join(directory,'usage');
  const env = {...process.env, LC_ALL:'C'};
  if (variant === 'environment') env.PLANORAMA_RSS_PADDING = 'x'.repeat(1000);
  if (variant === 'existing') fs.writeFileSync(output,expected);
  if (variant === 'copy') {
    const copy = path.join(directory,'engine');
    fs.copyFileSync(binary,copy);
    fs.chmodSync(copy,0o700);
    binary = copy;
  }
  const entry = path.join(directory,'render');
  fs.symlinkSync(binary,entry);
  const pending = execute('/usr/bin/time',['-f','%M %e %U %S','-o',usage,
    'taskset','-c',String(cpu),entry,input,'--timings','-o',output],{env,maxBuffer:16777216});
  const stop = observe(pending.child.pid,binary);
  let metrics, stderr;
  try {
    ({stderr} = await pending);
  } finally {
    metrics = stop();
  }
  const [peakKiB,wall,user,system] = fs.readFileSync(usage,'utf8').trim().split(/\s+/).map(Number);
  if (![peakKiB,wall,user,system].every(Number.isFinite)) throw Error('Missing resource usage');
  const svg = fs.readFileSync(output);
  if (!svg.length || (expected && !svg.equals(expected))) throw Error('SVG mismatch');
  fs.rmSync(directory,{recursive:true,force:true});
  return {svg, metrics:{peakKiB,wallMs:Math.round(wall*1000),cpuMs:Math.round((user+system)*1000),
    ...metrics,...timings(stderr)}};
}

function schedule(conditions, round, lane) {
  const order = [...conditions];
  const offset = lane % order.length;
  order.push(...order.splice(0,offset));
  return round % 2 ? order.reverse() : order;
}

async function compare([source, before, after, count, affinity, ...extra]) {
  const rounds = Number(count), cpus = affinity?.split(',').map(Number);
  if (extra.length || !source || !before || !after || !Number.isSafeInteger(rounds) || rounds < 2 ||
      rounds % 2 || !/^\d+(,\d+)*$/.test(affinity) || new Set(cpus).size !== cpus.length ||
      !cpus.every(Number.isSafeInteger)) throw Error('Invalid benchmark arguments');
  const root = fs.mkdtempSync(path.join(os.tmpdir(),'planorama-memory-'));
  try {
    const input = path.resolve(source);
    const a = fs.realpathSync(before), b = fs.realpathSync(after);
    const controls = a === b;
    const conditions = controls ? ['fresh','copy','existing','longName','environment'] : ['before','after'];
    const results = Object.fromEntries(conditions.map(k => [k,[]]));
    const expected = (await measure(root,a,input,cpus[0],'warmup')).svg;
    if (!controls) await measure(root,b,input,cpus[0],'warmup',expected);
    for (let round=0; round<rounds; round++) {
      const workers = cpus.map(async (cpu,lane) => {
        for (const variant of schedule(conditions,round,lane)) {
          const {metrics} = await measure(root,variant === 'after' ? b : a,input,cpu,variant,expected);
          results[variant].push(metrics);
        }
      });
      const completed = await Promise.allSettled(workers);
      const failure = completed.find(r => r.status === 'rejected');
      if (failure) throw failure.reason;
    }
    return {rounds,parallelism:cpus.length,intervalMs:8,svgIdentical:true,
      groups:Object.fromEntries(conditions.map(k => [k,summary(results[k])]))};
  } finally {
    fs.rmSync(root,{recursive:true,force:true});
  }
}

module.exports = {sample,summary,timings,schedule};
if (require.main === module) compare(process.argv.slice(2)).then(
  result => console.log(JSON.stringify(result,null,2)),
  error => {
    console.error(error.message === 'SVG mismatch' ? 'SVG mismatch' :
      'Measurement failed. Check the input, executable, even round count, CPU affinity and Linux tools.');
    process.exitCode = 1;
  }
);
