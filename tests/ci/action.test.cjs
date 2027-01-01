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

test('action compares infrastructure risk signals against prior values', ()=>{
  const {analyze} = require('../../scripts/action-risk.cjs');
  const update = (type,after,before={}) => ({type,change:{actions:['update'],before,after}});
  const rule = {type:'ingress',cidr_blocks:['0.0.0.0/0'],from_port:22};
  const policy = (Action,Effect='Allow') => ({policy:JSON.stringify({Statement:{Action,Effect,Resource:'PRIVATE'}})});
  const review = analyze({resource_changes:[
    {type:'aws_db_instance',change:{actions:['create','delete']}},
    {type:'aws_rds_cluster',change:{actions:['delete']}},
    update('aws_s3_bucket_public_access_block',{block_public_acls:false},{block_public_acls:true}),
    update('aws_s3_bucket_acl',{acl:'public-read'}),
    update('aws_s3_bucket',{acl:'public-read'},{acl:'public-read'}),
    update('aws_security_group_rule',rule,{...rule,from_port:80}),
    update('aws_security_group_rule',rule,rule),
    update('aws_security_group_rule',{...rule,type:'egress'}),
    update('aws_security_group',{ingress:[rule]}),
    update('aws_vpc_security_group_ingress_rule',{cidr_ipv6:'::/0'}),
    update('aws_iam_policy',policy(['s3:Get*']),policy('s3:GetObject')),
    update('aws_iam_role_policy',policy('*','Deny'),policy('*')),
    update('aws_iam_user_policy',policy('*'),policy('*')),
  ]});
  assert.deepEqual(review.counts,{database:2,replacement:1,acl:1,block:1,ingress:3,wildcard:1,unknown:0});
  assert.match(review.report,/\| 0 \| Database deletion/);
  assert.doesNotMatch(review.report,/PRIVATE|s3:Get|0\.0\.0\.0/);
});

test('action distinguishes incomplete risk inputs from an empty plan', ()=>{
  const {analyze,formatRisks} = require('../../scripts/action-risk.cjs');
  const policy = change => ({type:'aws_iam_policy',change:{actions:['create'],after:{policy:'PRIVATE'},...change}});
  const {counts,report} = analyze({resource_changes:[
    policy({}),policy({after_unknown:{policy:true}}),policy({after_sensitive:{policy:true}}),
    policy({actions:['forget']}),policy({actions:['no-op']}),
  ]});
  assert.equal(counts.unknown,4);
  assert.equal(counts.wildcard,0);
  assert.doesNotMatch(report,/PRIVATE/);
  assert.equal(analyze({}).counts.unknown,1);
  assert.equal(analyze({resource_changes:[]}).counts.unknown,0);
  assert.throws(()=>formatRisks({...counts,unknown:'PRIVATE'}));
});

test('action keeps resource indexes in the risk artifact only', async t=>{
  const {publish} = require('../../scripts/action-comment.cjs');
  const env = {...fixture(t),PLANORAMA_RISK:'true',PLANORAMA_BEFORE:'',PLANORAMA_COMMENT:'true',
    GITHUB_EVENT_NAME:'pull_request', GITHUB_REPOSITORY:'test/repo', GITHUB_API_URL:'https://api.github.com',
    GITHUB_SERVER_URL:'https://github.com', GITHUB_RUN_ID:'12'};
  fs.writeFileSync(path.join(env.GITHUB_WORKSPACE,env.PLANORAMA_INPUT),JSON.stringify({
    resource_changes:[{type:'aws_db_instance',address:'PRIVATE',change:{actions:['delete','create']}}],
  }));
  run('cli',env,()=>{});
  const output = fs.readFileSync(env.GITHUB_OUTPUT,'utf8');
  const report = fs.readFileSync(output.match(/^risk_report=(.+)$/m)[1],'utf8');
  assert.match(report,/resource_changes index/);
  assert.doesNotMatch(report,/PRIVATE/);
  env.PLANORAMA_COUNTS = output.match(/^counts=(.+)$/m)[1];
  env.PLANORAMA_RISK_COUNTS = output.match(/^risk_counts=(.+)$/m)[1];
  const event = {number:7,pull_request:{head:{repo:{full_name:'test/repo'},sha:'abc'}}};
  let body;
  await publish(env,event,async (url,options)=>{
    if (options.method === 'POST') body = JSON.parse(options.body).body;
    return {ok:true,json:()=>url.endsWith('/pulls/7') ? {head:{sha:'abc'},state:'open'} : []};
  });
  for (const value of [body,fs.readFileSync(env.GITHUB_STEP_SUMMARY,'utf8')]) {
    assert.match(value,/Resource replacement \| 1/);
    assert.doesNotMatch(value,/PRIVATE|resource_changes index/);
  }
});

