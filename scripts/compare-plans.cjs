'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');

const escape = text => String(text).replace(/[&<>"']/g, ch => ({
  '&':'&amp;', '<':'&lt;', '>':'&gt;', '"':'&quot;', "'":'&apos;'
})[ch]);

function label(node) {
  return node.state + ' · ' + node.address + (node.deposed == null ? '' : ' · deposed ' + node.deposed);
}

function parsePlan(text) {
  return JSON.parse(text.replace(/^\uFEFF+/, ''));
}

function removedLinks(diff) {
  const key = r => JSON.stringify([r.state, r.address, r.deposed ?? null, !!r.component]);
  const originals = new Map(diff.resources.changed.map(c => [key(c.after), c.before]));
  const old = r => originals.get(key(r)) ?? r;
  return diff.relationships.removed.map(link => ({...link, from:old(link.from), to:old(link.to)}));
}

function replacements(plan) {
  return (plan.resource_changes || []).filter(r => {
    const actions = r.change?.actions ?? [];
    return Array.isArray(actions) && actions.includes('create') && actions.includes('delete');
  }).map(r => ({state:'default', address:r.address, deposed:r.deposed ?? null}));
}

function marks(diff, side, planned, removed = removedLinks(diff)) {
  const colors = new Map();
  const add = (r, color) => colors.set(label(r), color);
  const after = side === 'after';
  for (const link of after ? diff.relationships.added : removed) {
    add(link.from, '#4762ad');
    add(link.to, '#4762ad');
  }
  for (const change of diff.resources.changed) add(change[side], '#955000');
  for (const r of diff.resources[after ? 'added' : 'removed']) add(r, after ? '#007652' : '#bb3150');
  if (after) for (const r of planned) add(r, '#773ec2');
  for (const r of diff.resources.unknown) add(r, '#58616c');
  return colors;
}

function picture(svg, colors) {
  const titles = new Map([...colors].map(([text,color]) => [escape(text),color]));
  const marked = svg.replace(/(<g [^>]*><title>)([^<]*)(<\/title><rect [^>]*?)stroke="#[0-9a-fA-F]{6}"/g,
    (full, start, title, middle) => titles.has(title)
      ? start + title + middle + 'stroke="' + titles.get(title) + '" stroke-width="3"' : full);
  return 'data:image/svg+xml;base64,' + Buffer.from(marked).toString('base64');
}

function report(diff, before, after, plan) {
  if (diff.schema_version !== 1) throw new Error('Unsupported Planorama diff schema');
  const {resources:r, relationships:e} = diff;
  const planned = replacements(plan);
  const removed = removedLinks(diff);
  const card = (name, color, items) => '<section style="--accent:'+color+'"><h2>'+name+
    ' <b>'+items.length+'</b></h2>' + (items.length ? '<ul>'+items.map(i => '<li>'+escape(i)+'</li>').join('')+'</ul>' : '') + '</section>';
  const edge = link => label(link.from) + (link.direction === 'directed' ? ' → ' : ' ↔ ') +
    label(link.to) + ' · ' + link.kind;
  const change = row => label(row.before) + ' → ' + label(row.after) +
    (row.fields.length ? ' · ' + row.fields.join(', ') : '');
  const diagram = (side, svg) => '<img alt="'+side+' architecture" src="'+picture(svg,marks(diff,side,planned,removed))+'">';
  return '<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">'+
    '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; img-src data:; style-src \'unsafe-inline\'">'+
    '<title>Planorama · Architecture comparison</title><style>'+
    'body{margin:0;background:#f4f6fa;color:#16263e;font:16px/1.5 system-ui}main{max-width:1360px;margin:auto;padding:3vw}'+
    'header{color:#12675a;letter-spacing:.14em;font-size:13px;font-weight:700}h1{margin:.2em 0;font-size:clamp(24px,4vw,40px)}'+
    'p{color:#455674;max-width:84ch}article{display:flex;overflow:auto;align-items:start;background:white;border:1px solid #d0dbea;border-radius:10px}'+
    'img{width:50%;min-width:370px;flex:none}input:checked~article img{width:auto;min-width:0}label{display:inline-block;padding:10px 4px}'+
    'aside{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,350px),1fr));gap:12px;margin:18px 0}'+
    'section{background:#fff;border-top:4px solid var(--accent);padding:15px 18px;border-radius:6px}h2{margin:0;color:var(--accent);font-size:16px}'+
    'b{float:right}ul{padding:0;list-style:none;margin:8px 0 0}li{overflow-wrap:anywhere;font:14px/1.6 monospace;border-top:1px solid #edf0f4;padding:6px 0}'+
    '@media print{input,label{display:none}article img{width:50%!important;min-width:0!important}section{break-inside:avoid}}</style>'+
    '<main><header>PLANORAMA / SNAPSHOTS</header><h1>Architecture comparison</h1>'+
    '<p>Added and removed items compare snapshots. Replacement actions come from the second plan. Unknown matches are excluded from link changes.</p>'+
    '<input type="checkbox" id="actual"><label for="actual">Show at original size</label><article>'+
    diagram('before',before)+diagram('after',after)+'</article><aside>'+
    card('Added','#007652',r.added.map(label))+card('Removed','#bb3150',r.removed.map(label))+
    card('Changed or moved','#955000',r.changed.map(change))+card('New links','#4762ad',e.added.map(edge))+
    card('Removed links','#4762ad',removed.map(edge))+card('Unknown matches','#58616c',r.unknown.map(label))+
    card('Planned replacements','#773ec2',planned.map(label))+
    '</aside><p>Blue outlines mark endpoints of changed links. Resource status takes priority. See the lists for overlapping changes.</p></main></html>';
}

function build(cli, before, after, output) {
  const inputs = [before, after].map(p => path.resolve(p));
  const root = path.resolve(output);
  const read = file => fs.readFileSync(path.join(root,file),'utf8');
  const run = (...args) => execFileSync(cli, ['diff',...inputs,...args], {maxBuffer:64000000});
  fs.mkdirSync(root, {mode:0o700});
  const diff = JSON.parse(run());
  run('--svg-dir', path.join(root,'diagrams'));
  run('--format','markdown','-o',path.join(root,'changes.md'));
  const page = report(diff,read('diagrams/before.svg'),read('diagrams/after.svg'),parsePlan(fs.readFileSync(inputs[1],'utf8')));
  fs.writeFileSync(path.join(root,'index.html'),page,{flag:'wx'});
}

module.exports = {report, replacements, marks, parsePlan};
if (require.main === module) {
  if (process.argv.length !== 6) throw new Error('Expected CLI, before plan, after plan and a new directory');
  build(...process.argv.slice(2));
}
