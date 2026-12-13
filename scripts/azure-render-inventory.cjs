const fs = require('node:fs');
const assert = require('node:assert/strict');
const {execFileSync} = require('node:child_process');

const listTypes = new Set(`advisor_recommendations app_configuration_keys automation_variables cosmosdb_restorable_database_accounts
data_factory_trigger_schedules extended_locations images ip_groups key_vault_certificates key_vault_secrets kubernetes_service_versions
managed_disks monitor_diagnostic_categories network_service_tags oracle_adbs_character_sets oracle_adbs_national_character_sets
oracle_autonomous_database_backups oracle_database_system_versions oracle_db_nodes oracle_db_servers oracle_db_system_shapes oracle_gi_versions
private_link_service_endpoint_connections public_ips public_maintenance_configurations resources role_assignments shared_image_versions storage_containers
storage_table_entities subscriptions system_center_virtual_machine_manager_inventory_items`.split(/\s+/));
function expectedLabel(provider, mode, name) {
  if (mode === 'managed' && provider === 'azuread') return name.replaceAll('_', ' ');
  if (provider === 'msgraph') {
    if (mode === 'data' && name === 'resource') return 'Graph read';
    return {resource:'Graph object', resource_action:'Graph action', resource_collection:'Graph collection membership', update_resource:'Graph update'}[name];
  }
  if (provider === 'azapi') {
    if (mode === 'managed') return {resource:'ARM resource',update_resource:'Partial update',resource_action:'Action',data_plane_resource:'Data plane resource'}[name];
    return {resource:'Read',resource_id:'Computed ID',client_config:'Context',resource_action:'Action',resource_list:'List',data_plane_resource:'Data plane read'}[name];
  }
  if (name === 'client_config') return 'Context';
  if (provider === 'azurerm') {
    if (['storage_account_sas','storage_account_blob_container_sas','eventhub_sas','function_app_host_keys'].includes(name)) return 'Computed value';
    return listTypes.has(name) ? 'List' : 'Read';
  }
  return ['application_published_app_ids','directory_roles','directory_role_templates','domains','groups','service_principals','users'].includes(name) ? 'List' : 'Read';
}
const cases = JSON.parse(fs.readFileSync('tests/fixtures/azure/render-cases.json'));
const catalog = fs.readFileSync('src/provider/azure/types.tsv','utf8').trimEnd().split('\n').slice(1);
const report = ['source\tmode\ttype\tversions\tschema\tdrawing\trelationship_scenarios\tcaptured'];
for (const row of catalog) {
  const [source,mode,type,versions,,,,,status] = row.split('\t');
  assert.equal(status,'implemented',type);
  const address = (mode === 'data' ? 'data.' : '') + type + '.subject';
  const provider = source.split('/')[1];
  const label = expectedLabel(provider,mode,type.slice(provider.length+1));
  const resource = {address,mode,type,provider_name:'registry.terraform.io/'+source,change:{actions:[mode==='data'?'read':'create'],after:{}}};
  const input = JSON.stringify({format_version:'1.2',resource_changes:[resource]});
  for (const format of ['svg','html']) {
    const content = execFileSync(process.argv[2],['-','-o','-','--format',format],{input,encoding:'utf8'});
    const svg = content.slice(content.indexOf('<svg '),content.indexOf('</svg>'));
    assert.ok(svg.includes('data-terraform-address="'+address+'"'),address+' '+format);
    assert.ok(svg.includes('<title>Azure resource: '+label+'</title>'),address+' '+label+' '+format);
    assert.ok(!svg.includes('data-edge-kind='),address+' invented relationship');
  }
  const relationship = cases.filter(c=>c.edges?.some(([,a,b])=>[a,b].some(x=>x.slice(0,x.lastIndexOf('.'))===address.slice(0,address.lastIndexOf('.'))))).map(c=>c.name);
  report.push([source,mode,type,versions,'verified','SVG+HTML',relationship.join('; ') || 'none','none'].join('\t'));
}
fs.mkdirSync('output/resource-support',{recursive:true});
fs.writeFileSync('output/resource-support/azure.tsv',report.join('\n')+'\n');
console.log(catalog.length+' Azure typed rendering contracts verified');