test('action versioning previews and advances paired tags only on reviewed main', t=>{
  const {execFileSync} = require('node:child_process');
  const {versionAction} = require('../../.github/scripts/action-version.cjs');
  const cwd = fixture(t).RUNNER_TEMP;
  const git = (...args) => execFileSync('git',args,{cwd,encoding:'utf8',stdio:'pipe'}).trim();
  git('init','--bare','remote.git');
  git('init','-b','main');
  git('remote','add','origin',path.join(cwd,'remote.git'));
  function advance() {
    git('-c','user.name=test','-c','user.email=test@example.invalid','-c','commit.gpgsign=false','commit','--allow-empty','-m','change');
    git('push','origin','HEAD:refs/heads/main');
    return git('rev-parse','HEAD');
  }
  const metadata = fs.readFileSync('action.yml','utf8');
  fs.writeFileSync(path.join(cwd,'action.yml'),metadata);
  fs.mkdirSync(path.join(cwd,'examples'));
  fs.writeFileSync(path.join(cwd,'examples/plan.json'),'{}');
  git('add','action.yml','examples/plan.json');
  const first = advance();
  const env = {GITHUB_REPOSITORY:'ritz-p/planorama',GITHUB_EVENT_NAME:'workflow_dispatch',
    GITHUB_REF:'refs/heads/main',GITHUB_SHA:first,ACTION_TAG:'action-v1.0.0'};
  const publish = overrides => versionAction({...env,ACTION_PUBLISH:'true',ACTION_EXPECTED_SHA:env.GITHUB_SHA,...overrides},cwd);
  const remote = ref => git('ls-remote','origin','refs/tags/' + ref).split('\t')[0];
  versionAction(env,cwd);
  assert.equal(remote('*'),'');
  for (const tag of ['v1','v1.0.0','action-v2.0.0','action-v1.00.2','action-v1.0.0-rc1']) {
    assert.throws(()=>publish({ACTION_TAG:tag}),/Expected action/);
  }
  assert.throws(()=>publish({GITHUB_REF:'refs/heads/topic'}),/reviewed/);
  assert.throws(()=>publish({ACTION_EXPECTED_SHA:''}),/reviewed/);
  assert.equal(remote('*'),'');
  publish();
  assert.equal(remote('v1'),first);
  assert.throws(()=>publish(),/exists/);
  const readme = fs.readFileSync('README.md','utf8')
    .replaceAll(/action-v1\.\d+\.\d+/g,'action-v1.0.0')
    .replace(/ref: [a-f0-9]{40}/,'ref: ' + first);
  fs.writeFileSync(path.join(cwd,'README.md'),readme);
  git('add','README.md');
  env.GITHUB_SHA = advance();
  publish({ACTION_TAG:'action-v1.10.0'});
  assert.equal(remote('action-v1.0.0'),first);
  assert.equal(remote('v1'),env.GITHUB_SHA);
  assert.equal(remote('action-v1.10.0'),env.GITHUB_SHA);
  assert.throws(()=>publish({ACTION_TAG:'action-v1.9.1'}),/increase/);
  const stable = env.GITHUB_SHA;
  env.GITHUB_SHA = advance();
  const next = {ACTION_TAG:'action-v1.10.1'};
  assert.throws(()=>versionAction({...env,...next},cwd),/README/);
  assert.throws(()=>publish(next),/README/);
  assert.equal(remote('action-v1.10.1'),'');
  assert.equal(remote('v1'),stable);
  git('push','--force','origin',first + ':refs/tags/v1');
  assert.throws(()=>publish({ACTION_TAG:'action-v1.10.1'}),/inconsistent/);
  assert.equal(remote('action-v1.10.1'),'');
  assert.equal(remote('v1'),first);
});

