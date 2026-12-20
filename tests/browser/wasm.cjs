const assert = require('node:assert/strict');
const {full} = require('./wasm-suite.cjs');
const {fork} = require('node:child_process');
const {readFileSync, mkdtempSync, rmSync, existsSync, appendFileSync} = require('node:fs');
const {join, resolve} = require('node:path');
const {Driver, By, wait} = require('./webdriver.cjs');

const root = resolve(__dirname, '../..');
const binary = join(process.env.CARGO_TARGET_DIR || join(root, 'target'), 'release/planorama');
const nativeReference = require('../support/native-reference.cjs')(binary);
const small = readFileSync(join(root, 'tests/fixtures/viewer-plan.json'), 'utf8');
const server = fork(join(root, 'scripts/serve-browser.cjs'), [], {env: {...process.env, PORT: '0'}, stdio: ['ignore', 'inherit', 'inherit', 'ipc']});
const temp = mkdtempSync(join(root, 'output/planorama-wasm-'));
let phaseStart = performance.now();
const checkpoint = phase => {
  const now = performance.now();
  const seconds = ((now - phaseStart) / 1000).toFixed(3);
  if (process.env.WASM_BROWSER_TIMINGS) {
    appendFileSync(process.env.WASM_BROWSER_TIMINGS, `${phase}\t${seconds}\n`);
  }
  phaseStart = now;
};

