const test = require('node:test');
const assert = require('node:assert/strict');
const {report, replacements, marks} = require('../../scripts/compare-plans.cjs');
const node = address => ({state:'default',address});
const empty = () => ({schema_version:1,resources:{added:[],removed:[],unknown:[],changed:[]},relationships:{added:[],removed:[]}});

test('comparison isolates SVG and escapes addresses even for unresolved matches', () => {
  const diff = empty();
  const hostile = '<script>alert("x")</script>';
  diff.resources.unknown.push(node(hostile));
  const html = report(diff,hostile,hostile,{});
  assert.ok(!html.includes('<script>'));
  assert.ok(html.includes('&lt;script&gt;'));
  assert.equal(html.match(/data:image\/svg\+xml;base64,/g).length,2);
  assert.throws(() => report({...diff,schema_version:2},'','',{}));
});

test('comparison shows link endpoints moves and planned replacement separately', () => {
  const diff = empty();
  const a = node('aws_instance.a'), b = node('aws_instance.b'), c = node('aws_subnet.c');
  assert.equal(marks(diff,'before',[]).size,0);
  const planned = replacements({resource_changes:[{...b,change:{actions:['delete','create']}},
    {...a,change:{actions:['update']}}]});
  assert.equal(planned.length,1);
  diff.resources.changed.push({before:a,after:b,fields:[]});
  diff.relationships.added.push({from:c,to:b,kind:'dependency',direction:'directed'});
  assert.equal(marks(diff,'before',planned).size,1);
  assert.equal(marks(diff,'after',planned).size,2);
  const svg = '<g id="slot-1"><title>default · aws_instance.b</title><rect stroke="#94a3b8"/></g>';
  const html = report(diff,svg,svg,{});
  assert.match(html,/aws_subnet.c → default · aws_instance.b/);
  assert.match(Buffer.from([...html.matchAll(/base64,([^"]+)/g)][1][1],'base64').toString(),/stroke-width="3"/);
});

test('comparison accepts leading plan byte order marks while preserving embedded text', () => {
  const {parsePlan} = require('../../scripts/compare-plans.cjs');
  const plan = {resource_changes:[{address:'a.\uFEFFb',change:{actions:['create','delete']}}]};
  for (const prefix of ['', '\uFEFF', '\uFEFF\uFEFF'])
    assert.deepEqual(parsePlan(prefix + JSON.stringify(plan)), plan);
  assert.throws(() => parsePlan('\uFEFF{'), SyntaxError);
});

test('comparison outlines only the matching deposed instance', () => {
  const diff = empty();
  diff.resources.removed.push({...node("aws_instance.a['name']"),deposed:'d123'});
  const svg = ['',' · deposed d123',' · deposed d456'].map((suffix,i) =>
    '<g id="slot-'+i+'"><title>default · aws_instance.a[&apos;name&apos;]'+suffix+'</title><rect stroke="#94a3b8"/></g>').join('');
  const page = report(diff,svg,svg,{});
  const [before,after] = [...page.matchAll(/base64,([^"]+)/g)].map(m => Buffer.from(m[1],'base64').toString());
  assert.match(before,/deposed d123<\/title><rect stroke="#bb3150" stroke-width="3"/);
  assert.equal(before.match(/stroke-width/g).length,1);
  assert.equal(after,svg);
});

test('comparison restores both removed endpoints without rewriting added or unrelated links', () => {
  const diff = empty();
  const a = node('a'), b = node('b'), c = node('c'), d = node('d');
  diff.resources.changed.push({before:a,after:b,fields:[]},{before:c,after:d,fields:[]});
  const edge = {from:b,to:d,kind:'dependency',direction:'directed'};
  diff.relationships.removed.push(edge,{...edge,from:{...b,state:'other'},to:{...d,deposed:'v1'}});
  diff.relationships.added.push(edge);
  const copy = structuredClone(diff);
  const page = report(diff,'','',{});
  assert.match(page,/New links[^<]*<b>1<\/b><\/h2><ul><li>default · b → default · d/);
  assert.match(page,/Removed links[^<]*<b>2<\/b><\/h2><ul><li>default · a → default · c/);
  assert.ok(page.includes('other · b → default · d · deposed v1'));
  assert.ok(!marks(diff,'before',[]).has('default · b'));
  assert.deepEqual(diff,copy);
});