function readmeFixture() {
  const {checkActionReadme} = require('../../.github/scripts/action-readme.cjs');
  const md = fs.readFileSync('README.md','utf8');
  const meta = fs.readFileSync('action.yml','utf8');
  const tag = md.match(/- uses: ritz-p\/planorama@(action-v1\.\d+\.\d+)/)[1];
  const sha = md.match(/ref: ([a-f0-9]{40})/)[1];
  return {checkActionReadme,md,meta,tag,sha};
}

test('action README pins the released examples and the matching synthetic snapshot', () => {
  const {checkActionReadme,md,meta,tag,sha} = readmeFixture();
  const check = text => checkActionReadme(text,tag,sha,meta,meta);
  check(md);
  for (const stale of ['action-v1.0.0','action-v1.999.0','v1','main','a'.repeat(40)]) {
    assert.throws(()=>check(md.replace('planorama@' + tag,'planorama@' + stale)),/quickstart example/);
  }
  assert.throws(()=>check(md.replace('ref: ' + sha,'ref: ' + '0'.repeat(40))),/examples\/plan.json/);
  assert.throws(()=>check(md.replace('plan: examples/plan.json','plan: private.json')),/examples\/plan.json/);
  assert.throws(()=>check(md.replace('planorama@v1\n','planorama@' + tag + '\n')),/plan example/);
  assert.throws(()=>check(md.replace('persist-credentials: false','persist-credentials: true')),/without persisting/);
  assert.throws(()=>check(md.replace('/blob/' + tag + '/action.yml','/blob/main/action.yml')),/link to/);
  assert.throws(()=>check('現在の公開版は ' + tag + '\n' + md),/pinned example/);
});

test('action README checks required examples and inputs on their respective revisions', () => {
  const {checkActionReadme,md,meta,tag,sha} = readmeFixture();
  const check = (text,pinned=meta,moving=meta) => checkActionReadme(text,tag,sha,pinned,moving);
  const examples = [...md.matchAll(/^```yaml\n[\s\S]*?^```$/gm)].map(m=>m[0]).filter(b=>b.includes('ritz-p/planorama@'));
  assert.equal(examples.length,4);
  for (const example of examples) assert.throws(()=>check(md.replace(example,'')),/missing Action/);
  assert.throws(()=>check(md + '\n' + examples[0]),/duplicate quickstart/);
  assert.throws(()=>check(md.replace('    state: current.tfstate','    plan: plan.json\n    state: current.tfstate')),/exactly one/);
  assert.throws(()=>check(md.replace('    format: mermaid','    unknown: mermaid')),/unknown/);
  assert.throws(()=>check(md.replace('    fail-scope: new','    fail-scope: all')),/SARIF/);
  assert.throws(()=>check(md.replace('    binary-version: bundled','    binary-version: v0.1.1')),/bundled/);
  const pinned=meta.replace('  changed-only:','  other:');
  const moving=meta.replace('  before-state:','  other:');
  check(md,pinned,moving);
  assert.throws(()=>check(md,moving,meta),/before-state/);
  assert.throws(()=>check(md,meta,pinned),/changed-only/);
});

test('action publication isolates tag writes behind manual verification', () => {
  const workflow = fs.readFileSync('.github/workflows/action_version.yml','utf8');
  assert.deepEqual([...workflow.split('\npermissions:')[0].matchAll(/^  (\w+):/gm)].map(match=>match[1]),['workflow_dispatch']);
  const [verify,publish] = workflow.split('\n  publish:\n');
  assert.match(verify,/default: false/);
  assert.doesNotMatch(verify,/contents: write/);
  assert.match(verify,/requireLayoutQuality\(github, context.repo, context.sha\)/);
  assert.match(verify,/ACTION_PUBLISH: 'false'/);
  assert.match(publish,/needs: verify/);
  assert.match(publish,/inputs.publish && github.ref == 'refs\/heads\/main' && inputs.expected_sha == github.sha/);
  assert.match(publish,/contents: write/);
  assert.match(publish,/ACTION_PUBLISH: 'true'/);
});

