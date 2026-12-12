const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const directory = path.join(__dirname, '../fixtures/kubernetes');

test('Kubernetes evidence classifies every pinned type and mode', () => {
  const expected = [];
  const managedVersions = fs.readdirSync(directory).filter(file => file.endsWith('-types.json')).map(file => file.replace('-types.json', ''));
  const dataVersions = fs.readdirSync(path.join(directory, 'data-sources')).map(file => path.basename(file, '.json'));
  assert.deepEqual(managedVersions.sort(), dataVersions.sort());
  for (const version of managedVersions) {
    for (const [mode, snapshot] of [['managed', version + '-types.json'], ['data', 'data-sources/' + version + '.json']]) {
      for (const type of JSON.parse(fs.readFileSync(path.join(directory, snapshot)))) {
        expected.push([version, mode, type].join('/'));
      }
    }
  }
  const cases = fs.readFileSync(path.join(__dirname, '../integration/kubernetes.rs'), 'utf8');
  const [header, ...rows] = fs.readFileSync(path.join(directory, 'evidence.tsv'), 'utf8').trimEnd().split('\n');
  assert.equal(header, 'mode\ttype\tversions\tremoved_api\tlive_3.5.0\tobject_relationship_case');
  const recorded = [];
  for (const row of rows) {
    const fields = row.split('\t');
    assert.equal(fields.length, 6);
    const [mode, type, versions, removed, live, relation] = fields;
    for (const version of versions.split(',')) recorded.push([version, mode, type].join('/'));
    if (live !== '-') {
      assert.equal(removed, '-');
      assert.ok(versions.split(',').includes('3.5.0'));
      for (const scenario of live.split(',')) {
        assert.ok(fs.existsSync(path.join(__dirname, '../kind', scenario + '.sh')), scenario);
      }
    }
    if (relation.startsWith('kind:')) {
      assert.ok(live.split(',').includes(relation.slice(5)), relation);
    } else if (!['unverified', 'not-applicable'].includes(relation)) {
      assert.ok(cases.includes('fn ' + relation + '()'), relation);
    }
  }
  assert.deepEqual(recorded.sort(), expected.sort());
});
