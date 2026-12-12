const fs = require('node:fs');
const path = require('node:path');
const root = path.resolve(__dirname, '..');
const snapshot = path.join(root,'tests/fixtures/google/types.json');
const catalog = path.join(root,'src/provider/google/resources.tsv');
const sources = ['registry.terraform.io/hashicorp/google','registry.terraform.io/hashicorp/google-beta'];
const header = 'source mode type service issue scope shape fields status verification'.split(' ');
const read = p => fs.readFileSync(p,'utf8');
const key = row => row.slice(0,3).join('\t');
const modes = {managed:'resource_schemas',data:'data_source_schemas'};

function extract(schema) {
  const types = {};
  for (const source of sources) {
    const provider = schema.provider_schemas[source];
    types[source] = {};
    for (const [mode,field] of Object.entries(modes)) {
      const names = Object.keys(provider[field]).sort();
      if (!names.length) throw Error('Empty inventory for ' + source + ' ' + mode);
      types[source][mode] = names;
    }
  }
  return types;
}

function keys(types) {
  return Object.entries(types).flatMap(([source,modes]) =>
    Object.entries(modes).flatMap(([mode,names]) => names.map(name => [source, mode, name])));
}

function owner(mode, name) {
  if (mode === 'data') return 1993;
  if (/(^|_)iam(_|$)|^(access_context|billing|cloud_identity|folder|identity|org_|organization|project|resource_manager|service_account|tags_)/.test(name)) return 1987;
  if (/^(compute_(region_|global_)?(address|backend|external|firewall|forwarding|health|http|https|interconnect|managed_ssl|network|packet|public|route|router|security|service_attachment|shared_vpc|ssl|subnetwork|target|url_map|vpn)|dns|edgenetwork|network|service_networking|vpc|cloud_domains|clouddomains)/.test(name)) return 1988;
  if (/^(app_engine|artifact|binary|cloud_run|cloudbuild|clouddeploy|cloudfunctions|compute|container|edgecontainer|gke|os_|sourcerepo|vmware|workstations)/.test(name)) return 1989;
  if (/^(alloydb|backup|bigtable|database|filestore|firestore|lustre|memcache|memorystore|netapp|oracle|parallelstore|redis|spanner|sql|storage)/.test(name)) return 1990;
  if (/^(biglake|bigquery|colab|composer|data|dialogflow|discovery|document|eventarc|gemini|healthcare|integration|looker|ml_|model|notebooks|pubsub|tpu|vertex|workbench|workflows)/.test(name)) return 1991;
  return 1992;
}

function fields(block,prefix='') {
  const result = [];
  for (const [name,attr] of Object.entries(block.attributes || {})) {
    if (attr.sensitive || !(attr.optional || attr.required)) continue;
    if (/^(project|project_id|org_id|folder|parent|location|region|zone|network|subnetwork|instance|cluster|dataset_id|database|topic|bucket|service_account|target|backend_service|group|key_ring|crypto_key|secret|source|destination|service|role|resource|.*_(id|link|network|topic|account|key|service))$/.test(name))
      result.push(prefix+name);
  }
  for (const [name,child] of Object.entries(block.block_types || {}))
    result.push(...fields(child.block,prefix+name+'.'));
  return result.sort();
}

const implemented = [1987,1988,1989,1990,1991,1992,1993];

function classify([source,mode,type], block) {
  const name = type.replace(/^google_/,'');
  const service = name.match(/^(?:access_context_manager|active_directory|api_gateway|app_engine|artifact_registry|assured_workloads|beyondcorp|binary_authorization|certificate_manager|cloud_[a-z0-9]+|data_[a-z0-9]+|deployment_manager|document_ai|identity_platform|network_[a-z0-9]+|org_policy|resource_manager|secret_manager|service_[a-z0-9]+|vertex_ai|[a-z0-9]+)/)[0];
  const props = fields(block);
  const scope = ['zone','region','location','project','project_id','folder','org_id','parent'].find(field => props.includes(field)) || 'unspecified';
  const readKind = name === 'iam_policy' ? 'read-policy'
    : /(^client_|_token$|_access_token$|_jwt$|_config$|_config_default$|_versions$|_key$)/.test(name) ? 'read-calculated'
    : /(_list$|_search$|s$)/.test(name) && !/(_address|_access|_status|_dns)$/.test(name) ? 'read-list' : 'read-object';
  const shape = mode === 'data' ? readKind
    : /^(folder|project|compute_network|compute_subnetwork|container_cluster|storage_bucket|sql_database_instance|spanner_instance|bigquery_dataset|kms_key_ring|kms_crypto_key|secret_manager_secret)$/.test(name) ? 'container'
    : /_iam_(binding|member|policy)$|_(attachment|association|binding|membership|peering)$/.test(name) ? 'connection' : 'individual';
  const issue=owner(mode,name);
  const active=implemented.includes(issue);
  const title=({iam:'IAM',kms:'Cloud KMS',compute:'Compute Engine',sql:'Cloud SQL',storage:'Cloud Storage',bigquery:'BigQuery',pubsub:'Pub/Sub',dns:'Cloud DNS',container:'GKE',cloud_run:'Cloud Run',vertex_ai:'Vertex AI',project:'Resource Manager',folder:'Resource Manager',secret_manager:'Secret Manager'})[service] ||
    service.split('_').map(word=>word[0].toUpperCase()+word.slice(1)).join(' ');
  return [source,mode,type,title,issue,scope,shape,props.join(',') || 'no-typed-reference',active?'implemented':'pending',active?'verified':'pending'];
}

