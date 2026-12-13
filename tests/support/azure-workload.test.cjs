const test = require('node:test');
const assert = require('node:assert/strict');
const example = require('../../examples/azurerm/workload-identity.json');
const {render, edges} = require('./azure-diagrams.cjs');

const deployment = 'kubernetes_deployment_v1.reader';
const account = 'kubernetes_service_account_v1.reader';
const cluster = 'azurerm_kubernetes_cluster.apps';
const credential = 'azurerm_federated_identity_credential.reports';
const identity = 'azurerm_user_assigned_identity.reader';
const assignment = 'azurerm_role_assignment.blob_reader';
const storage = 'azurerm_storage_account.archive';
const federation = 'association ' + account + ' ' + credential;
const role = 'connection ' + identity + ' ' + assignment;
const expected = [
  federation, role, 'association ' + deployment + ' ' + account,
  'association ' + cluster + ' ' + credential, 'containment ' + identity + ' ' + credential,
  'connection ' + storage + ' ' + assignment,
].sort();
const change = (p, address) => p.resource_changes.find(r => r.address === address).change;

test('AKS workload identity connects the service account to the storage role', () => {
  for (const format of ['svg', 'html']) {
    const diagram = render(example, format);
    assert.deepEqual(edges(diagram), expected);
    assert.ok(diagram.includes('Storage Blob Data Reader'));
    for (const r of example.resource_changes) assert.ok(diagram.includes(r.address));
  }
});

test('AKS federation requires matching scope, opt-in, client and token claims', () => {
  for (const [reason, alter] of Object.entries({
    issuer(p) { change(p, credential).after.issuer += 'other'; },
    subject(p) { change(p, credential).after.subject = 'system:serviceaccount:other:reader'; },
    audience(p) { change(p, credential).after.audience = ['other']; },
    label(p) { delete change(p, deployment).after.spec[0].template[0].metadata[0].labels; },
    client(p) { change(p, account).after.metadata[0].annotations['azure.workload.identity/client-id'] = change(p, identity).after.principal_id; },
    namespace(p) { change(p, deployment).after.metadata[0].namespace = 'other'; },
    unknown(p) { change(p, identity).after_unknown = {client_id:true}; },
    sensitive(p) { change(p, credential).after_sensitive = {subject:true}; },
    provider(p) { delete p.configuration.provider_config.kubernetes.expressions.host; },
    parent(p) { change(p, credential).after.user_assigned_identity_id += '-other'; },
    cluster(p) {
      const other = structuredClone(p.resource_changes.find(x => x.address === cluster));
      other.address = 'azurerm_kubernetes_cluster.other';
      other.name = 'other';
      other.change.after.oidc_issuer_url += 'other/';
      p.resource_changes.push(other);
      p.configuration.provider_config.kubernetes.expressions.host.references = [other.address + '.kube_config.0.host'];
    },
  })) {
    const plan = structuredClone(example);
    alter(plan);
    const links = edges(render(plan, 'svg'));
    assert.ok(!links.includes(federation), reason);
    assert.ok(links.includes(role), reason);
  }
});

test('AKS provider aliases isolate identical service accounts across clusters', () => {
  const plan = structuredClone(example);
  const host = {constant_value:'https://other.example.test'};
  plan.configuration.provider_config.peer = {full_name:plan.configuration.provider_config.kubernetes.full_name, alias:'peer', expressions:{host}};
  for (const address of [deployment, account, cluster]) {
    const other = structuredClone(plan.resource_changes.find(r => r.address === address));
    other.name = 'peer';
    other.address = other.type + '.peer';
    if (address === cluster) {
      other.change.after.fqdn = 'other.example.test';
      other.change.after.oidc_issuer_url += 'other/';
    }
    plan.resource_changes.push(other);
    plan.configuration.root_module.resources.push({address:other.address,type:other.type,mode:'managed',provider_config_key:address === cluster ? 'azurerm' : 'peer'});
  }
  const links = edges(render(plan,'html'));
  assert.ok(links.includes(federation));
  assert.ok(!links.includes('association kubernetes_service_account_v1.peer ' + credential));
  assert.ok(links.includes('association kubernetes_deployment_v1.peer kubernetes_service_account_v1.peer'));
});

test('Indexed AKS host references accept their declaration and reject sibling instances', () => {
  for (const key of ['[0]', '["east.prod"]']) {
    const plan = structuredClone(example);
    const address = cluster + key;
    plan.resource_changes.find(r => r.address === cluster).address = address;
    const host = plan.configuration.provider_config.kubernetes.expressions.host;
    host.references = [address + '.kube_config[0].host', address, cluster];
    assert.ok(edges(render(plan,'svg')).includes(federation), key);
    host.references.push(cluster + '[1]');
    assert.ok(!edges(render(plan,'svg')).includes(federation), key);
  }
});
