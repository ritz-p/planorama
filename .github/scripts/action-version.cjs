const {execFileSync} = require('node:child_process');

const {checkActionReadme} = require('./action-readme.cjs');

function parseVersion(tag) {
  const match = /^action-v1\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.exec(tag);
  if (!match) throw Error('Expected action-v1.MINOR.PATCH');
  return [BigInt(match[1]),BigInt(match[2])];
}

function newer([minor,patch],[otherMinor,otherPatch]) {
  return minor > otherMinor || (minor === otherMinor && patch > otherPatch);
}

function versionAction(env, cwd) {
  const git = (...args) => execFileSync('git',args,{cwd,encoding:'utf8',stdio:['ignore','pipe','pipe']}).trim();
  const publish = env.ACTION_PUBLISH === 'true';
  const tag = env.ACTION_TAG;
  const version = parseVersion(tag);
  const sha = env.GITHUB_SHA;
  if (env.GITHUB_REPOSITORY !== 'ritz-p/planorama' || env.GITHUB_EVENT_NAME !== 'workflow_dispatch' ||
      env.GITHUB_REF !== 'refs/heads/main' || !/^[0-9a-f]{40}$/.test(sha) || git('rev-parse','HEAD') !== sha ||
      (publish && env.ACTION_EXPECTED_SHA !== sha)) throw Error('Expected the reviewed main commit');
  const stable = 'refs/tags/v1';
  const exact = 'refs/tags/' + tag;
  const refs = new Map();
  for (const line of git('ls-remote','--refs','origin','refs/heads/main',stable,'refs/tags/action-v1.*').split('\n')) {
    const [target,ref] = line.split('\t');
    refs.set(ref,target);
  }
  if (refs.get('refs/heads/main') !== sha) throw Error('Remote main has moved');
  if (refs.has(exact)) throw Error('Version already exists');
  let latest;
  for (const [ref,target] of refs) {
    if (!ref.startsWith('refs/tags/action-v1.')) continue;
    const previousTag = ref.slice('refs/tags/'.length);
    const previous = parseVersion(previousTag);
    if (!newer(version,previous)) throw Error('Version must increase');
    if (!latest || newer(previous,latest.version)) latest = {target,tag:previousTag,version:previous};
  }
  const current = refs.get(stable);
  if (current !== latest?.target) throw Error('v1 is inconsistent with previous Action releases');
  if (current) {
    if (git('cat-file','-t',current) !== 'commit') throw Error('Expected lightweight Action tags');
    git('merge-base','--is-ancestor',current,sha);
    git('cat-file','-e',current + ':examples/plan.json');
    checkActionReadme(git('show',sha + ':README.md'),latest.tag,current,
      git('show',current + ':action.yml'),git('show',sha + ':action.yml'));
    console.log('README examples verified against ' + latest.tag + ' at ' + current);
  }
  console.log((publish ? 'Publish ' : 'Preview ') + tag + ' and v1 at ' + sha);
  if (publish) git('push','--atomic','--force-with-lease=' + stable + ':' + (current ?? ''),
    '--force-with-lease=' + exact + ':','origin',sha + ':' + exact,sha + ':' + stable);
}

module.exports = {versionAction};
if (require.main === module) versionAction(process.env,process.cwd());