function audit(types, rows) {
  const errors = [];
  const expected = new Set(keys(types).map(key));
  const seen = new Set();
  for (const row of rows) {
    const id = key(row);
    if (seen.has(id)) errors.push('duplicate '+id);
    seen.add(id);
    if (!expected.has(id)) errors.push('extra '+id);
    const [,mode,type,service,issue,scope,shape,fields,status,verification] = row;
    if (Number(issue) !== owner(mode,type.replace(/^google_/,''))) errors.push('unassigned '+id);
    if (row.length !== header.length || !service || !scope || !fields ||
        !['container','connection','individual','read-policy','read-calculated','read-list','read-object'].includes(shape) ||
        (mode === 'data') !== shape.startsWith('read-') ||
        !['pending','implemented'].includes(status) || !['pending','verified'].includes(verification))
      errors.push('unclassified '+id);
  }
  for (const id of expected) if (!seen.has(id)) errors.push('missing '+id);
  return errors;
}

function digests(schema) {
  const hash = require('node:crypto').createHash;
  const result = {};
  for (const row of keys(extract(schema))) {
    const [source,mode,type]=row;
    const entry=schema.provider_schemas[source][modes[mode]][type];
    result[key(row)]=hash('sha256').update(JSON.stringify(entry)).digest('hex');
  }
  return result;
}

function counts(types) {
  for (const mode of Object.keys(modes)) {
    const [stable,beta] = sources.map(source => new Set(types[source][mode]));
    const shared = [...stable].filter(name => beta.has(name)).length;
    console.log({mode, google:stable.size, beta:beta.size, shared, stableOnly:stable.size-shared,
      betaOnly:beta.size-shared, unique:new Set([...stable,...beta]).size});
  }
}

if (require.main === module) {
  const [action='check',file] = process.argv.slice(2);
  if (!['check','generate'].includes(action)) throw Error('Expected check [schema.json] or generate schema.json');
  const schema = file && JSON.parse(read(file));
  const signatures=path.join(root,'tests/fixtures/google/schema-digests.json');
  if (action === 'generate') {
    fs.writeFileSync(signatures,JSON.stringify(digests(schema),null,2)+'\n');
    const types = extract(schema);
    const rows = keys(types).map(([source,mode,type]) => classify([source,mode,type],
      schema.provider_schemas[source][modes[mode]][type].block));
    fs.writeFileSync(snapshot,JSON.stringify(types,null,2)+'\n');
    fs.writeFileSync(catalog,[header,...rows].map(row => row.join('\t')).join('\n')+'\n');
  }
  const types = JSON.parse(read(snapshot));
  const [columns,...rows] = read(catalog).trimEnd().split('\n').map(line => line.split('\t'));
  if (columns.join() !== header.join()) throw Error('Invalid catalog header');
  const errors = audit(types,rows);
  const hashes=JSON.parse(read(signatures));
  const actual=schema && digests(schema);
  for (const row of rows) {
    const id=key(row);
    if (row[8]!=='implemented' || row[9]!=='verified') errors.push('incomplete '+id+' #'+row[4]);
    if (!/^[a-f0-9]{64}$/.test(hashes[id])) errors.push('missing digest '+id);
    if (actual && actual[id]!==hashes[id]) errors.push('schema changed '+id+' #'+row[4]);
  }
  if (Object.keys(hashes).length!==rows.length) errors.push('digest inventory mismatch');
  if (schema) errors.push(...audit(extract(schema),rows));
  counts(types);
  if (errors.length) throw Error(errors.join('\n'));
  console.log(rows.length+' keys, '+rows.filter(r => r[8] === 'pending').length+' pending');
}
module.exports = {audit, classify, extract, sources};
