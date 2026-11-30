const fs = require('node:fs');
const expected = new Set(fs.readFileSync(require.resolve('../src/provider/kubernetes/resources.tsv'), 'utf8').trim().split('\n').map(row => row.split('\t')[0]));
const schema = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
const actual = new Set(Object.keys(schema.provider_schemas['registry.terraform.io/hashicorp/kubernetes'].resource_schemas));
const added = [...actual].filter(type => !expected.has(type));
const removed = [...expected].filter(type => !actual.has(type));
console.log(JSON.stringify({types: actual.size, added, removed}));
if (added.length || removed.length) process.exitCode = 1;
