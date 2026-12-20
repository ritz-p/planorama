const test = require('node:test');
const assert = require('node:assert/strict');
const {sample,summary,timings,schedule} = require('../../scripts/routing-memory.cjs');

test('memory comparisons retain paired samples and absent observations', () => {
  const first = sample('Rss:   700 kB\nAnonymous:  500 kB\n');
  assert.deepEqual(first,{rss:700,anonymous:500,nonAnonymous:200});
  assert.equal(sample('Rss: 700 kB'),null);
  assert.equal(sample('Rss: 3 kB\nAnonymous: 4 kB'),null);
  const second = sample('Rss: 702 kB\nAnonymous: 400 kB');
  const result = summary([first,second,{samples:0}]);
  assert.equal(result.runs,3);
  assert.deepEqual(result.anonymous,{n:2,min:400,median:450,max:500});
  assert.equal(result.peakKiB,null);
});

test('routing phases keep high water marks distinct from durations', () => {
  const lines = ['stage=routing inclusive_ms=1.5 process_peak_rss_kib_at_end=42',
    'stage=routing_spacing inclusive_ms=3 process_peak_rss_kib_at_end=45',
    'stage=routing inclusive_ms=2 process_peak_rss_kib_at_end=43'];
  assert.deepEqual(timings(lines.map(row => 'timing: '+row).join('\n')),
    {routingMs:3.5,spacingMs:3,routingPeakKiB:43,spacingPeakKiB:45});
});

test('paired routing trials reverse each lane and reject unequal output privately', t => {
  const variants = ['fresh','copy','existing','longName','environment'];
  for (let lane=0; lane<variants.length; lane++) {
    const forward = schedule(variants,0,lane);
    assert.equal(forward[0],variants[lane]);
    assert.deepEqual(schedule(variants,1,lane),forward.reverse());
  }
  if (process.platform !== 'linux') return;
  const fs = require('node:fs'), path = require('node:path');
  const {spawnSync} = require('node:child_process');
  const dir = fs.mkdtempSync(path.join(require('node:os').tmpdir(),'memory-test-'));
  t.after(() => fs.rmSync(dir,{recursive:true,force:true}));
  const cpu = fs.readFileSync('/proc/self/status','utf8').match(/Cpus_allowed_list:\s*(\d+)/)[1];
  function fixture(value) {
    const filename = path.join(dir,value);
    fs.writeFileSync(filename,'#!/bin/sh\necho PRIVATE >&2\necho '+value+' > "$4"\n',{mode:0o700});
    return filename;
  }
  const binary = fixture('first');
  const run = second => spawnSync(process.execPath,['scripts/routing-memory.cjs','PRIVATE',binary,second,'2',cpu],
    {encoding:'utf8',env:{...process.env,TMPDIR:dir}});
  const good = run(binary);
  assert.equal(good.status,0,good.stderr);
  const report = JSON.parse(good.stdout);
  assert.deepEqual(Object.keys(report.groups),variants);
  assert.equal(report.groups.copy.runs,2);
  const bad = run(fixture('other'));
  assert.equal(bad.status,1);
  assert.match(bad.stderr,/SVG mismatch/);
  assert.doesNotMatch(good.stdout+good.stderr+bad.stdout+bad.stderr,/PRIVATE|first|other/);
  assert.deepEqual(fs.readdirSync(dir).sort(),['first','other']);
});
