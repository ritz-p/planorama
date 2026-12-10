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
    for (const address of [group,network,subnet]) assert.ok(rendered.includes(address));
  }
}
