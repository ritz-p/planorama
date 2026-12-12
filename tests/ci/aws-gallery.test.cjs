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