async function main() {
  const port = await new Promise((resolve, reject) => {
    server.once('message', message => resolve(message.port));
    server.once('error', reject);
    server.once('exit', () => reject(new Error('Static server exited')));
  });
  const driver = await Driver.start();
  const run = (json, options = {}, operation = 'generate') => {
    driver.execute_script(`
      window.testResult = null;
      window.progressStages = [];
      const w = new Worker(assets.url);
      w.onmessage = ({data}) => {
        if (data.type === 'progress') { window.progressStages.push(data); return; }
        window.testResult = data; w.terminate();
      };
      w.onerror = () => { window.testResult = {ok: false, trap: true}; w.terminate(); };
      w.postMessage({module: assets.module, json: arguments[0], options: arguments[1], operation: arguments[2]});
    `, json, options, operation);
    return wait(() => driver.execute_script('return window.testResult ? [window.testResult] : null'), 'Wasm result', 180000)[0];
  };
  const status = () => driver.execute_script("return document.getElementById('status').textContent");
  const submit = (json, format) => driver.execute_script(`
    const transfer = new DataTransfer();
    transfer.items.add(new File([arguments[0]], 'plan.json', {type: 'application/json'}));
    document.getElementById('file').files = transfer.files;
    document.getElementById('format').value = arguments[1];
    document.getElementById('generate-form').requestSubmit();
  `, json, format);
  try {
    require('./wasm-options.cjs').checkStartupFailure({driver, url: `http://127.0.0.1:${port}/`, status});
    driver.get(`http://127.0.0.1:${port}/`);
    wait(() => status().startsWith('Ready.'), 'asset loading', 30000);
    driver.execute_cdp_cmd('Network.enable', {});
    driver.execute_cdp_cmd('Network.emulateNetworkConditions', {offline: true, latency: 0, downloadThroughput: 0, uploadThroughput: 0});
    driver.get_log('performance');
    checkpoint('startup');
    require('./wasm-named.cjs')({driver, root, binary});
    checkpoint('named-inputs');
    require('./wasm-modules.cjs')({
      driver, small, run, status,
      native: nativeReference,
    });
    checkpoint('modules');
    require('./wasm-resources.cjs')({driver, run,
      native: nativeReference,
    });
    checkpoint('resources');
    require('./wasm-flow-logs.cjs')({run, native: nativeReference});
    require('./wasm-options.cjs')({
      driver, small, run, submit, status,
      native: nativeReference,
    });
    checkpoint('options');
    require('./wasm-settings.cjs')({driver, small, submit, status});
    checkpoint('settings-files');
    for (const [options, args] of [
      [{}, []],
      [{format: 'html'}, ['--format', 'html']],
      [{changed_only: true}, ['--changed-only']],
      [{focus: 'aws_ecs_service.app', focus_depth: 0, address_format: 'terraform'}, ['--focus', 'aws_ecs_service.app', '--focus-depth', '0', '--address-format', 'terraform']],
      [{modules: ['module.worker'], icon_mode: 'service-name', hide_relationship_legend: true}, ['--modules', 'module.worker', '--icon-mode', 'service-name', '--hide-relationship-legend']],
    ]) {
      const result = run(small, options);
      assert.equal(result.ok, true, JSON.stringify(result));
      assert.deepEqual(driver.execute_script('return progressStages.map(event => event.stage)'), ['parsing', 'selection', 'placement', 'routing', 'output']);
      assert.equal(driver.execute_script("return progressStages.every(event => Object.keys(event).sort().join(',') === 'request,stage,type')"), true);
      const native = nativeReference(small, args);
      assert.equal(result.content, native, `Native/Wasm exact parity: ${JSON.stringify(options)}`);
      console.log(JSON.stringify({fixture: 'viewer-plan', options, elapsed_ms: result.elapsed_ms, memory_bytes: result.memory_bytes, output_bytes: Buffer.byteLength(result.content)}));
    }
    checkpoint('viewer-parity');
    for (const scenario of ['complete', 'incomplete', 'filtered']) {
      const metrics = JSON.parse(readFileSync(join(root, 'tests/fixtures/cloudwatch-metrics-plan.json'), 'utf8'));
      if (scenario === 'incomplete') {
        metrics.resource_changes[4].change.after_unknown = {firehose_arn: true};
        metrics.resource_changes[5].change.after_unknown = {template_name: true};
      }
      for (const format of ['svg', 'html']) {
        const input = JSON.stringify(metrics);
        const options = scenario === 'filtered' ? {format, focus: 'aws_cloudwatch_metric_stream.metrics', focus_depth: 0} : {format};
        const args = scenario === 'filtered' ? ['--format', format, '--focus', options.focus, '--focus-depth', '0'] : ['--format', format];
        const result = run(input, options);
        assert.equal(result.ok, true, JSON.stringify(result));
        assert.equal(result.content, nativeReference(input, args), `CloudWatch metrics native/Wasm ${format}/${scenario}`);
        assert.ok(!result.content.includes('PRIVATE_'));
      }
    }
    checkpoint('cloudwatch-metrics');
    for (const scenario of ['complete', 'incomplete', 'filtered']) {
      const alarms = JSON.parse(readFileSync(join(root, 'tests/fixtures/cloudwatch-alarms-plan.json'), 'utf8'));
      if (scenario === 'incomplete') alarms.resource_changes[3].change.after_unknown = {alarm_actions: [false, true, false]};
      for (const format of ['svg', 'html']) {
        const input = JSON.stringify(alarms);
        const options = scenario === 'filtered' ? {format, focus: 'aws_cloudwatch_alarm_mute_rule.maintenance', focus_depth: 0} : {format};
        const args = scenario === 'filtered' ? ['--format', format, '--focus', options.focus, '--focus-depth', '0'] : ['--format', format];
        const result = run(input, options);
        assert.equal(result.ok, true, JSON.stringify(result));
        assert.equal(result.content, nativeReference(input, args), `CloudWatch alarms native/Wasm ${format}/${scenario}`);
      }
    }
    checkpoint('cloudwatch-alarms');
    for (const fixture of ['eventbridge-references-plan', 'eventbridge-schemas-plan']) {
      const input = readFileSync(join(root, 'tests/fixtures/'+fixture+'.json'), 'utf8');
      for (const format of ['svg', 'html']) {
        const result = run(input, {format});
        assert.equal(result.ok, true, JSON.stringify(result));
        assert.equal(result.content, nativeReference(input, ['--format', format]), fixture+' native/Wasm '+format);
        assert.ok(!result.content.includes('PRIVATE_'));
      }
    }
    if (full) {
      require('./wasm-s3.cjs')({root, run, native: nativeReference});
      const aliases = readFileSync(join(root, 'tests/fixtures/aws-aliases-plan.json'), 'utf8');
      const serverless = JSON.parse(readFileSync(join(root, 'tests/fixtures/opensearch-serverless-plan.json'), 'utf8'));
      serverless.resource_changes[4].change.after_unknown = {subnet_ids: [false, true]};
      for (const format of ['svg', 'html']) {
        const input = JSON.stringify(serverless);
        const result = run(input, {format});
        assert.equal(result.ok, true, JSON.stringify(result));
        assert.equal(result.content, nativeReference(input, ['--format', format]), 'Serverless unknown network native/Wasm '+format);
        assert.ok(!result.content.includes('PRIVATE_'));
      }
      checkpoint('incomplete-serverless');
      const batch = JSON.parse(readFileSync(join(root, 'tests/fixtures/batch-plan.json'), 'utf8'));
      batch.resource_changes[7].change.after_unknown = {compute_environment_order: [{}, {compute_environment: true}]};
      for (const format of ['svg', 'html']) {
        const input = JSON.stringify(batch);
        const result = run(input, {format});
        assert.equal(result.ok, true, JSON.stringify(result));
        assert.equal(result.content, nativeReference(input, ['--format', format]), 'Batch incomplete queue native/Wasm '+format);
        assert.ok(!result.content.includes('PRIVATE_'));
      }
      checkpoint('incomplete-batch');
      const dms = JSON.parse(readFileSync(join(root, 'tests/fixtures/dms-plan.json'), 'utf8'));
      dms.resource_changes[5].change.after_unknown = {subnet_ids: [false, true]};
      dms.resource_changes[7].change.after_unknown = {endpoint_type: true};
      for (const format of ['svg', 'html']) {
        const input = JSON.stringify(dms);
        const result = run(input, {format});
        assert.equal(result.ok, true, JSON.stringify(result));
        assert.equal(result.content, nativeReference(input, ['--format', format]), 'DMS incomplete network/direction native/Wasm '+format);
        assert.ok(!result.content.includes('PRIVATE_'));
      }
      checkpoint('incomplete-dms');
      const sagemaker = JSON.parse(readFileSync(join(root, 'tests/fixtures/sagemaker-plan.json'), 'utf8'));
      sagemaker.resource_changes[7].change.after_unknown = {production_variants: [{}, {model_name: true}]};
      sagemaker.resource_changes[5].change.after_unknown = {vpc_config: [{subnets: [false, true]}]};
      for (const format of ['svg', 'html']) {
        const input = JSON.stringify(sagemaker);
        const result = run(input, {format});
        assert.equal(result.ok, true, JSON.stringify(result));
        assert.equal(result.content, nativeReference(input, ['--format', format]), 'SageMaker incomplete model/network native/Wasm '+format);
        assert.ok(!result.content.includes('PRIVATE_'));
      }
      checkpoint('incomplete-sagemaker');
      const logs = JSON.parse(readFileSync(join(root, 'tests/fixtures/cloudwatch-delivery-plan.json'), 'utf8'));
      for (const resource of logs.resource_changes) {
        if (resource.type === 'aws_cloudwatch_log_delivery_destination') resource.change.after_unknown = {delivery_destination_type: true};
        if (resource.type === 'aws_cloudwatch_log_delivery_source') resource.change.after_unknown = {log_type: true};
      }
      for (const format of ['svg', 'html']) {
        const input = JSON.stringify(logs);
        const result = run(input, {format, focus: 'aws_cloudwatch_log_delivery.delivery', focus_depth: 0});
        assert.equal(result.ok, true, JSON.stringify(result));
        assert.equal(result.content, nativeReference(input, ['--format', format, '--focus', 'aws_cloudwatch_log_delivery.delivery', '--focus-depth', '0']), 'CloudWatch incomplete/filtered native/Wasm '+format);
        assert.ok(!result.content.includes('PRIVATE_'));
      }
      for (const fixture of ['api-gateway-rest-plan', 'api-gateway-v2-plan', 'dynamodb-plan', 'elasticache-configuration-plan', 'memorydb-plan', 'dax-plan', 'eventbridge-configuration-plan', 'msk-plan', 'mq-plan', 'docdb-plan', 'neptune-plan', 'database-endpoints-plan', 'database-configuration-plan', 'database-snapshots-plan', 'database-events-plan', 'redshift-serverless-plan', 'apprunner-plan', 'networkfirewall-plan', 'opensearch-serverless-plan', 'batch-plan', 'fsx-lustre-plan', 'fsx-network-plan', 'efs-configuration-plan', 'ipam-plan', 'prefix-list-entries-plan', 'kinesis-owners-plan', 'messaging-policies-plan', 'backup-plan-rules-plan', 'backup-vaults-plan', 'vpc-controls-plan', 'cloudfront-observability-plan', 'cloudfront-security-plan', 'cloudfront-functions-plan', 'appsync-domains-plan', 'appsync-events-plan', 'search-connections-plan', 'search-domains-plan', 'search-network-plan', 'search-applications-plan', 'fsx-children-plan', 'datasync-plan', 'autoscaling-network-plan', 'dms-plan', 'sagemaker-plan', 'cloudwatch-delivery-plan', 'cloudwatch-logs-plan', 'lambda-policy-plan', 'lambda-async-plan', 'lambda-qualified-plan', 'lambda-config-plan', 'lambda-events-plan', 'ecs-capacity-plan', 'ecs-workloads-plan']) {
        const input = readFileSync(join(root, 'tests/fixtures/'+fixture+'.json'), 'utf8');
        for (const format of ['svg', 'html']) {
          const result = run(input, {format});
          assert.equal(result.ok, true, JSON.stringify(result));
          assert.equal(result.content, nativeReference(input, ['--format', format]), fixture+' native/Wasm '+format);
          assert.ok(!result.content.includes('PRIVATE_'));
          checkpoint(`${fixture}-${format}`);
        }
      }
      for (const format of ['svg', 'html']) {
        for (const icon_mode of ['service-name']) {
          const result = run(aliases, {format, icon_mode});
          assert.equal(result.ok, true, JSON.stringify(result));
          const native = nativeReference(aliases, ['--format', format, '--icon-mode', icon_mode]);
          assert.equal(result.content, native, `AWS aliases native/Wasm ${format}/${icon_mode}`);
          assert.ok(result.content.includes('aws_alb.web'));
        }
      }
      checkpoint('aliases');
    }
    for (const [json, options, code] of [
      ['secret{', {}, 'invalid_json'],
      ['{"format_version":"secret"}', {}, 'unsupported_input'],
      ['{"format_version":"1.0","values":{}}', {}, 'unsupported_input'],
      [small, {provider_plan: 'secret'}, 'invalid_options'],
      [small, {omit_relationship_legend: 'true'}, 'invalid_options'],
      [small, {states: ['secret']}, 'invalid_options'],
      [small, {focus: 'secret'}, 'selection_failed'],
      [small, {focus_depth: 2}, 'invalid_options'],
      [small, {spatial_types: ['aws_iam_policy']}, 'invalid_options'],
      [' '.repeat(32 * 1024 * 1024 + 1), {}, 'input_too_large'],
    ]) {
      const result = run(json, options);
      assert.equal(result.error?.code, code);
      assert.ok(!JSON.stringify(result).includes('secret'));
    }
    const resource={mode:'managed',type:'terraform_data',name:'example'};
    for (const state of [
      {format_version:'1.0',values:{root_module:{resources:[{...resource,address:'terraform_data.example',values:{input:'PRIVATE'}}]}}},
      {version:4,resources:[{...resource,instances:[{attributes:{input:'PRIVATE'}}]}]}
    ]) {
      const json=JSON.stringify(state);
      const result=run(json,{format:'svg'});
      assert.equal(result.ok,true);
      assert.equal(result.content,nativeReference(json,['--format','svg']));
      assert.ok(result.content.includes('terraform_data.example') && !result.content.includes('PRIVATE'));
    }
    checkpoint('errors');
    for (const fixture of ['iam', 'identity-providers', 'ssm']) {
      const json = readFileSync(join(root, `tests/fixtures/${fixture}-plan.json`), 'utf8');
      const spatial_types = ['aws_ssm_parameter', 'aws_cloudwatch_metric_alarm', 'aws_iam_role', 'aws_iam_user', 'aws_iam_group', 'aws_iam_openid_connect_provider', 'aws_iam_saml_provider'];
      for (const format of ['svg', 'html']) {
        const result = run(json, {format, spatial_types});
        assert.equal(result.ok, true, JSON.stringify(result));
        const native = nativeReference(json, ['--format', format, ...spatial_types.flatMap(type => ['--spatial-type', type])]);
        assert.equal(result.content, native, `Spatial native/Wasm parity: ${fixture}/${format}`);
      }
    }
    checkpoint('spatial-parity');
    for (const fixture of ['transfer-server', 'oam', 'cloudwan', 'networkmanager', 'classic-elb', 'rds-auxiliary', 'route53-health', 'direct-connect-hosted', 'direct-connect', 'vpclattice-resources', 'vpclattice', 's3vectors', 's3tables', 's3files', 'secrets-manager-references', 'kms-references', 'global-accelerator-custom', 'traffic-mirror', 'lambda-capacity', 'microvms', 'iam-policies', 'iam-credentials', 'identitystore', 'identity-center']) {
      const input = readFileSync(join(root, 'tests/fixtures/'+fixture+'-plan.json'), 'utf8');
      for (const format of ['svg', 'html']) {
        const result = run(input, {format});
        assert.equal(result.ok, true, JSON.stringify(result));
        assert.equal(result.content, nativeReference(input, ['--format', format]), fixture+' native/Wasm '+format);
        assert.ok(!result.content.includes('PRIVATE_'));
        assert.ok(!result.content.includes('OPAQUE_POLICY_PAYLOAD'));
      }
    }
    checkpoint('network-identity-parity');
    for (const fixture of ['aws-basic', 'service-labels']) {
      const basic = readFileSync(join(root, `tests/fixtures/${fixture}-plan.json`), 'utf8');
      for (const format of ['svg', 'html']) {
        for (const icon_mode of ['service-name']) {
          const result = run(basic, {format, icon_mode});
          assert.equal(result.ok, true, JSON.stringify(result));
          const native = nativeReference(basic, ['--format', format, '--icon-mode', icon_mode]);
          assert.equal(result.content, native, `Resource labels native/Wasm parity: ${fixture}/${format}/${icon_mode}`);
          assert.ok(!result.content.includes('PRIVATE_'));
        }
      }
    }
    checkpoint('labels-parity');
    submit('secret{', 'svg');
    wait(() => status() === 'Input is not valid plan JSON.', 'UI error');
    driver.execute_cdp_cmd('Browser.setDownloadBehavior', {behavior: 'allow', downloadPath: temp});
    for (const format of ['svg', 'html']) {
      driver.find_element(By.CSS_SELECTOR, '#file').send_keys(join(root, 'tests/fixtures/viewer-plan.json'));
      driver.execute_script("document.getElementById('format').value = arguments[0]; document.getElementById('generate-form').requestSubmit();", format);
      wait(() => status().startsWith('Generated in'), 'UI generation');
      driver.find_element(By.CSS_SELECTOR, '#download').click();
      wait(() => existsSync(join(temp, 'diagram.' + format)), 'offline download');
      const saved = readFileSync(join(temp, 'diagram.' + format), 'utf8');
      assert.equal(saved, run(small, {format}).content);
      driver.execute_script("document.getElementById('preview').scrollIntoView({block:'center'})");
      driver.command('POST', '/frame', {id: driver.find_element(By.CSS_SELECTOR, '#preview')});
      wait(() => driver.execute_script('return !!document.querySelector("svg")'), 'preview loaded');
      if (format === 'html') {
        wait(() => driver.execute_script('return document.getElementById("result-count").textContent.includes("resources")'), 'interactive HTML preview');
        driver.find_element(By.CSS_SELECTOR, '#search').click();
        driver.find_element(By.CSS_SELECTOR, '#search').send_keys('aws_ecs_service.app');
        wait(() => driver.execute_script('return document.querySelectorAll("#results button").length === 1'), 'preview search');
      }
      assert.equal(driver.execute_script('try { parent.document.body; return true; } catch { return false; }'), false);
      driver.command('POST', '/frame', {id: null});
    }
    submit(small,'mermaid');
    wait(()=>status().startsWith('Generated in'),'Mermaid generation');
    const md=run(small,{format:'mermaid'}).content;
    assert.equal(md,nativeReference(small,['--format','mermaid']));
    assert.equal(driver.execute_script("return document.getElementById('mermaid-source').value"),md);
    driver.find_element(By.CSS_SELECTOR,'#download').click();
    wait(()=>existsSync(join(temp,'diagram.md')),'Markdown download');
    assert.equal(readFileSync(join(temp,'diagram.md'),'utf8'),md);
    driver.command('POST','/frame',{id:driver.find_element(By.CSS_SELECTOR,'#preview')});
    wait(()=>driver.execute_script("return !!document.querySelector('main svg g.node')"),'Mermaid preview');
    driver.command('POST','/frame',{id:null});
    driver.execute_script("Object.defineProperty(navigator,'clipboard',{configurable:true,value:{writeText:async text=>window.copied=text}})");
    driver.find_element(By.CSS_SELECTOR,'#copy-mermaid').click();
    wait(()=>driver.execute_script('return window.copied')===md,'Copy Mermaid');
    driver.execute_script('delete navigator.clipboard;delete window.copied');
    checkpoint('offline-download-preview');
    const hostile = JSON.stringify({format_version: '1.2', resource_changes: [{
      address: 'terraform_data.<img src="https://example.invalid/leak" onerror="parent.pwned=1"><script>parent.pwned=1</script>',
      type: 'terraform_data', change: {actions: ['create'], after: {input: 'PRIVATE_VALUE_SENTINEL'}},
    }]});
    for (const format of ['svg', 'html','mermaid']) {
      const result = run(hostile, {format});
      assert.equal(result.ok, true);
      assert.ok(!result.content.includes('PRIVATE_VALUE_SENTINEL'));
      submit(hostile, format);
      wait(() => status().startsWith('Generated in'), 'hostile preview');
      driver.command('POST', '/frame', {id: driver.find_element(By.CSS_SELECTOR, '#preview')});
      assert.equal(driver.execute_script('return document.querySelectorAll("img[onerror], script[src]").length'), 0);
      driver.command('POST', '/frame', {id: null});
      assert.equal(driver.execute_script('return window.pwned || null'), null);
    }
    checkpoint('hostile-preview');
    const largePath = join(root, 'examples/terraform-large/plan.json');
    const large = readFileSync(largePath, 'utf8');
    driver.execute_script(`
      window.StateWorker = Worker;
      window.Worker = class { postMessage() {} terminate() {} };
    `);
    submit(small, 'svg');
    wait(() => driver.execute_script('return !!worker'), 'worker start');
    driver.execute_script(`
      window.oldCompletion = worker.onmessage;
      document.getElementById('spatial-aws_iam_role').checked = true;
      document.getElementById('spatial-aws_iam_role').dispatchEvent(new Event('input', {bubbles: true}));
    `);
    assert.equal(driver.execute_script('return worker === undefined'), true);
    assert.ok(status().startsWith('Settings changed.'));
    assert.equal(driver.execute_script('return elapsedTimer === undefined'), true);
    driver.find_element(By.CSS_SELECTOR, '#reset-settings').click();
    submit(small, 'svg');
    wait(() => driver.execute_script('return !!worker'), 'worker before reset');
    driver.find_element(By.CSS_SELECTOR, '#reset-settings').click();
    assert.equal(driver.execute_script('return worker === undefined'), true);
    assert.ok(status().startsWith('Settings reset'));
    submit(small, 'svg');
    wait(() => driver.execute_script('return !!worker'), 'worker before file replacement');
    driver.execute_script("window.replacedWorker = worker; document.getElementById('file').dispatchEvent(new Event('change', {bubbles: true}));");
    assert.equal(driver.execute_script('return worker !== replacedWorker'), true);
    submit(small, 'svg');
    wait(() => driver.execute_script('return !!worker'), 'worker before error');
    driver.execute_script("worker.onerror({preventDefault() {}});");
    assert.equal(status(), 'Diagram generation failed. Try a smaller plan.');
    assert.equal(driver.execute_script('return worker === undefined'), true);
    assert.equal(driver.execute_script('return elapsedTimer === undefined'), true);
    driver.execute_script('window.Worker = StateWorker;');
    checkpoint('controlled-worker-state');
    submit(large, 'svg');
    wait(() => driver.execute_script('return !!worker'), 'worker before cancel');
    wait(() => status() === 'Routing connections…', 'large fixture routing stage', 180000);
    assert.equal(driver.execute_script("return document.getElementById('cancel').disabled"), false);
    assert.match(driver.execute_script("return document.getElementById('elapsed').textContent"), /^Elapsed: \d+ s$/);
    const routingStatus = status();
    driver.execute_script("worker.onmessage({data: {type: 'progress', request: serial - 1, stage: 'output'}});");
    assert.equal(status(), routingStatus, 'Wrong request progress is discarded');
    driver.find_element(By.CSS_SELECTOR, '#cancel').click();
    assert.ok(status().startsWith('Cancelled.'));
    assert.equal(driver.execute_script('return elapsedTimer === undefined'), true);
    submit(small, 'svg');
    wait(() => status().startsWith('Generated in'), 'retry after cancellation');
    const currentStatus = status();
    driver.execute_script("oldCompletion({data: {ok: false, error: {message: 'STALE'}}});");
    driver.execute_script("oldCompletion({data: {type: 'progress', request: serial, stage: 'routing'}});");
    assert.equal(status(), currentStatus, 'Stale completion cannot replace a newer result');
    assert.equal(driver.execute_script('return elapsedTimer === undefined'), true);
    checkpoint('large-progress-cancel-retry');
    if (full) {
      const largeResult = run(large);
      assert.equal(largeResult.ok, true);
      assert.deepEqual(driver.execute_script('return progressStages.map(event => event.stage)'), ['parsing', 'selection', 'placement', 'routing', 'output']);
      assert.equal(driver.execute_script("return progressStages.every(event => Object.keys(event).sort().join(',') === 'request,stage,type')"), true);
      checkpoint('large-wasm-completion');
      const native = nativeReference(large, [], {timeout: 180000, maxBuffer: 64 * 1024 * 1024});
      assert.equal(largeResult.content, native, 'Large native/Wasm exact parity');
      checkpoint('large-native-parity');
      console.log(JSON.stringify({fixture: 'terraform-large', input_bytes: Buffer.byteLength(large), elapsed_ms: largeResult.elapsed_ms, memory_bytes: largeResult.memory_bytes, output_bytes: Buffer.byteLength(largeResult.content)}));
    }
    const requests = driver.get_log('performance').map(entry => JSON.parse(entry.message).message)
      .filter(entry => entry.method === 'Network.requestWillBeSent' && /^https?:/.test(entry.params.request.url));
    assert.deepEqual(requests, [], 'No HTTP requests after assets load, including after worker cancellation');
    assert.equal(driver.execute_script('return localStorage.length + sessionStorage.length'), 0);
    driver.execute_script('window.databaseNames = null; indexedDB.databases().then(dbs => { window.databaseNames = dbs.map(db => db.name); });');
    assert.deepEqual(wait(() => driver.execute_script('return window.databaseNames'), 'IndexedDB check'), []);
    const errors = driver.get_log('browser').filter(entry => entry.level === 'SEVERE');
    assert.deepEqual(errors, []);
    checkpoint('offline-storage-console');
    console.log('Browser Wasm: parity, errors, isolated previews, downloads, cancellation and offline checks passed.');
  } finally {
    console.log({nativeReference: nativeReference.stats});
    await driver.quit();
  }
}

main().catch(error => { console.error(error); process.exitCode = 1; }).finally(() => {
  server.kill();
  rmSync(temp, {recursive: true, force: true});
});
