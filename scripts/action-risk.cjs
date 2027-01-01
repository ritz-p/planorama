const rules = {
  database: ['critical', 'Database deletion, including replacement'],
  replacement: ['medium', 'Resource replacement'],
  acl: ['high', 'Public object storage access requested'],
  block: ['high', 'S3 public access protection disabled or removed'],
  ingress: ['high', 'New or changed world-wide ingress'],
  wildcard: ['high', 'New or changed IAM Allow with a wildcard action'],
  unknown: ['unknown', 'Missing, unknown, sensitive or unsupported change data'],
};

const databases = new Set(['aws_db_instance','aws_rds_cluster','aws_rds_cluster_instance','aws_docdb_cluster',
  'aws_neptune_cluster','aws_dynamodb_table','google_sql_database_instance','azurerm_mssql_database']);
const extraDatabases = new Set(['oci_database_autonomous_database','oci_database_database','oci_database_db_system',
  'digitalocean_database_cluster','digitalocean_database_db','mongodbatlas_cluster','mongodbatlas_advanced_cluster',
  'alicloud_db_instance','alicloud_db_database','vultr_database','linode_database_mysql_v2','linode_database_postgresql_v2',
  'snowflake_database']);

const providers = {aws:'hashicorp/aws',google:'hashicorp/google',azurerm:'hashicorp/azurerm',oci:'oracle/oci',
  digitalocean:'digitalocean/digitalocean',mongodbatlas:'mongodb/mongodbatlas',alicloud:'aliyun/alicloud',
  vultr:'vultr/vultr',linode:'linode/linode',snowflake:'snowflakedb/snowflake'};

