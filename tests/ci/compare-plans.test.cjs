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