test('action verification checks both viewers and records the candidate only on success', t => {
  const workflow = fs.readFileSync('.github/workflows/action_version.yml','utf8').split('\n  publish:\n')[0];
  const renders = workflow.split('      - uses: ./\n').slice(1).map(step=>step.split('      - name:')[0]);
  assert.equal(renders.length,2);
  assert.match(renders[0],/id: report\n/);
  assert.doesNotMatch(renders[0],/binary-version/);
  assert.match(renders[1],/id: bundled\n/);
  assert.match(renders[1],/binary-version: bundled\n/);
  for (const render of renders) {
    assert.match(render,/plan: examples\/plan.json\n/);
    assert.match(render,/risk-analysis: 'true'/);
    assert.match(render,/upload-artifact: 'false'/);
  }
  const verify = workflow.split('      - name: Verify source and bundled reports\n')[1].split('\n      - name:')[0];
  const [mapping,script] = verify.split('        run: |\n');
  const root = fixture(t).RUNNER_TEMP;
  const env = {PATH:process.env.PATH,ACTION_TAG:'action-v1.2.3',GITHUB_SHA:'a'.repeat(40),
    GITHUB_STEP_SUMMARY:path.join(root,'summary')};
  for (const [prefix,id] of [['SOURCE','report'],['BUNDLED','bundled']]) {
    for (const [suffix,output] of [['HTML','diagram'],['RISK','risk-report']]) {
      const key = prefix + '_' + suffix;
      assert.ok(mapping.includes(key + ': ${{ steps.' + id + '.outputs.' + output + ' }}'));
      env[key] = path.join(root,key);
    }
  }
  const run = () => require('node:child_process').execFileSync('bash',['-e','-c',script],{env,stdio:'pipe'});
  const html = '<!doctype html><div id="review-actions"></div><select id="theme"></select>';
  const risk = '| Resource replacement | 1 |';
  for (const key of ['SOURCE_HTML','BUNDLED_HTML']) fs.writeFileSync(env[key],html);
  for (const file of [env.SOURCE_RISK,env.BUNDLED_RISK]) fs.writeFileSync(file,risk.replace('1','10'));
  assert.throws(run,{status:1});
  fs.writeFileSync(env.SOURCE_RISK,risk);
  fs.writeFileSync(env.BUNDLED_RISK,'different');
  assert.throws(run,{status:1});
  fs.writeFileSync(env.BUNDLED_RISK,risk);
  for (const key of ['SOURCE_HTML','BUNDLED_HTML']) {
    fs.writeFileSync(env[key],'<!doctype html>');
    assert.throws(run,{status:1});
    fs.writeFileSync(env[key],html);
  }
  assert.ok(!fs.existsSync(env.GITHUB_STEP_SUMMARY));
  run();
  const summary = fs.readFileSync(env.GITHUB_STEP_SUMMARY,'utf8');
  assert.ok(summary.includes(env.ACTION_TAG) && summary.includes(env.GITHUB_SHA));
});

