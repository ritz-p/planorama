const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {spawnSync} = require('node:child_process');

test('Azure inventory rejects a missing type and swapped mode even when names overlap', () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(),'azure-schema-'));
  const file = 'src/provider/azure/types.tsv';
  try {
    fs.mkdirSync(path.join(root,'tests'),{recursive:true});
    fs.symlinkSync(path.resolve('tests/fixtures'),path.join(root,'tests/fixtures'));
    fs.mkdirSync(path.join(root,path.dirname(file)),{recursive:true});
    const rows = fs.readFileSync(file,'utf8').trimEnd().split('\n');
    const index = rows.findIndex(line => line.startsWith('azure/azapi\tdata\tazapi_resource\t'));
    assert.ok(index > 0);
    for (const replacement of [[],[rows[index].replace('\tdata\t','\tmanaged\t')],[rows[index],rows[index]]]) {
      fs.writeFileSync(path.join(root,file),[...rows.slice(0,index),...replacement,...rows.slice(index+1)].join('\n'));
      const result = spawnSync(process.execPath,[path.resolve('scripts/check-azure-types.cjs')],{cwd:root,encoding:'utf8'});
      assert.equal(result.status,1);
      assert.match(result.stderr,/Missing: azure\/azapi|Unexpected catalog row: azure\/azapi/);
    }
  } finally {
    fs.rmSync(root,{recursive:true,force:true});
  }
});
