const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const directory = process.argv[2];
const group = 'azurerm_resource_group.demo';
const network = 'azurerm_virtual_network.demo';
const subnet = 'azurerm_subnet.demo';
const expected = {
  create: ['create','create','create'],
  refreshed: ['no-op','no-op','no-op'],
  update: ['no-op','no-op','update'],
  destroy: ['delete','delete','delete'],
};
for (const [phase, actions] of Object.entries(expected)) {
  const plan = JSON.parse(fs.readFileSync(path.join(directory, phase + '.json')));
  const changes = new Map(plan.resource_changes.map(r => [r.address, r.change]));
  assert.deepEqual([...changes.keys()].sort(), [group, network, subnet].sort());
  for (const [i, address] of [group, network, subnet].entries()) {
    assert.deepEqual(changes.get(address).actions, [actions[i]], phase + ' ' + address);
  }
  const config = new Map(plan.configuration.root_module.resources.map(r => [r.address,r.expressions]));
  assert.ok(config.get(subnet).virtual_network_name.references.includes(network + '.name'));
  assert.ok(config.get(network).resource_group_name.references.includes(group + '.name'));
  for (const ext of ['svg','html']) {
    const rendered = fs.readFileSync(path.join(directory, phase + '.' + ext), 'utf8');
    const svg = rendered.slice(rendered.indexOf('<svg '), rendered.indexOf('</svg>'));
    const nodes = [...svg.matchAll(/data-terraform-address="([^"]+)"/g)].map(match => match[1]);
    assert.deepEqual(nodes.sort(), [group, network, subnet].sort(), phase + ' ' + ext);
    const id = address => 'resource-' + Buffer.from(address).toString('hex') + '-current';
    const expectedEdges = [
      ['containment', group, network], ['containment', network, subnet],
      ['dependency', group, network], ['dependency', group, subnet], ['dependency', network, subnet],
    ].map(([kind, from, to]) => [kind, id(from), id(to)].join(' '));
    const edges = [...svg.matchAll(/<[^>]*data-edge-kind="[^"]+"[^>]*>/g)].map(([tag]) =>
      ['edge-kind', 'source', 'target'].map(key => tag.match(new RegExp('data-' + key + '="([^"]+)"'))[1]).join(' '));
    assert.deepEqual(edges.sort(), expectedEdges.sort(), phase + ' ' + ext);
  }
}