test('multicloud risk rules verify identity and withhold unknowns',()=>{
  const {analyze,exceeds}=require('../../scripts/action-risk.cjs');
  const changes=[];
  for (const [provider,type,fields] of [
    ['oracle/oci','oci_core_security_list',{ingress_security_rules:[{source:'::/0',protocol:'6'}]}],
    ['digitalocean/digitalocean','digitalocean_firewall',{inbound_rule:[{source_addresses:['0.0.0.0/0'],protocol:'tcp',port_range:'22'}]}],
    ['mongodb/mongodbatlas','mongodbatlas_project_ip_access_list',{cidr_block:'0.0.0.0/0'}],
    ['oracle/oci','oci_objectstorage_bucket',{access_type:'ObjectRead'}],
    ['digitalocean/digitalocean','digitalocean_spaces_bucket',{acl:'public-read'}],
  ]) {
    const row={provider_name:'registry.terraform.io/'+provider,type,change:{actions:['create'],after:fields}};
    changes.push(row,{...row,provider_name:'other/'+provider},{...row,mode:'data'},
      {...row,change:{actions:['update'],before:fields,after:fields}},
      {...row,change:{...row.change,after_sensitive:true}},{...row,change:{...row.change,after_unknown:true}});
  }
  const {counts,report}=analyze({resource_changes:changes});
  assert.equal(counts.ingress,3);
  assert.equal(counts.acl,2);
  assert.equal(counts.unknown,10);
  assert.doesNotMatch(report,/0\.0\.0\.0|ObjectRead|public-read/);
  assert.equal(exceeds(counts,'high'),true);
  assert.equal(exceeds(counts,'critical'),false);
  assert.equal(exceeds(counts,'none'),false);
  assert.throws(()=>exceeds(counts,'typo'));
  for (const [provider_name,type] of [['oracle/oci','oci_database_db_system'],['mongodb/mongodbatlas','mongodbatlas_advanced_cluster'],['digitalocean/digitalocean','digitalocean_database_cluster']]) {
    const row={provider_name,type,change:{actions:['delete','create']}};
    const result=analyze({resource_changes:[row,{...row,provider_name:'other/cloud'}]});
    assert.equal(result.counts.database,1);
    assert.equal(exceeds(result.counts,'critical'),true);
  }
});

test('action evaluates thresholds only after report generation',t=>{
  const env={...fixture(t),PLANORAMA_FAIL_ON:'medium',PLANORAMA_BEFORE:'',PLANORAMA_SUMMARY:'false'};
  const write=actions=>fs.writeFileSync(path.join(env.GITHUB_WORKSPACE,env.PLANORAMA_INPUT),JSON.stringify({
    resource_changes:[{type:'docker_container',change:{actions}}]}));
  write(['delete','create']);
  run('cli',env,()=>{});
  const output=fs.readFileSync(env.GITHUB_OUTPUT,'utf8');
  assert.match(output,/risk_failed=true/);
  assert.match(fs.readFileSync(output.match(/^risk_report=(.+)$/m)[1],'utf8'),/Resource replacement \| 1/);
  const action=fs.readFileSync('action.yml','utf8');
  assert.ok(action.indexOf('steps.render.outputs.risk_failed')>action.indexOf('scripts/action-comment.cjs'));
  assert.throws(()=>run('cli',{...env,PLANORAMA_FAIL_ON:'warn'},()=>{}));
});

test('mixed IAM statements keep known wildcards and flag unsupported statements', () => {
  const {analyze, exceeds} = require('../../scripts/action-risk.cjs');
  const allow = {Effect:'Allow', Action:'s3:Get*', Resource:'*'};
  const other = {Effect:'Allow', NotAction:'s3:DeleteObject', Resource:'*'};
  const review = (Statement, change = {}) => analyze({resource_changes:[{
    type:'aws_iam_policy', change:{actions:['create'], after:{policy:JSON.stringify({Statement})}, ...change},
  }]});
  for (const statements of [[allow, other], [other, allow], [null, allow]]) {
    const {counts, report} = review(statements);
    assert.equal(counts.wildcard, 1);
    assert.equal(counts.unknown, 1);
    assert.ok(exceeds(counts, 'high'));
    assert.doesNotMatch(report, /s3:/);
  }
  const hidden = review([allow, other], {after_sensitive:{policy:true}});
  assert.equal(hidden.counts.wildcard, 0);
  assert.equal(hidden.counts.unknown, 1);
});

