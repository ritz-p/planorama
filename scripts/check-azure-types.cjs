const fs = require('node:fs');
const paths = [
  ['microsoft/msgraph', '0.6.0'], ['azure/azapi', '2.14.0'], ['hashicorp/azuread', '3.10.0'],
  ['hashicorp/azurerm', '4.81.0'], ['hashicorp/azurerm', '5.16.0'],
];
const schemaFile = process.argv[2];
const schema = schemaFile && JSON.parse(fs.readFileSync(schemaFile)).provider_schemas;
const expected = new Map();
for (const [source, version] of paths) {
  const provider = source.split('/')[1];
  const path = provider === 'azurerm' ? 'tests/fixtures/azurerm/' + version + '-types.json'
    : 'tests/fixtures/azure/' + provider + '-' + version + '.json';
  const entry = schema?.['registry.terraform.io/' + source];
  if (schema && provider !== 'azurerm') {
    if (!entry) throw Error('Missing provider ' + source);
    const snapshot = {managed: Object.keys(entry.resource_schemas).sort(), data: Object.keys(entry.data_source_schemas).sort()};
    if (process.argv[3] === '--extract') fs.writeFileSync(path, JSON.stringify(snapshot, null, 2) + '\n');
    require('node:assert/strict').deepEqual(snapshot, JSON.parse(fs.readFileSync(path)));
  }
  const snapshot = JSON.parse(fs.readFileSync(path));
  for (const [mode, names] of Object.entries(snapshot)) {
    if (provider === 'azurerm' && mode === 'managed') continue;
    if (new Set(names).size !== names.length) throw Error('Repeated schema type in ' + path);
    for (const name of names) {
      const key = [source, mode, name].join('\t');
      expected.set(key, [...expected.get(key) ?? [], version]);
    }
    console.log(source, version, mode, names.length);
  }
}
const owners = {msgraph: {managed: ['1959'], data: ['1959']}, azapi: {managed: ['1935', '1936'], data: ['1940']}, azuread: {managed: ['1937', '1938'], data: ['1941']}, azurerm: {data: ['1939']}};
for (const line of fs.readFileSync('src/provider/azure/types.tsv', 'utf8').trimEnd().split('\n').slice(1)) {
  const [source, mode, name, versions, owner, scope, drawing, evidence, status] = line.split('\t');
  const key = [source, mode, name].join('\t');
  if (expected.get(key)?.join(',') !== versions || !owners[source.split('/')[1]]?.[mode]?.includes(owner)
      || !scope || !drawing || !evidence || !['planned', 'implemented'].includes(status)) throw Error('Unexpected catalog row: ' + line);
  expected.delete(key);
}
if (expected.size) throw Error('Missing: ' + [...expected.keys()].join(', '));
