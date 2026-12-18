const rules = {
  database: ['critical', 'Database deletion, including replacement'],
  replacement: ['medium', 'Resource replacement'],
  acl: ['high', 'Public S3 ACL requested'],
  block: ['high', 'S3 public access protection disabled or removed'],
  ingress: ['high', 'New or changed world-wide ingress'],
  wildcard: ['high', 'New or changed IAM Allow with a wildcard action'],
  unknown: ['unknown', 'Missing, unknown, sensitive or unsupported change data'],
};

const databases = new Set(['aws_db_instance','aws_rds_cluster','aws_rds_cluster_instance','aws_docdb_cluster',
  'aws_neptune_cluster','aws_dynamodb_table','google_sql_database_instance','azurerm_mssql_database']);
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

function wildcard({policy}) {
  let document;
  try { document = typeof policy === 'string' ? JSON.parse(policy) : policy; }
  catch { return null; }
  const statements = [document?.Statement].flat();
  const matches = [];
  for (const statement of statements) {
    if (statement?.Effect === 'Deny') continue;
    if (statement?.Effect !== 'Allow') return null;
    const actions = [statement.Action].flat();
    if (!actions.every(action => typeof action === 'string')) return null;
    if (actions.some(action => /[*?]/.test(action))) matches.push(JSON.stringify(statement));
  }
  return matches;
}

function acl(bucket) {
  return ['public-read','public-read-write'].includes(bucket.acl) ? [bucket.acl] : [];
}

const checks = new Map([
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
  if (actions.includes('delete') && databases.has(row.type)) add('database');
  const block = ['aws_s3_bucket_public_access_block','aws_s3_account_public_access_block'].includes(row.type);
  if (!block && (operation === 'delete' || !checks.has(row.type))) return;
  const [rule, fields, extract] = block ? ['block',blocks] : checks.get(row.type);
  const {before,after} = change;
  const compare = operation === 'update' || operation === 'delete';
  const hidden = mask => mask === true || fields.some(field => marked(mask?.[field]));
  if ((compare && (!before || hidden(change.before_sensitive))) ||
      (operation !== 'delete' && (!after || hidden(change.after_sensitive) || hidden(change.after_unknown)))) return add('unknown');
  if (block) {
    if (fields.some(field => operation === 'delete' ? before[field] === true :
      after[field] === false && (!compare || before[field] !== false))) add(rule);
    return;
  }
  const next = extract(after);
  if (next?.length === 0) return;
  const old = compare ? extract(before) : [];
  if (!old || !next) return add('unknown');
  if (next.some(item => !old.includes(item))) add(rule);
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

function analyze(plan) {
  const counts = Object.fromEntries(Object.keys(rules).map(key => [key,0]));
  const entries = [];
  const rows = plan?.resource_changes;
  if (!Array.isArray(rows)) counts.unknown++;
  else rows.forEach((row,index) => inspect(row, key => {
    counts[key]++;
    entries.push('| ' + index + ' | ' + rules[key][1] + ' |');
  }));
  const report = formatRisks(counts) + (entries.length
    ? '\n| resource_changes index (zero-based) | Review reason |\n|---:|---|\n' + entries.join('\n') + '\n' : '');
  return {counts,report};
}

module.exports = {analyze,formatRisks};
