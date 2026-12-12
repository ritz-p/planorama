const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {inspect, measure} = require('../../scripts/aws-gallery.cjs');
const {report} = require('../layout-quality/fan-in.json');

const observed = {status:'failed', schema_version:1, limits:{complete:true}, counts:{text:3, frames:2},
  findings:[{category:'overlap'}, {category:'content-overflow'}]};

test('AWS gallery separates shared trunks from independent overlap and counts complete findings', () => {
  assert.ok(report.summary.visible_straight_sections.shared_trunk_length > 0);
  const metrics = measure(report, observed);
  assert.equal(metrics.independent, 0);
  assert.equal(metrics.edges, report.edges.length);
  assert.equal(metrics.nodes, report.states[0].resources);
  assert.equal(metrics.overlap, 1);
  assert.equal(metrics['content-overflow'], 1);
  assert.throws(() => measure(report, {...observed, limits:{complete:false}}), /incomplete/);
  assert.throws(() => measure({...report, limits:{...report.limits, findings_complete:false}}, observed), /incomplete/);
});

test('AWS gallery retains failures by ID without assigning zero measurements', async t => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'aws-gallery-'));
  t.after(() => fs.rmSync(dir, {recursive:true, force:true}));
  const cases = [{id:'broken', stage:'render', error:'<invalid>'}, {id:'one'}, {id:'two'}, {id:'missing'}];
  for (const {id} of cases.slice(1)) {
    fs.mkdirSync(path.join(dir, id));
    fs.writeFileSync(path.join(dir, id, 'layout.json'), JSON.stringify(report));
  }
  await inspect(dir, cases, 'test', ([one, two]) => {
    fs.writeFileSync(path.join(dir, 'presentation.json'), JSON.stringify([
      {file:two, status:'error', error:'browser failed'}, {file:one, ...observed}]));
    return false;
  });
  assert.equal(cases[1].metrics.overlap, 1);
  assert.equal(cases[2].error, 'browser failed');
  assert.match(cases[3].error, /Missing/);
  assert.deepEqual(cases.filter(c => !c.metrics).map(c => c.id), ['broken','two','missing']);
  const html = fs.readFileSync(path.join(dir, 'index.html'), 'utf8');
  assert.match(html, /&lt;invalid&gt;/);
  assert.match(html, /one\/diagram.svg/);
  assert.doesNotMatch(html, /two\/diagram.svg/);
});

test('AWS gallery clips unrelated frames in final coordinates once per edge', () => {
  const {occlusions} = require('../../scripts/aws-occlusion.cjs');
  const frame = (address,x,y) => ({identity:{address,state:null,deposed:null}, representation:'spatial',
    bounds:{x,y,width:10,height:10}, scopes:[]});
  const a = frame('a',100,100), b = frame('b',150,150), parent = frame('p',100,100);
  parent.bounds.width = 50;
  a.scopes.push({identity:{resource:parent.identity}});
  const records = [a,b,parent,frame('c',120,100),frame('d',150,120),frame('e',130,105)];
  const layout = {states:[{origin:[100,100],resources:6}], resource_geometry:{schema_version:1,records},
    edges:[{id:'route', identity:{source:{id:'terraform:61-current',state:null},target:{id:'terraform:62-current',state:null}},
      polyline:[[110,105],[155,105],[155,150]]}]};
  const result = occlusions(layout);
  assert.equal(result.count,1);
  assert.deepEqual(result.findings.map(f => [f.blocker.address,f.interval]),
    [['c',[[120,105],[130,105]]],['d',[[155,120],[155,130]]]]);
  layout.edges[0].polyline = [[110,105],[115,105],[115,155],[150,155]];
  assert.equal(occlusions(layout).count,0);
  records[3].bounds = null;
  assert.equal(occlusions(layout).count,null);
  delete layout.resource_geometry;
  assert.equal(occlusions(layout).count,null);
});

test('AWS gallery retains raw viewport ratios and distinguishes missing dimensions', () => {
  const sample = (width,height,aspect_ratio,whitespace_ratio) => measure({...report,canvas:{width,height},
    summary:{...report.summary,viewport_coverage:{aspect_ratio,whitespace_ratio,occupancy_ratio:1-whitespace_ratio}}},observed);
  const tall = sample(123,456,123/456,0.356789);
  assert.equal(tall.aspect_ratio,123/456);
  assert.equal(tall.whitespace_ratio,0.356789);
  assert.equal(tall.width,123);
  assert.equal(tall.height,456);
  const wide = sample(200,100,2,0);
  assert.deepEqual([wide.aspect_ratio,wide.occupancy_ratio,wide.whitespace_ratio],[2,1,0]);
  const missing = sample(undefined,100,Infinity,-1);
  assert.deepEqual([missing.width,missing.height,missing.aspect_ratio,missing.occupancy_ratio,missing.whitespace_ratio,missing.overlap],
    [null,100,null,null,null,1]);
});
