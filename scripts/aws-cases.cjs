const fs = require('node:fs');
const path = require('node:path');
const {createHash} = require('node:crypto');
const {execFileSync} = require('node:child_process');

const provider = 'registry.terraform.io/hashicorp/aws';
const regions = ['us-east-1', 'us-west-2', 'ap-northeast-1'];
const range = n => Array.from({length:n}, (_, i) => i);

function fixture() {
  const root = {resources:[]};
  const providers = {};
  const changes = [];
  const expected = [];
  const plan = {format_version:'1.2', configuration:{provider_config:providers, root_module:root}, resource_changes:changes};

  function scope(region = regions[0], modules = []) {
    const key = 'aws.' + region.replaceAll('-', '_');
    providers[key] = {full_name:provider, expressions:{region:{constant_value:region}}};
    let current = root;
    let prefix = '';
    for (const name of modules) {
      current.module_calls ??= {};
      current.module_calls[name] ??= {module:{resources:[]}};
      current = current.module_calls[name].module;
      prefix += 'module.' + name + '.';
    }
    function add(address, after = {}) {
      const [type, name] = address.split('.');
      const expressions = {};
      current.resources.push({address, provider_config_key:key, expressions});
      changes.push({address:prefix + address, type, name, mode:'managed', provider_name:provider,
        change:{actions:['create'], after}});
      return {address, expressions, after};
    }
    function link(source, field, target, attribute = 'id') {
      const parts = field.split('.');
      const leaf = parts.pop();
      let values = source.after, inputs = source.expressions;
      for (const part of parts) {
        values = (values[part] ??= [{}])[0];
        inputs = (inputs[part] ??= [{}])[0];
      }
      values[leaf] = target.after[attribute];
      inputs[leaf] = {references:[target.address + '.' + attribute]};
      expected.push({source:prefix + source.address, field, target:prefix + target.address, attribute});
    }
    return {add, link, region};
  }
  return {plan, expected, scope};
}

function services({scope}, width, count) {
  const {add, link} = scope();
  const lb = add('aws_lb.front', {arn:'front-arn', load_balancer_type:'application'});
  const clusters = range(count).map(i => add('aws_ecs_cluster.cell_' + i, {id:'cell-' + i}));
  for (const i of range(width)) {
    const listener = add('aws_lb_listener.port_' + i, {arn:'port-' + i, port:8080 + i, default_action:[{type:'forward'}]});
    const group = add('aws_lb_target_group.pool_' + i, {arn:'group-' + i, target_type:'ip'});
    const service = add('aws_ecs_service.app_' + i, {name:'app-' + Math.floor(i / count)});
    link(listener, 'load_balancer_arn', lb, 'arn');
    link(listener, 'default_action.target_group_arn', group, 'arn');
    link(service, 'load_balancer.target_group_arn', group, 'arn');
    link(service, 'cluster', clusters[i % count]);
  }
  return ['ALB の ' + width + ' ポートから ' + count + ' 個の ECS クラスターに分岐',
    'pool_1 に登録されるサービスと所属クラスターはどれか'];
}

function workers({scope}, width, count) {
  const {add, link} = scope();
  const queues = range(count).map(i => add('aws_sqs_queue.errors_' + i, {arn:'errors-' + i}));
  for (const i of range(width)) {
    const fn = add('aws_lambda_function.worker_' + i, {function_name:'worker-' + i});
    link(fn, 'dead_letter_config.target_arn', queues[i % count], 'arn');
  }
  return [width + ' 個の Lambda が失敗時に ' + count + ' 本の SQS を共有',
    'worker_0 と同じキューに失敗イベントを送る関数はどれか'];
}

function routes({scope}, width, count) {
  const {add, link, region} = scope();
  const vpc = add('aws_vpc.network', {id:'vpc-main'});
  const tables = range(count).map(i => {
    const table = add('aws_route_table.routes_' + i, {id:'rtb-' + i});
    link(table, 'vpc_id', vpc);
    return table;
  });
  for (const i of range(width)) {
    const subnet = add('aws_subnet.zone_' + i, {id:'subnet-' + i, availability_zone:region + 'abc'[i % 3]});
    const assignment = add('aws_route_table_association.bind_' + i);
    link(subnet, 'vpc_id', vpc);
    link(assignment, 'subnet_id', subnet);
    link(assignment, 'route_table_id', tables[i % count]);
  }
  return ['3 AZ の ' + width + ' サブネットに経路表 ' + count + ' 個を割り当て',
    'zone_0 と zone_3 は同じ AZ だが、同じ経路表を使うか'];
}

function fanout({scope}, width, count) {
  const {add, link} = scope();
  const topics = range(count).map(i => add('aws_sns_topic.events_' + i, {arn:'topic-' + i}));
  for (const i of range(width)) {
    const queue = add('aws_sqs_queue.inbox_' + i, {arn:'queue-' + i});
    const inputs = i === 0 ? topics : [topics[i % count]];
    for (const [j, topic] of inputs.entries()) {
      const sub = add('aws_sns_topic_subscription.sub_' + i + '_' + j, {protocol:'sqs'});
      link(sub, 'topic_arn', topic, 'arn');
      link(sub, 'endpoint', queue, 'arn');
    }
  }
  return [count + ' トピックから共通・個別の計 ' + width + ' キューに配信',
    'inbox_0 と inbox_1 の配信元はそれぞれどれか'];
}

