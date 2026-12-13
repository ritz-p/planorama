const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {execFileSync} = require('node:child_process');
const {catalog, select, generate} = require('../../scripts/aws-cases.cjs');
const {occlusions} = require('../../scripts/aws-occlusion.cjs');

const binary = process.env.LAYOUT_QUALITY_BINARY;
const address = endpoint => Buffer.from(endpoint.id.split(':')[1].split('-')[0], 'hex').toString();

function diagram(t, id, keep) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'aws-route-'));
  t.after(() => fs.rmSync(dir, {recursive:true, force:true}));
  const plan = JSON.parse(generate(select(catalog(), id)[0]).json);
  if (keep) {
    const accept = r => keep.test(r.address);
    plan.resource_changes = plan.resource_changes.filter(accept);
    const root = plan.configuration.root_module;
    root.resources = root.resources.filter(accept);
  }
  const data = path.join(dir, 'layout.json');
  const svg = execFileSync(binary, ['-', '-o', '-', '--layout-diagnostics-json', data],
    {input:JSON.stringify(plan), encoding:'utf8'});
  return {layout:JSON.parse(fs.readFileSync(data)), svg};
}

test('AWS routes avoid sibling subnets and topics while preserving association and delivery', {skip:!binary}, t => {
  for (const [id,keep] of [['az-7-4'],['az-8-4'],['az-8-4',/network$|routes_[012]$|(?:zone|bind)_[0126]$/],['sns-5-3']]) {
    const {layout} = diagram(t,id,keep);
    const sns = id.startsWith('sns');
    assert.equal(occlusions(layout).count,0,id);
    if (id==='az-7-4') {
      const metrics=layout.summary.visible_straight_sections;
      assert.ok(metrics.crossings<=2);
      assert.equal(metrics.independent_overlap_length,0);
    }
    const relation = sns ? 'aws_sns_topic_subscription.sub_3_0' : 'aws_route_table_association.bind_1';
    const {identity} = layout.edges.find(e => e.identity.relationship_resource === relation);
    assert.deepEqual([address(identity.source),address(identity.target),identity.directionality], sns
      ? ['aws_sns_topic.events_0','aws_sqs_queue.inbox_3','directed']
      : ['aws_subnet.zone_1','aws_route_table.routes_1','undirected']);
  }
});

test('AWS listener approaches separate independent runs without swapping targets', {skip:!binary}, t => {
  for (const keep of [null,/front$|cell_0$|(?:port|pool|app)_[2-7]$/]) {
    const {layout} = diagram(t,'alb-9-1',keep);
    const pair = [['aws_lb.front','aws_lb_listener.port_5'], ['aws_lb_target_group.pool_4','aws_lb_listener.port_4']];
    const ids = pair.map(([from,to]) => {
      const edge = layout.edges.find(({identity:i}) => address(i.source) === from && address(i.target) === to);
      assert.equal(edge.identity.directionality,'directed');
      return edge.id;
    });
    assert.equal(layout.limits.findings_complete,true);
    assert.deepEqual(layout.findings.filter(f => f.category === 'independent_overlap' &&
      ids.includes(f.edge) && ids.includes(f.peer)),[]);
  }
});

test('AWS DLQ labels require a resolved queue reference and preserve dependency direction', {skip:!binary}, t => {
  for (const keep of [null,/errors_0$|worker_2$/]) {
    const {svg, layout} = diagram(t,'lambda-5-1',keep);
    const count = keep ? 1 : 5;
    assert.equal(layout.edges.length,count);
    const pairs = (tag,attr) => [...svg.matchAll(new RegExp('<'+tag+' [^>]*'+attr+'[^>]*data-source="([^"]+)" data-target="([^"]+)"','g'))].map(m=>m.slice(1)).sort();
    const labels = pairs('text','data-dlq-reference="true"');
    assert.equal(labels.length,count);
    assert.deepEqual(labels,pairs('path','data-edge-kind="dependency"'));
    for (const {identity} of layout.edges) {
      assert.equal(identity.kind,'dependency');
      assert.equal(address(identity.source),'aws_sqs_queue.errors_0');
      assert.match(address(identity.target),/^aws_lambda_function\.worker_/);
    }
  }
  const events = execFileSync(binary, ['tests/fixtures/lambda-events-plan.json','-o','-'],{encoding:'utf8'});
  assert.match(events,/data-edge-kind="eventsource"/);
  assert.doesNotMatch(events,/data-dlq-reference/);
});
