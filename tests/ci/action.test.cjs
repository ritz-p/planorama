const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {run, planSummary} = require('../../scripts/action.cjs');

test('action summary separates replacements and withholds identifiers', () => {
  const rows = [['delete','create'],['create','delete'],['no-op'],['forget']];
  const text = planSummary({resource_changes:rows.map(actions => ({address:'PRIVATE', change:{actions}}))});
  assert.match(text,/replace \| 2/);
  assert.match(text,/other \| 1/);
  assert.doesNotMatch(text,/PRIVATE/);
  assert.match(planSummary({}),/unavailable/);
});

function fixture(t) {
  const temp = fs.mkdtempSync(path.join(os.tmpdir(),'planorama-action-'));
  t.after(() => fs.rmSync(temp,{recursive:true,force:true}));
  const env = {
    RUNNER_TEMP:temp, GITHUB_OUTPUT:path.join(temp,'out'), GITHUB_STEP_SUMMARY:path.join(temp,'summary'),
    GITHUB_WORKSPACE:temp, PLANORAMA_INPUT:'plan $(echo private).json', PLANORAMA_BEFORE:'old.json',
    PLANORAMA_FORMAT:'html', PLANORAMA_ANONYMIZE:'true', PLANORAMA_CHANGED:'true',
    PLANORAMA_SUMMARY:'true', PLANORAMA_UPLOAD:'true',
  };
  for (const input of [env.PLANORAMA_INPUT, env.PLANORAMA_BEFORE]) {
    fs.writeFileSync(path.join(temp,input),JSON.stringify({resource_changes:[],secret:'PRIVATE'}));
  }
  return env;
}

