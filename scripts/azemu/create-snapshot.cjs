const fs = require('node:fs');
const assert = require('node:assert/strict');
const plan = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const provider = 'registry.terraform.io/hashicorp/azurerm';
const types = ['azurerm_resource_group','azurerm_subnet','azurerm_virtual_network'];
const addresses = types.map(type => type + '.demo');
const expected = {
  name: ['demo', 'planorama-demo'], location: ['eastus'], resource_group_name: ['planorama-demo'],
  virtual_network_name: ['demo'], address_space: [['10.0.0.0/16']], address_prefixes: [['10.0.1.0/24']],
};
assert.deepEqual(plan.resource_changes.map(r => r.address).sort(), addresses);
function masked(mask) {
  if (mask && typeof mask === 'object') return Object.values(mask).some(masked);
  return mask === true;
}
const resource_changes = plan.resource_changes.map(r => {
  assert.equal(r.provider_name, provider);
  assert.equal(r.mode, 'managed');
  assert.equal(r.address, r.type + '.demo');
  assert.deepEqual(r.change.actions, ['create']);
  const after = {};
  for (const [key, allowed] of Object.entries(expected)) {
    const value = r.change.after[key];
    if (value == null) continue;
    assert.ok(allowed.some(v => JSON.stringify(v) === JSON.stringify(value)), key);
    assert.ok(r.change.after_sensitive !== true && !masked(r.change.after_sensitive?.[key]));
    assert.ok(r.change.after_unknown !== true && !masked(r.change.after_unknown?.[key]));
    after[key] = value;
  }
  assert.equal(r.change.after_unknown.id, true);
  return {address:r.address, mode:r.mode, type:r.type, provider_name:provider,
    change:{actions:['create'],before:null,after,after_unknown:{id:true}}};
});
const resources = plan.configuration.root_module.resources.map(r => {
  assert.ok(addresses.includes(r.address));
  const expressions = {};
  for (const [key, expression] of Object.entries(r.expressions)) {
    if (!Object.hasOwn(expected,key)) continue;
    const references = (expression.references ?? []).filter(ref =>
      addresses.some(address => [address,address+'.name',address+'.location'].includes(ref)));
    if (references.length) expressions[key] = {references};
  }
  return {address:r.address,mode:r.mode,type:r.type,provider_config_key:'azurerm',expressions};
});
assert.deepEqual(resources.map(r => r.address).sort(), addresses);
const snapshot = {format_version:plan.format_version, terraform_version:plan.terraform_version,
  resource_changes, configuration:{provider_config:{azurerm:{full_name:provider}},root_module:{resources}}};
fs.writeFileSync(process.argv[3],JSON.stringify(snapshot,null,2)+'\n');
