const assert = require('node:assert/strict');
const test = require('node:test');
const fs = require('node:fs');
const { audit, extract } = require('../../scripts/check-azurerm-schema.cjs');

test('AzureRM inventory detects a missing managed type even when a data source shares its name', () => {
  const versions = ['4.81.0', '5.16.0'];
  const snapshots = versions.map(version => require('../fixtures/azurerm/' + version + '-types.json'));
  const union = new Set(snapshots.flatMap(schema => schema.managed));
  const rows = fs.readFileSync(require.resolve('../../src/provider/azurerm/resources.tsv'), 'utf8')
    .trimEnd().split('\n').slice(1).map(line => line.split('\t'));
  assert.deepEqual(audit(rows, union), []);
  const type = 'azurerm_resource_group';
  const schema = { provider_schemas: { 'registry.terraform.io/hashicorp/azurerm': {
    resource_schemas: {}, data_source_schemas: { [type]: {} },
  } } };
  assert.deepEqual(extract(schema), { managed: [], data: [type] });
  assert.deepEqual(audit(rows.filter(row => row[0] !== type), union), ['catalog missing ' + type]);
});

test('AzureRM rendering audit identifies the missing directed endpoint', () => {
  const {checkDrawing} = require('../../scripts/azurerm-support.cjs');
  const address = 'azurerm_virtual_network_peering.sample';
  const svg = '<g data-terraform-address="'+address+'"><rect data-service-badge="true"/></g>';
  assert.throws(() => checkDrawing(svg,{address,links:[[address,'azurerm_virtual_network.remote','association']]}),
    /azurerm_virtual_network_peering.sample missing association.*azurerm_virtual_network.remote/);
});

test('AzureRM rendering audit rejects duplicate endpoint paths', () => {
  const {checkDrawing} = require('../../scripts/azurerm-support.cjs');
  const address = 'azurerm_virtual_network_peering.sample';
  const target = 'azurerm_virtual_network.remote';
  const id = name => 'resource-' + Buffer.from(name).toString('hex') + '-current';
  const edge = '<path data-edge-kind="association" data-source="' + id(address) +
    '" data-target="' + id(target) + '" data-directionality="directed"/>';
  const svg = '<g data-terraform-address="' + address + '"><rect data-service-badge="true"/></g>' + edge + edge;
  assert.throws(() => checkDrawing(svg, {address, links:[[address, target, 'association']]}), /duplicate association/);
});

test('AzureRM ownership audit rejects a connection alongside containment', () => {
  const {checkDrawing} = require('../../scripts/azurerm-support.cjs');
  const address = 'azurerm_api_management_policy.policy';
  const owner = 'azurerm_api_management.service';
  const id = name => 'resource-' + Buffer.from(name).toString('hex') + '-current';
  const ends = 'data-source="' + id(owner) + '" data-target="' + id(address) + '"';
  const svg = '<g data-terraform-address="' + address + '"><rect data-service-badge="true"/></g>' +
    '<g data-container="' + id(owner) + '"></g><path data-edge-kind="containment" ' + ends + '/>' +
    '<path data-edge-kind="connection" ' + ends + '/>';
  assert.throws(() => checkDrawing(svg, {address, links: [[owner, address, 'containment']]}),
    /unexpected connection alongside containment/);
});
