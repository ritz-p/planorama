'use strict';

const { execFile } = require('node:child_process');
const { createHash } = require('node:crypto');
const { readFileSync } = require('node:fs');
const path = require('node:path');

const binary = process.env.PLANORAMA_BIN || path.resolve(__dirname, '../target/debug/planorama');
const hash = value => createHash('sha256').update(value).digest('hex');

function render(plan, format, options = []) {
  return new Promise((resolve, reject) => {
    const child = execFile(binary, ['-', '--format', format, '-o', '-', ...options],
      { timeout: 15000, maxBuffer: 4 * 1024 * 1024 }, (error, stdout, stderr) => {
        if (error && (!Number.isInteger(error.code) || error.killed)) reject(error);
        else resolve({ code: error?.code || 0, stdout, stderr });
      });
    child.stdin.on('error', error => {
      if (error.code !== 'EPIPE') reject(error);
    });
    child.stdin.end(JSON.stringify(plan));
  });
}

async function graph(plan) {
  const { code, stdout } = await render(plan, 'json');
  if (code !== 0) throw Error('Graph export failed with code ' + code);
  const parsed = JSON.parse(stdout);
  const ids = new Map(parsed.resources.map(item => [item.identity.id, item.address]));
  const edges = parsed.relationships.map(r => ({
    from: ids.get(r.from.id), to: ids.get(r.to.id), kind: r.kind, direction: r.direction, evidence: r.evidence,
  }));
  return { nodes: parsed.resources, edges };
}

async function run(count, visit) {
  const jobs = Number(process.env.PLAN_TRIAL_JOBS || 2);
  if (!Number.isInteger(jobs) || jobs < 1 || jobs > 12) throw Error('Expected PLAN_TRIAL_JOBS from 1 to 12');
  let next = 0;
  let failure;
  async function worker(workerId) {
    while (!failure && next < count) {
      const index = next++;
      try {
        await visit(index, workerId);
      } catch (error) {
        failure ||= error;
      }
      if ((index + 1) % 5000 === 0) console.error('Processed', index + 1);
    }
  }
  await Promise.all(Array.from({ length: Math.min(count, jobs) }, (_, i) => worker(i)));
  if (failure) throw failure;
  return { count, jobs, binary: hash(readFileSync(binary)) };
}

module.exports = { graph, hash, render, run };