test('partial risk masks preserve known findings and hide secret siblings',()=>{
  const {analyze}=require('../../scripts/action-risk.cjs');
  const row=(type,after,after_unknown,after_sensitive)=>({type,change:{actions:['create'],after,after_unknown,after_sensitive}});
  const {counts,report}=analyze({resource_changes:[
    row('aws_security_group',{ingress:[{cidr_blocks:['0.0.0.0/0']},{cidr_blocks:['SECRET']}]},{ingress:[{},true]}),
    row('aws_s3_bucket_public_access_block',{block_public_acls:false,restrict_public_buckets:false},{restrict_public_buckets:true}),
    row('aws_security_group_rule',{type:'ingress',cidr_blocks:['0.0.0.0/0','SECRET']},{},{cidr_blocks:[false,true]}),
    row('aws_security_group',{ingress:[{cidr_blocks:['::/0']}]},{},{ingress:[{cidr_blocks:true}]}),
    row('aws_security_group',{ingress:[{cidr_blocks:['::/0'],description:'SECRET'}]},{},{ingress:[{description:true}]})
  ]});
  assert.equal(counts.ingress,3);
  assert.equal(counts.block,1);
  assert.equal(counts.unknown,5);
  assert.doesNotMatch(report,/SECRET|0\.0\.0\.0/);
});

test('IAM risk signals ignore object key order and preserve array order', () => {
  const {analyze, exceeds} = require('../../scripts/action-risk.cjs');
  const plan = statement => ({resource_changes:[{
    address:'aws_iam_policy.demo', type:'aws_iam_policy',
    change:{actions:['create'], after:{policy:JSON.stringify({Statement:[statement]})}},
  }]});
  const statement = {
    Effect:'Allow', Action:['s3:Get*', 's3:ListBucket'], Resource:'*',
    Condition:{StringEquals:{first:'a', second:'b'}},
  };
  const baseline = plan(statement);
  const reordered = {
    Condition:{StringEquals:{second:'b', first:'a'}},
    Resource:'*', Action:statement.Action, Effect:'Allow',
  };
  const same = analyze(plan(reordered), {baseline});
  assert.equal(same.counts.wildcard, 1);
  assert.equal(same.introduced.wildcard, 0);
  assert.ok(!exceeds(same.introduced, 'high'));
  const update = {type:'aws_iam_policy', change:{actions:['update'],
    before:baseline.resource_changes[0].change.after, after:plan(reordered).resource_changes[0].change.after}};
  assert.equal(analyze({resource_changes:[update]}).counts.wildcard, 0);
  for (const Action of [['s3:*'], [...statement.Action].reverse()]) {
    const changed = analyze(plan({...reordered, Action}), {baseline});
    assert.ok(exceeds(changed.introduced, 'high'));
  }
});

test('new risk thresholds compare identities and signals without exposing exclusions',t=>{
  const env={...fixture(t),PLANORAMA_FAIL_ON:'high',PLANORAMA_FAIL_SCOPE:'new',
    PLANORAMA_EXCLUSIONS:'risk.toml',PLANORAMA_SARIF:'true',PLANORAMA_SUMMARY:'false'};
  const policy=path.join(env.GITHUB_WORKSPACE,'risk.toml');
  fs.writeFileSync(policy,'[[exclude]]\naddress = "SECRET"\nreason = "PRIVATE"\n');
  const row=port=>({type:'aws_security_group_rule',address:'aws_security_group_rule.private',
    change:{actions:['create'],after:{type:'ingress',cidr_blocks:['0.0.0.0/0'],from_port:port}}});
  const db={type:'aws_db_instance',address:'SECRET',change:{actions:['delete']}};
  fs.writeFileSync(path.join(env.GITHUB_WORKSPACE,env.PLANORAMA_BEFORE),JSON.stringify({resource_changes:[row(80)]}));
  function check(port,fresh) {
    fs.writeFileSync(path.join(env.GITHUB_WORKSPACE,env.PLANORAMA_INPUT),JSON.stringify({resource_changes:[db,row(port)]},null,2));
    fs.writeFileSync(env.GITHUB_OUTPUT,'');
    run('cli',env,()=>{});
    const output=fs.readFileSync(env.GITHUB_OUTPUT,'utf8');
    assert.ok(output.includes('risk_failed='+fresh));
    const read=name=>fs.readFileSync(output.match(new RegExp('^'+name+'=(.+)$','m'))[1],'utf8');
    const sarif=JSON.parse(read('sarif')), report=read('risk_report');
    assert.equal(sarif.version,'2.1.0');
    const results=sarif.runs[0].results;
    assert.equal(results.length,1);
    assert.equal(results[0].ruleId,'planorama/ingress');
    assert.equal(results[0].locations[0].physicalLocation.region.startLine,12);
    assert.ok(report.includes(fresh?'New findings: 1':'Existing: 1'));
    assert.match(report,/Excluded findings: 1/);
    assert.doesNotMatch(report+read('sarif'),/SECRET|PRIVATE|0\.0\.0\.0|aws_security_group_rule/);
  }
  check(80,false);
  check(443,true);
  for (const snapshot of [{planned_values:{}},{resource_drift:[]}]) {
    fs.writeFileSync(path.join(env.GITHUB_WORKSPACE,env.PLANORAMA_BEFORE),JSON.stringify({format_version:'1.2',...snapshot}));
    check(80,true);
  }
  assert.throws(()=>run('cli',{...env,PLANORAMA_BEFORE:''},()=>{}));
});