function matchesProvider(row) {
  if (typeof row.type!=='string' || (row.mode && row.mode!=='managed')) return false;
  const key=row.type.split('_')[0];
  const expected=providers[key];
  const actual=row.provider_name?.replace?.(/^registry\.terraform\.io\//,'');
  if (!row.provider_name) return ['aws','google','azurerm'].includes(key);
  return actual===expected || (key==='google' && actual==='hashicorp/google-beta');
}

const thresholds = ['none','medium','high','critical'];
function exceeds(counts,threshold) {
  if (!thresholds.includes(threshold)) throw Error('Invalid fail-on');
  return threshold!=='none' && Object.entries(rules).some(([key,[severity]])=>
    counts[key]>0 && thresholds.indexOf(severity)>=thresholds.indexOf(threshold));
}

function world(cidr) {
  return cidr==='0.0.0.0/0' || cidr==='::/0';
}

function inbound(items,oci) {
  if (!Array.isArray(items)) return items==null ? [] : null;
  const rows=[];
  for (const rule of items) {
    if (!rule || typeof rule!=='object') return null;
    if (rule.action?.toLowerCase?.()==='deny' || rule.action?.toLowerCase?.()==='drop') continue;
    const addresses=oci ? [rule.source] : rule.source_addresses;
    if (!Array.isArray(addresses)) return null;
    for (const source of addresses.filter(world)) {
      rows.push(JSON.stringify([source,rule.protocol,rule.port_range,rule.tcp_options,rule.udp_options,rule.icmp_options]));
    }
  }
  return rows;
}

const blocks = ['block_public_acls','block_public_policy','ignore_public_acls','restrict_public_buckets'];

function marked(value) {
  return value === true || (value && typeof value === 'object' && Object.values(value).some(marked));
}

function ingress(rule) {
  if (!rule || typeof rule !== 'object') return null;
  const sources = [rule.cidr_ipv4,rule.cidr_ipv6,rule.cidr_blocks,rule.ipv6_cidr_blocks].flat();
  const family = ['0.0.0.0/0','::/0'].filter(cidr => sources.includes(cidr));
  return family.length ? [JSON.stringify([family,rule.ip_protocol ?? rule.protocol,rule.from_port,rule.to_port])] : [];
}

function inline(group) {
  if (!Array.isArray(group.ingress)) return group.ingress == null ? [] : null;
  const entries = group.ingress.map(ingress);
  return entries.includes(null) ? null : entries.flat();
}

function statementSignal(statement) {
  return JSON.stringify(statement, (_, value) => {
    if (!value || typeof value !== 'object' || Array.isArray(value)) return value;
    return Object.fromEntries(Object.keys(value).sort().map(key => [key, value[key]]));
  });
}

function wildcard({policy}, add) {
  let document;
  try { document = typeof policy === 'string' ? JSON.parse(policy) : policy; }
  catch { return null; }
  const statements = [document?.Statement].flat();
  const matches = [];
  for (const statement of statements) {
    if (statement?.Effect === 'Deny') continue;
    const actions = [statement?.Action].flat();
    if (statement?.Effect !== 'Allow' || !actions.every(action => typeof action === 'string')) {
      add('unknown');
      continue;
    }
    if (actions.some(action => /[*?]/.test(action))) matches.push(statementSignal(statement));
  }
  return matches;
}

function acl(bucket) {
  return ['public-read','public-read-write'].includes(bucket.acl) ? [bucket.acl] : [];
}

const checks = new Map([
  ['oci_core_security_list',['ingress',['ingress_security_rules'],v=>inbound(v.ingress_security_rules,true)]],
  ['digitalocean_firewall',['ingress',['inbound_rule'],v=>inbound(v.inbound_rule,false)]],
  ['mongodbatlas_project_ip_access_list',['ingress',['cidr_block'],v=>world(v.cidr_block)?[v.cidr_block]:[]]],
  ['oci_objectstorage_bucket',['acl',['access_type'],v=>['ObjectRead','ObjectReadWithoutList'].includes(v.access_type)?[v.access_type]:[]]],
  ['digitalocean_spaces_bucket',['acl',['acl'],acl]],
  ['aws_s3_bucket', ['acl',['acl'],acl]],
  ['aws_s3_bucket_acl', ['acl',['acl'],acl]],
  ['aws_security_group', ['ingress',['ingress'],inline]],
  ['aws_security_group_rule', ['ingress',['type','cidr_blocks','ipv6_cidr_blocks','protocol','from_port','to_port'],
    rule => rule.type === 'ingress' ? ingress(rule) : rule.type === 'egress' ? [] : null]],
  ['aws_vpc_security_group_ingress_rule', ['ingress',['cidr_ipv4','cidr_ipv6','ip_protocol','from_port','to_port'],ingress]],
  ...['aws_iam_policy','aws_iam_role_policy','aws_iam_user_policy','aws_iam_group_policy']
    .map(type => [type,['wildcard',['policy'],wildcard]]),
]);

function inspect(row, add) {
  const change = row?.change;
  const actions = change?.actions;
  if (!Array.isArray(actions)) return add('unknown');
  const operation = actions.length === 1 ? actions[0] : null;
  if (['no-op','read'].includes(operation)) return;
  const replacing = actions.length === 2 && actions.includes('create') && actions.includes('delete');
  if (!replacing && !['create','update','delete'].includes(operation)) return add('unknown');
  if (replacing) add('replacement');
  if (!row.type) return add('unknown');
  if (!matchesProvider(row)) return;
  if (actions.includes('delete') && (databases.has(row.type) || extraDatabases.has(row.type))) add('database');
  const block = ['aws_s3_bucket_public_access_block','aws_s3_account_public_access_block'].includes(row.type);
  if (!block && (operation === 'delete' || !checks.has(row.type))) return;
  const [rule, fields, extract] = block ? ['block',blocks] : checks.get(row.type);
  const {before,after} = change;
  const compare = operation === 'update' || operation === 'delete';
  const isHidden = (mask,key) => mask === true || marked(mask?.[key]);
  const oldMasks = [change.before_sensitive], newMasks = [change.after_sensitive,change.after_unknown];
  if ((compare && !before) || (operation !== 'delete' && !after)) return add('unknown');
  if (block) {
    for (const field of fields) {
      if ((compare && isHidden(change.before_sensitive,field)) ||
          (operation !== 'delete' && newMasks.some(mask => isHidden(mask,field)))) {
        add('unknown');
      } else if (operation === 'delete' ? before[field] === true :
          after[field] === false && (!compare || before[field] !== false)) add(rule,field);
    }
    return;
  }
  function visible(value,masks) {
    function redact(item,flags) {
      if (flags.includes(true)) {
        add('unknown');
        return undefined;
      }
      if (!flags.some(marked)) return item;
      add('unknown');
      if (Array.isArray(item)) return item.map((v,i)=>redact(v,flags.map(m=>m?.[i]))).filter(v=>v!==undefined);
      if (!item || typeof item!=='object') return undefined;
      return Object.fromEntries(Object.entries(item).map(([k,v])=>[k,redact(v,flags.map(m=>m?.[k]))]));
    }
    const record={};
    if (masks.includes(true)) { add('unknown'); return []; }
    for (const key of fields) record[key]=redact(value[key],masks.map(m=>m?.[key]));
    return extract(record, add);
  }
  const next = visible(after,newMasks);
  if (next?.length === 0) return;
  const old = compare ? visible(before,oldMasks) : [];
  if (!old || !next) return add('unknown');
  for (const item of next) if (!old.includes(item)) add(rule,item);
}

function formatRisks(counts) {
  const rows = Object.entries(rules).map(([key,[level,reason]]) => {
    const count = counts[key];
    if (!Number.isSafeInteger(count) || count < 0) throw Error('Invalid risk counts');
    return '| ' + level + ' | ' + reason + ' | ' + count + ' |';
  });
  return '\n### Risk review\n\nSelected rules only. Counts can overlap. Zero findings do not establish safety.\n\n' +
    '| Severity | Review reason | Count |\n|---|---|---:|\n' + rows.join('\n') + '\n';
}

function collect(plan) {
  const rows = plan?.resource_changes;
  if (!Array.isArray(rows)) return [{index:null,rule:'unknown',signals:new Set()}];
  return rows.flatMap((row,index) => {
    const found = new Map();
    inspect(row,(rule,signal=rule) => {
      if (!found.has(rule)) found.set(rule,new Set());
      found.get(rule).add(signal);
    });
    return [...found].map(([rule,signals]) => ({index,rule,signals,address:row?.address,
      identity:row?.address && JSON.stringify([row.address,row.deposed??null,row.type,row.provider_name??null,rule])}));
  });
}

function analyze(plan,{baseline,exclusions=[]}={}) {
  const previous = new Map();
  if (baseline !== undefined) {
    const planned=baseline?.planned_values;
    const validSnapshot=(planned && typeof planned==='object' && !Array.isArray(planned)) || Array.isArray(baseline?.resource_drift);
    if (!Array.isArray(baseline?.resource_changes) && !(baseline?.resource_changes==null && validSnapshot)) {
      throw Error('Missing baseline resource changes');
    }
    for (const f of collect(baseline)) if (f.identity) previous.set(f.identity,f.signals);
  }
  const counts = Object.fromEntries(Object.keys(rules).map(key => [key,0]));
  const introduced = {...counts};
  const entries = [], findings=[];
  let excluded=0;
  for (const f of collect(plan)) {
    const {rule,index}=f;
    if (exclusions.some(x=>(!x.rule || x.rule===rule) && (!x.address || x.address===f.address))) {
      excluded++;
      continue;
    }
    const old = previous.get(f.identity);
    const fresh = !old || [...f.signals].some(item=>!old.has(item));
    if (fresh) introduced[rule]++;
    counts[rule]++;
    const status=baseline===undefined?'current':fresh?'new':'existing';
    const [severity,reason]=rules[rule];
    findings.push({index,rule,severity,reason,status});
    entries.push('| '+(index??'—')+' | '+reason+' | '+status+' |');
  }
  const delta = (baseline===undefined ? '' : '\nNew findings: '+findings.filter(f=>f.status==='new').length+
    ' · Existing: '+findings.filter(f=>f.status==='existing').length+'\n')+
    (exclusions.length ? '\nExcluded findings: '+excluded+'\n' : '');
  const report = formatRisks(counts) + delta + (entries.length
    ? '\n| resource_changes index (zero-based) | Review reason | Status |\n|---:|---|---|\n'+entries.join('\n')+'\n' : '');
  return {counts,introduced,report,findings,delta,excluded};
}

module.exports = {analyze,formatRisks,exceeds,thresholds,rules};
