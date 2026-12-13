const test = require('node:test');
const assert = require('node:assert/strict');
const {sources,classify,audit} = require('../../scripts/check-google-schema.cjs');

test('Google inventory separates provider and mode and rejects schema drift', () => {
  const type = 'google_compute_network';
  const types = {[sources[0]]:{managed:[type],data:[type]},[sources[1]]:{managed:[type],data:[]}};
  const row = (source, mode) => classify([source,mode,type],{});
  const rows = [row(sources[0],'managed'),row(sources[0],'data'),row(sources[1],'managed')];
  assert.deepEqual(audit(types,rows),[]);
  assert.match(audit(types,rows.slice(1)).join(),/missing/);
  assert.match(audit(types,[...rows,rows[0]]).join(),/duplicate/);
  assert.match(audit(types,[...rows,row('unrelated','managed')]).join(),/extra/);
  rows[0][4] = '';
  rows[1][6] = '';
  assert.match(audit(types,rows).join(),/unassigned.*unclassified/);
});