test('risk exclusions require selectors and reasons and reject unknown syntax',()=>{
  const {exclusions,sarif}=require('../../scripts/action-reports.cjs');
  for (const bad of ['rule="acl"','[[exclude]]\nreason="missing"','[[exclude]]\naddress="x"',
    '[[exclude]]\nrule="typo"\nreason="r"','[[exclude]]\nrule="acl"\nrule="acl"\nreason="r"']) {
    assert.throws(()=>exclusions(bad));
  }
  assert.deepEqual(exclusions("[[exclude]]\nrule='acl'\nreason='x # 1' # test"),[{rule:'acl',reason:'x # 1'}]);
  assert.throws(()=>sarif([], '/workspace','/elsewhere/input.json','{}'));
});

test('bundled binary selector downloads only the pinned Linux archive',()=>{
  const {install}=require('../../scripts/action-install.cjs');
  const env={PLANORAMA_BINARY_VERSION:'bundled'};
  assert.throws(()=>install('unused',{...env,PLANORAMA_BINARY_SHA256:'0'.repeat(64)},assert.fail),/already pins a digest/);
  if (process.platform!=='linux' || process.arch!=='x64') {
    assert.throws(()=>install('unused',env,assert.fail), /Linux x64/);
    return;
  }
  assert.throws(()=>install('unused',env,url=>{
    assert.match(url,/\/v0\.2\.1\/planorama-v0\.2\.1-x86_64-unknown-linux-gnu\.tar\.gz$/);
    return Buffer.from('unverified');
  }),/digest mismatch/);
});

test('action supports state and Mermaid with bundled but not explicit v0.1.1', t => {
  const env = {...fixture(t), PLANORAMA_CHANGED:'false', PLANORAMA_SUMMARY:'false'};
  const state = 'snapshot.tfstate';
  fs.writeFileSync(path.join(env.GITHUB_WORKSPACE,state), JSON.stringify({version:4,resources:[]}));
  for (const inputs of [
    {PLANORAMA_INPUT:'', PLANORAMA_STATE:state},
    {PLANORAMA_BEFORE:'', PLANORAMA_BEFORE_STATE:state},
    {PLANORAMA_FORMAT:'mermaid'},
  ]) {
    const options = {...env, ...inputs};
    const calls = [];
    run('cli', {...options, PLANORAMA_BINARY_VERSION:'bundled'}, (_,args)=>calls.push(args));
    assert.equal(calls.length, 2);
    assert.throws(()=>run('cli', {...options, PLANORAMA_BINARY_VERSION:'v0.1.1'}, assert.fail), /compatible binary/);
  }
});

