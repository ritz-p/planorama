'use strict';

const fs = require('node:fs');
const path = require('node:path');

function inventory() {
  const read = name => JSON.parse(fs.readFileSync(path.join(__dirname, '../tests/fixtures', name + '.json'), 'utf8'));
  const sets = new Map();
  function add(source, types) {
    const key = 'registry.terraform.io/' + source;
    if (!sets.has(key)) sets.set(key, new Set());
    for (const type of types) sets.get(key).add(type);
  }
  for (const [source, name] of [
    ['hashicorp/aws', 'aws-inventory/6.70.0'],
    ['cloudflare/cloudflare', 'cloudflare-inventory/5.28.1'],
    ['hashicorp/azurerm', 'azurerm/4.81.0-types'],
    ['hashicorp/azurerm', 'azurerm/5.16.0-types'],
    ['Azure/azapi', 'azure/azapi-2.14.0'],
    ['hashicorp/azuread', 'azure/azuread-3.10.0'],
    ['microsoft/msgraph', 'azure/msgraph-0.6.0'],
    ['hashicorp/kubernetes', 'kubernetes/2.38.0-types'],
    ['hashicorp/kubernetes', 'kubernetes/3.5.0-types'],
  ]) {
    const data = read(name);
    add(source.toLowerCase(), data.managed ?? data.resources?.filter(r => !r.mode || r.mode === 'managed').map(r => r.type) ?? data);
  }
  for (const [key, data] of Object.entries(read('google/types'))) sets.set(key, new Set(data.managed));
  return sets;
}

const helpers = new Set(['random', 'local', 'null'].map(p => 'registry.terraform.io/hashicorp/' + p));

function classify(source, type, catalog) {
  const key = source?.toLowerCase();
  if (!key) return 'unknownSource';
  if (helpers.has(key)) return 'helperProvider';
  if (!catalog.has(key)) return 'outsideInventory';
  return catalog.get(key).has(type) ? 'listed' : 'unlisted';
}

function summarize(plans, catalog = inventory()) {
  const counts = {listed:0, unlisted:0, helperProvider:0, outsideInventory:0, unknownSource:0};
  let managed = 0, otherModes = 0;
  const groups = new Map();
  for (const plan of plans) {
    if (!Array.isArray(plan.resource_changes)) throw new Error('Expected resource_changes');
    for (const r of plan.resource_changes) {
      if (r.mode !== 'managed') { otherModes++; continue; }
      if (typeof r.type !== 'string' || !r.type) throw new Error('Expected resource type');
      const source = r.provider_name || null;
      const category = classify(source, r.type, catalog);
      counts[category]++;
      managed++;
      const key = JSON.stringify([source,r.type]);
      if (!groups.has(key)) groups.set(key, {source,type:r.type,category,count:0});
      groups.get(key).count++;
    }
  }
  return { managed, otherModes, counts, inventoryDenominator:counts.listed+counts.unlisted,
    nonHelperDenominator:managed-counts.helperProvider,
    types:[...groups.values()].sort((a,b) => b.count - a.count) };
}

module.exports = { inventory, classify, summarize };
if (require.main === module) {
  const files = process.argv.slice(2);
  if (!files.length) throw new Error('Pass plan JSON paths');
  const result = summarize(files.map(f => JSON.parse(fs.readFileSync(f, 'utf8'))));
  console.log(JSON.stringify(result, null, 2));
}
