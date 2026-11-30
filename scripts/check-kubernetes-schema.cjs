const fs = require('node:fs');
const versions = new Map([
  ['2.38.0', '../tests/fixtures/kubernetes/2.38.0-types.json'],
  ['3.5.0', '../tests/fixtures/kubernetes/3.5.0-types.json'],
]);
const version = process.argv[3] ?? '2.38.0';
if (!versions.has(version)) throw new Error('Unknown Kubernetes schema version: ' + version);
const expected = new Set(require(versions.get(version)));
const inventory = new Set(fs.readFileSync(require.resolve('../src/provider/kubernetes/resources.tsv'), 'utf8').trim().split('\n').map(row => row.split('\t')[0]));
const schema = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const actual = new Set(Object.keys(schema.provider_schemas['registry.terraform.io/hashicorp/kubernetes'].resource_schemas));
const added = [...actual].filter(type => !expected.has(type)).sort();
const removed = [...expected].filter(type => !actual.has(type)).sort();
const unsupported = [...actual].filter(type => !inventory.has(type)).sort();
console.log(JSON.stringify({version, types: actual.size, added, removed, unsupported}));
if (added.length || removed.length || unsupported.length) process.exitCode = 1;
