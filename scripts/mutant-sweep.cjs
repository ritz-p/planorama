'use strict';

const {execFileSync,spawnSync} = require('node:child_process');
const fs = require('node:fs');
const {pilots,filterFor} = require('./rust-mutant-filter.cjs');

function combine(entries) {
  const filters = [], files = new Set(), tests = new Set(), targets = new Set();
  let expected = 0;
  for (const pilot of entries) {
    for (const file of pilot.sources ?? [pilot.source]) files.add(file);
    for (const target of pilot.targets ?? ['--lib']) targets.add(target);
    for (const test of pilot.tests) if (test !== '--exact') tests.add(test);
    const pattern = filterFor(pilot);
    if (pilot.filter) {
      const paths = (pilot.sources ?? [pilot.source]).map(f => f.replaceAll('.', '\\.')).join('|');
      filters.push('^(?:' + paths + '):.*(?:' + pattern + ')');
    } else filters.push('(?:' + pattern + ')');
    expected += pilot.expected ?? 1;
  }
  return {files:[...files], targets:[...targets], tests:[...tests], expected, filter:filters.join('|')};
}

function validate(entries, selected) {
  const uncovered = new Set(selected);
  if (uncovered.size !== selected.length) throw Error('Duplicate mutant');
  for (const pilot of entries) {
    const {filter, expected} = combine([pilot]);
    const pattern = new RegExp(filter);
    const matches = selected.filter(line => pattern.test(line));
    if (matches.length !== expected) throw Error('Wrong selection for '+filter);
    for (const line of matches) if (!uncovered.delete(line)) throw Error('Overlapping pilot filters');
  }
  if (uncovered.size) throw Error('Unexpected mutant');
}

function run(group) {
  const groups = {library:p => !p.targets, cli:p => !!p.targets, all:() => true};
  if (!Object.hasOwn(groups,group)) throw Error('Specify library, cli or all');
  const version = execFileSync('cargo',['mutants','--version'],{encoding:'utf8'}).trim();
  if (version !== 'cargo-mutants 25.3.1') throw Error('Install cargo-mutants 25.3.1');
  const source = execFileSync('git',['rev-parse','HEAD'],{encoding:'utf8'}).trim();
  if (execFileSync('git',['status','--porcelain'],{encoding:'utf8'}).trim())
    throw Error('Use a clean checkout for measurements');
  const entries = Object.values(pilots).filter(groups[group]);
  const suite = combine(entries);
  const output = 'output/rust-mutants/sweep-' + group;
  const args = ['mutants','-j','1','--no-shuffle','--build-timeout','540','--timeout','300',
    '--all-features','-C=--locked',...suite.targets.map(t => '-C='+t),
    ...suite.files.flatMap(f => ['-f',f]),'-F',suite.filter];
  const env = {...process.env,CARGO_PROFILE_TEST_OPT_LEVEL:'0',CARGO_PROFILE_TEST_DEBUG:'0'};
  const selected = execFileSync('cargo',[...args,'--list'],{env,encoding:'utf8'}).trim().split('\n').filter(Boolean);
  if (selected.length !== suite.expected) throw Error('Expected '+suite.expected+' mutants, found '+selected.length+'\n'+selected.join('\n'));
  validate(entries, selected);
  fs.mkdirSync(output,{recursive:true});
  fs.writeFileSync(output+'/selection.json',JSON.stringify({source,group,version,selected,tests:suite.tests},null,2));
  console.log('Selected', selected.length, 'mutants for', group);
  const result = spawnSync('timeout',['-k','10s','90m','cargo',...args,'-o',output,'--','--',...suite.tests],{stdio:'inherit',env});
  if (result.error) throw result.error;
  if ([0,2,3].includes(result.status)) {
    const baseline = fs.readFileSync(output+'/mutants.out/log/baseline.log','utf8');
    if (!/^test result: ok\. [1-9][0-9]* passed;/m.test(baseline)) throw Error('No passing baseline');
    const report = JSON.parse(fs.readFileSync(output+'/mutants.out/outcomes.json'));
    if (report.total_mutants !== suite.expected || report.outcomes.length !== suite.expected + 1) throw Error('Incomplete measurement');
  }
  return result.status ?? 1;
}

module.exports = {combine, validate};
if (require.main === module) {
  if (process.argv.length !== 3) throw Error('Usage: node scripts/mutant-sweep.cjs library|cli|all');
  process.exitCode = run(process.argv[2]);
}