test('action compares two state formats and embeds only anonymous Mermaid',async t=>{
  const env={...fixture(t),PLANORAMA_CHANGED:'false',PLANORAMA_FORMAT:'mermaid',PLANORAMA_COMMENT:'true',
    GITHUB_EVENT_NAME:'pull_request',GITHUB_REPOSITORY:'test/repo',GITHUB_API_URL:'https://api.github.com',
    GITHUB_SERVER_URL:'https://github.com',GITHUB_RUN_ID:'12'};
  env.PLANORAMA_STATE=env.PLANORAMA_INPUT;
  env.PLANORAMA_BEFORE_STATE=env.PLANORAMA_BEFORE;
  delete env.PLANORAMA_INPUT;
  delete env.PLANORAMA_BEFORE;
  const write=(file,obj)=>fs.writeFileSync(path.join(env.GITHUB_WORKSPACE,file),JSON.stringify(obj));
  write(env.PLANORAMA_STATE,{version:4,resources:[{mode:'managed',instances:[{attributes:{value:'PRIVATE'}},{deposed:'old'}]}]});
  write(env.PLANORAMA_BEFORE_STATE,{format_version:'1.0',values:{root_module:{}}});
  assert.match(planSummary({format_version:'1.0',values:{root_module:{child_modules:[{resources:[{mode:'data'}]}]}}}),/data \| 1/);
  const mock=(_,args)=>fs.writeFileSync(args.at(-1),args[0]==='diff'?'## Difference':'```mermaid\nflowchart LR\n  n0["safe"]\n```\n');
  run('cli',env,mock);
  const summary=fs.readFileSync(env.GITHUB_STEP_SUMMARY,'utf8');
  assert.match(summary,/managed \| 1/);
  assert.match(summary,/deposed \| 1/);
  assert.match(summary,/flowchart LR/);
  assert.match(summary,/Difference/);
  assert.doesNotMatch(summary,/PRIVATE/);
  const outputs=fs.readFileSync(env.GITHUB_OUTPUT,'utf8');
  env.PLANORAMA_COUNTS=outputs.match(/^counts=(.+)$/m)[1];
  env.PLANORAMA_COMMENT_DIAGRAM=outputs.match(/^comment_diagram=(.+)$/m)[1];
  assert.equal(path.basename(env.PLANORAMA_COMMENT_DIAGRAM),'diagram.md');
  let body;
  const event={number:7,pull_request:{head:{repo:{full_name:'test/repo'},sha:'abc'}}};
  await require('../../scripts/action-comment.cjs').publish(env,event,async(url,options)=>{
    if(options.method==='POST') body=JSON.parse(options.body).body;
    return {ok:true,json:()=>url.endsWith('/pulls/7')?{head:{sha:'abc'},state:'open'}:[]};
  });
  assert.match(body,/flowchart LR/);
  assert.doesNotMatch(body,/PRIVATE/);
  fs.writeFileSync(env.GITHUB_OUTPUT,'');
  fs.writeFileSync(env.GITHUB_STEP_SUMMARY,'');
  run('cli',{...env,PLANORAMA_ANONYMIZE:'false'},mock);
  assert.doesNotMatch(fs.readFileSync(env.GITHUB_OUTPUT,'utf8'),/comment_diagram/);
  assert.doesNotMatch(fs.readFileSync(env.GITHUB_STEP_SUMMARY,'utf8'),/flowchart/);
  for(const invalid of [{PLANORAMA_INPUT:'extra'},{PLANORAMA_BEFORE:'extra'},{PLANORAMA_CHANGED:'true'},
    {PLANORAMA_RISK:'true'},{PLANORAMA_VIEW:'overview'}]){
    assert.throws(()=>run('cli',{...env,...invalid},assert.fail),/Specify|Conflicting|require|support|compatible/);
  }
});

test('action bounds Mermaid and rejects additional Markdown outside the diagram',t=>{
  const env=fixture(t),file=path.join(env.RUNNER_TEMP,'diagram.md');
  const {inlineDiagram}=require('../../scripts/action.cjs');
  fs.writeFileSync(file,'```mermaid\nflowchart LR\n```\nextra');
  assert.throws(()=>inlineDiagram(file,100),/Invalid Mermaid/);
  assert.match(inlineDiagram(file,10),/too large/);
});