test('action isolates generated files and passes plan paths as arguments', t => {
  const env = fixture(t);
  const input = path.join(env.GITHUB_WORKSPACE,env.PLANORAMA_INPUT);
  const calls = [];
  run('planorama',env,(bin,args,options)=>{
    assert.equal(bin,'planorama');
    assert.equal(options.shell,undefined);
    calls.push(args);
    fs.writeFileSync(args.at(-1),args[0]==='diff'?'## Difference':'<html>');
  });
  assert.equal(calls.length,2);
  for(const args of calls) {
    assert.ok(args.includes(input));
    assert.ok(args.includes('--anonymize'));
  }
  assert.ok(calls[0].includes('--changed-only'));
  assert.ok(!calls[1].includes('--changed-only'));
  const dir = path.dirname(calls[0].at(-1));
  assert.deepEqual(fs.readdirSync(dir).sort(),['comparison.md','diagram.html']);
  const text=fs.readFileSync(env.GITHUB_STEP_SUMMARY,'utf8');
  assert.match(text,/## Difference/);
  assert.doesNotMatch(text,/PRIVATE/);
});

test('action rejects invalid settings and supports local output only', t => {
  const env=fixture(t);
  for (const overrides of [{PLANORAMA_FORMAT:'../bad'},{PLANORAMA_SUMMARY:'yes'}]) {
    assert.throws(()=>run('binary',{...env,...overrides},assert.fail),/Expected/);
  }
  Object.assign(env,{PLANORAMA_BEFORE:'', PLANORAMA_FORMAT:'svg', PLANORAMA_ANONYMIZE:'false', PLANORAMA_UPLOAD:'false', PLANORAMA_SUMMARY:'false'});
  run('binary',env,(_,args)=>{
    assert.ok(!args.includes('--anonymize'));
    fs.writeFileSync(args.at(-1),'<svg/>');
  });
  assert.match(fs.readFileSync(env.GITHUB_OUTPUT,'utf8'),/diagram\.svg\ncomparison=\n$/);
  assert.ok(!fs.existsSync(env.GITHUB_STEP_SUMMARY));
});

test('action adds an optional offline comparison without changing the Markdown summary', t => {
  const env = {...fixture(t), PLANORAMA_COMPARISON_HTML:'true'};
  assert.throws(() => run('binary', {...env, PLANORAMA_BEFORE:''}, assert.fail), /before-plan/);
  assert.throws(() => run('binary', {...env, PLANORAMA_COMPARISON_HTML:'no'}, assert.fail), /Expected/);
  const calls = [];
  run('binary', env, (_, args) => {
    calls.push(args);
    fs.writeFileSync(args.at(-1), args.includes('markdown') ? '## Changes' : '<html>comparison</html>');
  });
  assert.equal(calls.length, 3);
  const html = calls[2].at(-1);
  assert.equal(html, path.join(path.dirname(calls[0].at(-1)), 'comparison.html'));
  assert.deepEqual(calls[2], ['diff', path.resolve(env.GITHUB_WORKSPACE, env.PLANORAMA_BEFORE),
    path.resolve(env.GITHUB_WORKSPACE, env.PLANORAMA_INPUT), '--format', 'html', '--anonymize', '-o', html]);
  assert.ok(fs.readFileSync(env.GITHUB_OUTPUT, 'utf8').includes('comparison_html=' + html + '\n'));
  const summary = fs.readFileSync(env.GITHUB_STEP_SUMMARY, 'utf8');
  assert.match(summary, /## Changes/);
  assert.doesNotMatch(summary, /<html>/);
});

test('action verifies local executables and official archives before use', t => {
  const {install} = require('../../scripts/action-install.cjs');
  const env = fixture(t);
  const binary = path.join(env.RUNNER_TEMP,'planorama');
  const digest = bytes => require('node:crypto').createHash('sha256').update(bytes).digest('hex');
  const data = Buffer.from('synthetic executable');
  fs.writeFileSync(path.join(env.GITHUB_WORKSPACE,'cli'),data);
  const local = {...env, PLANORAMA_BINARY_PATH:'cli', PLANORAMA_BINARY_SHA256:digest(data)};
  for (const options of [{PLANORAMA_BINARY_SHA256:'bad'}, {PLANORAMA_BINARY_SHA256:'0'.repeat(64)},
    {PLANORAMA_BINARY_VERSION:'v1.2.3'}, {PLANORAMA_BINARY_VERSION:'../invalid',PLANORAMA_BINARY_PATH:''}]) {
    assert.throws(() => install(binary,{...local,...options},assert.fail));
  }
  assert.ok(!fs.existsSync(binary));
  install(binary,local,assert.fail);
  assert.deepEqual(fs.readFileSync(binary),data);
  assert.ok(fs.statSync(binary).mode & 0o100);
  const stem = 'planorama-v0.1.0-x86_64-unknown-linux-gnu';
  fs.mkdirSync(path.join(env.RUNNER_TEMP,stem));
  fs.copyFileSync(binary,path.join(env.RUNNER_TEMP,stem,'planorama'));
  const archive = require('node:child_process').execFileSync('tar',['-czf','-','-C',env.RUNNER_TEMP,stem]);
  const release = {...env,PLANORAMA_BINARY_VERSION:'v0.1.0',PLANORAMA_BINARY_SHA256:digest(archive)};
  const download = url => {
    assert.equal(url,'https://github.com/ritz-p/planorama/releases/download/v0.1.0/'+stem+'.tar.gz');
    return archive;
  };
  assert.throws(() => install(binary+'-bad',release,()=>Buffer.from('corrupt')), /digest/);
  install(binary+'-verified',release,download);
  assert.deepEqual(fs.readFileSync(binary+'-verified'),data);
});

test('action maps purpose and explicit depth only to the diagram', t => {
  const env = {...fixture(t), PLANORAMA_SUMMARY:'false', PLANORAMA_CHANGED:'false'};
  for (const view of ['full','overview','network','security','dependency','changes']) {
    const calls = [];
    run('cli', {...env,PLANORAMA_VIEW:view}, (_,args)=>calls.push(args));
    assert.equal(calls[0][calls[0].indexOf('--view')+1],view);
    assert.ok(!calls[1].includes('--view'));
  }
  for (const [view, changed, depth] of [['changes','false','0'],['network','true','2']]) {
    const calls = [];
    run('cli', {...env, PLANORAMA_VIEW:view, PLANORAMA_CHANGED:changed, PLANORAMA_CONTEXT_DEPTH:depth}, (_,args)=>calls.push(args));
    assert.equal(calls[0][calls[0].indexOf('--context-depth')+1],depth);
    assert.equal(calls[0].includes('--changed-only'),changed === 'true');
    assert.ok(!calls[1].includes('--context-depth'));
  }
  for (const [view,depth] of [['bad',''],['network','1'],['changes','-1'],['changes','1.5'],['changes','4294967296']]) {
    assert.throws(()=>run('cli',{...env,PLANORAMA_VIEW:view,PLANORAMA_CONTEXT_DEPTH:depth},assert.fail),/view|context-depth/);
  }
});

test('action updates only its own comment and skips untrusted or obsolete pull requests', async t => {
  const {publish} = require('../../scripts/action-comment.cjs');
  const env = {...fixture(t), PLANORAMA_COMMENT:'true', PLANORAMA_SUMMARY:'false',
    GITHUB_EVENT_NAME:'pull_request', GITHUB_REPOSITORY:'test/repo', GITHUB_API_URL:'https://api.github.com',
    GITHUB_SERVER_URL:'https://github.com', GITHUB_RUN_ID:'12', PLANORAMA_ARTIFACT_ID:'98', PLANORAMA_TOKEN:'PRIVATE'};
  fs.writeFileSync(path.join(env.GITHUB_WORKSPACE,env.PLANORAMA_INPUT),
    JSON.stringify({resource_changes:[{address:'PRIVATE',change:{actions:['update']}}]}));
  run('cli',env,()=>{});
  env.PLANORAMA_COUNTS = fs.readFileSync(env.GITHUB_OUTPUT,'utf8').match(/^counts=(.+)$/m)[1];
  const event = {number:7,pull_request:{head:{repo:{full_name:'test/repo'},sha:'abc'}}};
  let existing = [], writes = [], sha = 'abc';
  const mock = async (url, options) => {
    assert.equal(options.redirect,'error');
    if (options.method !== 'GET') writes.push([url,options.method,JSON.parse(options.body).body]);
    return {ok:true,json:()=>url.endsWith('/pulls/7') ? {head:{sha},state:'open'} :
      url.endsWith('page=1') ? Array(100).fill({}) : existing};
  };
  assert.equal(await publish(env,event,mock),'created');
  const [url,method,body] = writes[0];
  assert.equal(url,'https://api.github.com/repos/test/repo/issues/7/comments');
  assert.equal(method,'POST');
  assert.match(body,/update \| 1/);
  assert.match(body,/runs\/12\/artifacts\/98/);
  assert.doesNotMatch(body,/PRIVATE/);
  existing = [{id:3,user:{login:'someone',type:'User'},body},{id:4,user:{login:'github-actions[bot]',type:'Bot'},body}];
  assert.equal(await publish(env,event,mock),'updated');
  assert.deepEqual(writes[1].slice(0,2),['https://api.github.com/repos/test/repo/issues/comments/4','PATCH']);
  sha = 'def';
  assert.equal(await publish(env,event,mock),'superseded');
  for (const change of [{GITHUB_EVENT_NAME:'push'},{GITHUB_EVENT_NAME:'pull_request_target'},{GITHUB_REPOSITORY:'fork/repo'},{GITHUB_ACTOR:'dependabot[bot]'}]) {
    assert.equal(await publish({...env,...change},event,assert.fail),'skipped');
  }
  assert.equal(writes.length,2);
  await assert.rejects(publish(env,event,async()=>({ok:false,status:403})),{status:403});
});
