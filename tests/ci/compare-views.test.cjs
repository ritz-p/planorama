const test = require('node:test');
const assert = require('node:assert/strict');
const {views,positions,movement,edgeCount,galleryPlan,placements,dimensions} =
  require('../../scripts/compare-views.cjs');

test('view study separates module, focus and preset selection', () => {
  const selected = views('state:module.app.aws_instance.x','state:module.app');
  assert.deepEqual(selected[0][1],[]);
  assert.deepEqual(selected.find(([,args])=>args.includes('--focus'))[1],
    ['--focus','state:module.app.aws_instance.x']);
  assert.deepEqual(selected.at(-1)[1],['--modules','state:module.app']);
  assert.deepEqual(views('resource').at(-1)[1],['--config','examples/planorama.toml','--preset','review']);
});

test('view movement preserves state and deposed identities', () => {
  const resource=(state,deposed,x)=>({identity:{state,address:'aws_instance.x',mode:'managed',deposed},
    bounds:{x,y:8}});
  const before=positions({resource_geometry:{records:[
    resource('a',null,1),resource('b',null,2),resource('a','old',1),{bounds:null}
  ]}});
  const after=positions({resource_geometry:{records:[
    resource('b',null,3),resource('a',null,1),resource('c',null,1)
  ]}});
  assert.deepEqual(movement(before,after),{
    shift:'1/2',hidden:1,omitted:[['a','aws_instance.x','managed','old']]
  });
});

test('view study counts relationships across states', () => {
  const svg='<metadata id="state-a-architecture-relationships">[{&quot;from&quot;:&quot;a&quot;}]</metadata>'+
    '<metadata id="state-b-architecture-relationships">[{},{}]</metadata>'+
    '<path data-cross-state="true"/><path data-source="a"/>';
  assert.equal(edgeCount(svg),4);
  assert.throws(()=>edgeCount('<svg/>'),/Missing/);
  assert.equal(dimensions('<svg width="6244" height="1208">').fit,20);
});

test('placement comparisons retain independent cards without adding edges', () => {
  const rows=galleryPlan().resource_changes;
  const svg='<metadata id="architecture-relationships">[]</metadata>'+rows.map((r,i)=>
    '<g id="resource-'+i+'" data-terraform-address="'+r.address+'">\n'+
    '<rect x="60" y="'+(140*i)+'" width="360" height="120"/>\n</g>').join('');
  const trials=placements(svg);
  assert.equal(trials.length,4);
  for (const trial of trials) {
    assert.equal(trial.edges,0);
    assert.deepEqual([...trial.svg.matchAll(/data-terraform-address="([^"]+)"/g)].map(m=>m[1]),
      rows.map(r=>r.address));
    assert.ok(trial.html.includes(trial.svg));
  }
  assert.ok(trials[2].fit>trials[0].fit);
  assert.throws(()=>placements(svg+'<path data-cross-state="true"/>'),/independent/);
  assert.throws(()=>placements(svg.replace('width="360"','width="440"')),/no longer fits/);
});