function boundaries({scope}, width, count) {
  for (const [index, region] of regions.slice(0, 2).entries()) {
    const modules = [index ? 'replica' : 'primary'];
    if (index) modules.push(...range(count - 1).map(i => 'tier_' + i));
    const {add, link} = scope(region, modules);
    const vpc = add('aws_vpc.network', {id:'vpc-' + index});
    const subnet = add('aws_subnet.private', {id:'subnet-' + index, availability_zone:region + 'a'});
    link(subnet, 'vpc_id', vpc);
    for (const i of range(index ? count : width)) {
      const instance = add('aws_instance.web_' + i, {tags:{Name:'web-' + i}});
      link(instance, 'subnet_id', subnet);
    }
  }
  return ['2 リージョンの同名サブネットに EC2 を ' + width + ' 台と ' + count + ' 台配置（複製側は ' + count + ' 階層）',
    'replica の web_0 が属するサブネットと VPC はどれか'];
}

function catalog() {
  const entries = [];
  for (const [family, build] of Object.entries({alb:services, lambda:workers, az:routes, sns:fanout, module:boundaries})) {
    for (const width of [5, 6, 7, 8, 9]) {
      for (const count of [1, 2, 3, 4]) {
        entries.push({id:[family, width, count].join('-'), build, width, count});
      }
    }
  }
  return entries;
}

function validateInput({plan, expected}) {
  const values = new Map(plan.resource_changes.map(r => [r.address, r.change.after]));
  const inputs = new Map();
  function visit(mod, prefix) {
    for (const resource of mod.resources) {
      const source = prefix + resource.address;
      if (inputs.has(source) || !values.has(source)) throw Error('Invalid resource: ' + source);
      inputs.set(source, {prefix, expressions:resource.expressions});
    }
    for (const [name, call] of Object.entries(mod.module_calls ?? {}))
      visit(call.module, prefix + 'module.' + name + '.');
  }
  visit(plan.configuration.root_module, '');
  if (inputs.size !== values.size || values.size !== plan.resource_changes.length || !expected.length)
    throw Error('Missing or duplicate resources or missing expectations');
  const pending = new Map(expected.map(e => [e.source + ':' + e.field, e]));
  function inspect(source, prefix, expressions, after, path) {
    for (const [name, value] of Object.entries(expressions)) {
      const field = path + name;
      if (Array.isArray(value)) {
        if (value.length !== 1) throw Error('Unexpected block: ' + field);
        inspect(source, prefix, value[0], after?.[name]?.[0], field + '.');
        continue;
      }
      const key = source + ':' + field;
      const relation = pending.get(key);
      const target = values.get(relation?.target)?.[relation?.attribute];
      if (target == null || after?.[name] !== target || value.references?.length !== 1 ||
          prefix + value.references[0] !== relation.target + '.' + relation.attribute)
        throw Error('Invalid reference: ' + key);
      pending.delete(key);
    }
  }
  for (const [source, {prefix, expressions}] of inputs) inspect(source, prefix, expressions, values.get(source), '');
  if (pending.size) throw Error('Missing relation: ' + pending.keys().next().value);
}

function generate({id, width, count, build}) {
  const input = fixture();
  const [description, question] = build(input, width, count);
  validateInput(input);
  const json = JSON.stringify(input.plan, null, 2) + '\n';
  const sha256 = createHash('sha256').update(json).digest('hex');
  return {json, metadata:{id, description, question, expected:input.expected, sha256}};
}

function select(entries, id) {
  if (new Set(entries.map(e => e.id)).size !== entries.length) throw Error('Duplicate case ID');
  const selected = entries.filter(entry => id === undefined || id === entry.id);
  if (!selected.length) throw Error('Unknown case ID: ' + id);
  return selected;
}

const write = (file, data) => fs.writeFileSync(file, JSON.stringify(data, null, 2) + '\n');
const execute = (binary, args) => execFileSync(binary, args, {encoding:'utf8', timeout:120000, stdio:['ignore','pipe','pipe']});

function render(binary, output, id, diagnostics = false) {
  const entries = select(catalog(), id);
  fs.mkdirSync(output, {recursive:true});
  return entries.map(entry => {
    let stage = 'input';
    const dir = path.join(output, entry.id);
    let metadata = {id:entry.id};
    try {
      const input = generate(entry);
      metadata = input.metadata;
      fs.mkdirSync(dir);
      const file = path.join(dir, 'plan.json');
      fs.writeFileSync(file, input.json);
      write(path.join(dir, 'case.json'), metadata);
      stage = 'render';
      const args = [file, '-o', path.join(dir, 'diagram.svg')];
      if (diagnostics) args.push('--layout-diagnostics-json', path.join(dir, 'layout.json'));
      execute(binary, args);
      if (!fs.statSync(args[2]).size) throw Error('Empty SVG');
      return metadata;
    } catch (error) {
      return {...metadata, stage, error:error.message};
    }
  });
}

function finish(output, cases, start, version) {
  const failed = cases.filter(c => c.stage).map(c => c.id);
  const summary = {version, total:cases.length, succeeded:cases.length - failed.length, failed,
    elapsedSeconds:(Date.now() - start) / 1000};
  write(path.join(output, 'summary.json'), {...summary, cases});
  console.log(JSON.stringify(summary));
  if (failed.length) process.exitCode = 1;
}

async function run(inspect) {
  const [binary, output, id, ...extra] = process.argv.slice(2);
  if (!binary || !output || extra.length) throw Error('Expected BINARY NEW_OUTPUT [ID]');
  const start = Date.now();
  const version = execute(binary, ['--version']).trim();
  if (fs.existsSync(output)) throw Error('Use a new output directory: ' + output);
  const cases = render(binary, output, id, Boolean(inspect));
  if (inspect) await inspect(output, cases, version);
  finish(output, cases, start, version);
}

if (require.main === module) run().catch(error => { console.error(error.message); process.exitCode = 2; });
module.exports = {catalog, select, generate, validateInput, run};
