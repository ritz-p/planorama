const {execFileSync} = require('node:child_process');
const path = require('node:path');

const binary = path.resolve(process.env.CARGO_TARGET_DIR || 'target', 'release', 'planorama');

function render(plan, format, ...flags) {
  return execFileSync(binary, ['-', '-o', '-', '--format', format, ...flags],
    {input: JSON.stringify(plan), encoding: 'utf8', maxBuffer: 16 * 1024 * 1024});
}

function edges(diagram) {
  const paths = diagram.matchAll(/data-edge-kind="([^"]+)"[^>]*><title>module\.root\.(\S+) [^ ]+ module\.root\.(\S+) \(/g);
  return [...paths].map(([,kind,from,to]) => [kind, from, to].join(' ')).sort();
}

module.exports = {binary, render, edges};
