'use strict';

const fs = require('node:fs');
const { execFile } = require('node:child_process');
const { createHash } = require('node:crypto');

const limits = { pr: 75, main: 500, nightly: 3000, full: Infinity };
const hash = value => createHash('sha256').update(value).digest('hex');

function cases(text, tier) {
  if (!Object.hasOwn(limits, tier)) throw new Error('Unknown tier');
  const ids = new Set();
  const rows = text.trim().split('\n').slice(0, limits[tier]).map(line => {
    const { id, plan } = JSON.parse(line);
    if (typeof id !== 'string' || !id || ids.has(id) || !plan || typeof plan !== 'object' || Array.isArray(plan))
      throw new Error('Missing plan or invalid or duplicate id');
    ids.add(id);
    const input = JSON.stringify(plan);
    return { id, input, digest: hash(input) };
  });
  return rows;
}

function run(cli, input, format) {
  return new Promise(resolve => {
    const start = performance.now();
    const proc = execFile('/usr/bin/time', ['-f', 'peak=%M', 'timeout', '-k', '1', '8',
      'prlimit', '--as=1500000000', '--core=0', '--', cli, '-', '--format', format, '-o', '-'],
    { maxBuffer: 40000000 }, (error, stdout, stderr) => {
      const rss = stderr.match(/peak=(\d+)\s*$/);
      const ms = Math.round(performance.now() - start);
      const result = { status: error ? error.code === 124 ? 'timeout' : 'error' : 'ok',
        ms, kib: rss ? Number(rss[1]) : null };
      if (!error) {
        try {
          Object.assign(result, inspect(format, stdout));
        } catch {
          result.status = 'invalid';
        }
      }
      resolve(result);
    });
    proc.stdin.on('error', error => { if (error.code !== 'EPIPE') throw error; });
    proc.stdin.end(input);
  });
}

function inspect(format, text) {
  if (format === 'json') {
    const graph = JSON.parse(text);
    const digest = rows => hash(JSON.stringify(rows.map(r => JSON.stringify(r)).sort()));
    return { resources: graph.resources.length, nodes: digest(graph.resources),
      edges: graph.relationships.length, relations: digest(graph.relationships) };
  }
  const size = text.match(/<svg\b[^>]*\bviewBox="([^"]+)"/);
  if (!size) throw new Error('Missing viewport');
  const ids = [...text.matchAll(/data-terraform-address="([^"]+)"/g)].map(m => m[1]).sort();
  return { visible: ids.length, addresses: hash(JSON.stringify(ids)), box: size[1], svg: hash(text) };
}

function differences(before, after) {
  if (before && (before.id !== after.id || before.digest !== after.digest))
    throw new Error('Case or input changed');
  const changes = [];
  for (const key of ['json', 'svg']) {
    const a = before?.[key], b = after[key];
    if (b.status !== 'ok') changes.push(key + '.' + b.status);
    else if (a && a.status !== 'ok') changes.push(key + '.recovered');
    else if (a) for (const field of key === 'json' ? ['nodes', 'relations'] : ['addresses', 'box', 'svg'])
      if (a[field] !== b[field]) changes.push(key + '.' + field);
  }
  return changes;
}

function svgTimeouts(manifest, report) {
  if (report?.version !== 1 || !Array.isArray(report.rows)) throw new Error('Invalid replay report');
  const inputs = cases(manifest, report.tier);
  if (report.rows.length !== inputs.length || report.rows.some((row, i) =>
    row?.id !== inputs[i].id || row.digest !== inputs[i].digest))
    throw new Error('Report and manifest differ');
  return inputs.filter((_, i) => report.rows[i].svg?.status === 'timeout');
}

function extract([manifest, report, directory, ...extra]) {
  if (!directory || extra.length) throw new Error('Expected MANIFEST REPORT NEW_DIRECTORY');
  const rows = svgTimeouts(fs.readFileSync(manifest, 'utf8'), JSON.parse(fs.readFileSync(report, 'utf8')));
  if (!rows.length) throw new Error('No SVG timeouts');
  fs.mkdirSync(directory, {mode: 0o700});
  const options = {flag:'wx', mode:0o600};
  const path = require('node:path');
  const lines = rows.map(({id, input}, i) => {
    fs.writeFileSync(path.join(directory, String(i + 1) + '.json'), input + '\n', options);
    return JSON.stringify({id, plan:JSON.parse(input)});
  });
  fs.writeFileSync(path.join(directory, 'cases.jsonl'), lines.join('\n') + '\n', options);
}

async function main(args) {
  if (args[0] === '--svg-timeouts') return extract(args.slice(1));
  const [cli, source, tier, output, previous] = args;
  const jobs = Number(process.env.REPLAY_JOBS || 2);
  if (!Number.isInteger(jobs) || jobs < 1 || jobs > 32) throw new Error('Invalid REPLAY_JOBS');
  const inputs = cases(fs.readFileSync(source, 'utf8'), tier);
  const baseline = previous ? JSON.parse(fs.readFileSync(previous, 'utf8')) : null;
  if (baseline && (baseline.version !== 1 || baseline.rows.length !== inputs.length ||
      baseline.rows.some((row, i) => row.id !== inputs[i].id || row.digest !== inputs[i].digest)))
    throw new Error('Baseline and manifest differ');
  const binary = hash(fs.readFileSync(cli));
  const start = performance.now(), rows = [];
  let index = 0;
  async function worker() {
    while (index < inputs.length) {
      const i = index++;
      const { id, digest, input } = inputs[i];
      const json = await run(cli, input, 'json');
      const svg = await run(cli, input, 'svg');
      const row = { id, digest, json, svg };
      rows[i] = { ...row, changes: differences(baseline?.rows[i], row) };
      if ((i + 1) % 1000 === 0) console.log(i + 1, id);
    }
  }
  await Promise.all(Array.from({length:jobs}, worker));
  const issues = rows.filter(r => r.changes.some(k => !k.endsWith('.recovered'))).length;
  const summary = { version: 1, binary, tier, jobs, count: rows.length,
    ms: Math.round(performance.now() - start), issues };
  fs.writeFileSync(output, JSON.stringify({ ...summary, rows }) + '\n', {flag:'wx'});
  console.log(summary);
  if (issues) process.exitCode = 1;
}

module.exports = { cases, inspect, differences, svgTimeouts };
if (require.main === module) main(process.argv.slice(2)).catch(e => {
  console.error(e.message);
  process.exitCode = 2;
});
