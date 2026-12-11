const fs = require('node:fs');
const path = require('node:path');

const root = path.resolve(__dirname, '..');
const versions = ['4.81.0', '5.16.0'];
const catalog = path.join(root, 'src/provider/azurerm/resources.tsv');
const snapshot = version => path.join(root, 'tests/fixtures/azurerm', version + '-types.json');

function extract(schema) {
  const provider = schema.provider_schemas['registry.terraform.io/hashicorp/azurerm'];
  return {
    managed: Object.keys(provider.resource_schemas).sort(),
    data: Object.keys(provider.data_source_schemas).sort(),
  };
}

function compare(actual, expected, label) {
  const left = new Set(actual);
  const right = new Set(expected);
  const errors = [];
  const seen = new Set();
  for (const type of actual) {
    if (seen.has(type)) errors.push(label + ' duplicate ' + type);
    seen.add(type);
    if (!right.has(type)) errors.push(label + ' extra ' + type);
  }
  for (const type of right) {
    if (!left.has(type)) errors.push(label + ' missing ' + type);
  }
  return errors;
}

function audit(rows, types) {
  const errors = compare(rows.map(row => row[0]), types, 'catalog');
  for (const [type, service, owner, scope, shape, evidence, status] of rows) {
    if (!service || !/^(1899|190[1-9]|191[01])$/.test(owner)) errors.push('missing service or owner ' + type);
    if (!scope || !evidence || !['container', 'connection', 'individual'].includes(shape)) errors.push('missing drawing contract ' + type);
    if (!['planned', 'implemented'].includes(status)) errors.push('invalid status ' + type);
  }
  return errors;
}

if (require.main === module) {
  const [version, file] = process.argv.slice(2);
  const errors = [];
  if (version || file) {
    if (!versions.includes(version) || !file) throw Error('Expected VERSION SCHEMA.json');
    const actual = extract(JSON.parse(fs.readFileSync(file, 'utf8')));
    const expected = require(snapshot(version));
    for (const mode of ['managed', 'data']) errors.push(...compare(actual[mode], expected[mode], version + ' ' + mode));
  }
  const types = new Set(versions.flatMap(version => require(snapshot(version)).managed));
  const rows = fs.readFileSync(catalog, 'utf8').trimEnd().split('\n').slice(1).map(line => line.split('\t'));
  errors.push(...audit(rows, types));
  console.log('Registered ' + rows.length + ', implemented ' + rows.filter(row => row[6] === 'implemented').length);
  if (errors.length) {
    console.error(errors.join('\n'));
    process.exitCode = 1;
  }
}
module.exports = { extract, compare, audit };
