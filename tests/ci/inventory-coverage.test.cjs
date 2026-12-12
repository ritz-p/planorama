const test = require('node:test');
const assert = require('node:assert/strict');
const { inventory, summarize } = require('../../scripts/inventory-coverage.cjs');

test('inventory separates helper providers without dropping relationships or unknown sources', () => {
  const managed = (type, source) => ({type, mode:'managed', provider_name:source && 'registry.terraform.io/'+source});
  const plan = {resource_changes:[managed('aws_instance','hashicorp/aws'),
    managed('random_pet','hashicorp/random'), managed('local_file','hashicorp/local'),
    managed('null_resource','hashicorp/null'), managed('random_pet','other/random'),
    managed('random_pet'), managed('aws_unregistered','hashicorp/aws'), {mode:'data'}],
    configuration:{references:['random_pet.name.id']}};
  const copy = structuredClone(plan);
  const result = summarize([plan]);
  assert.deepEqual(plan, copy);
  assert.equal(result.managed,7);
  assert.equal(result.otherModes,1);
  assert.equal(result.inventoryDenominator,2);
  assert.equal(result.nonHelperDenominator,4);
  assert.deepEqual(result.counts,{listed:1,unlisted:1,helperProvider:3,outsideInventory:1,unknownSource:1});
  assert.throws(() => summarize([{}]));
});

test('inventory distinguishes stable and beta Google sources and unifies pinned versions', () => {
  const catalog = inventory();
  assert.equal(catalog.size, 9);
  const get = name => catalog.get('registry.terraform.io/hashicorp/' + name);
  assert.notEqual(get('google'),get('google-beta'));
  assert.ok(get('azurerm').size >= 1115);
  assert.ok(get('kubernetes').has('kubernetes_namespace'));
});
