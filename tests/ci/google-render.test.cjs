const test = require('node:test');
const assert = require('node:assert/strict');
const {execFileSync} = require('node:child_process');
const binary=process.env.LAYOUT_QUALITY_BINARY;
const provider='registry.terraform.io/hashicorp/google';
function resource(type,name,after,provider_name=provider,mode='managed') {
  return {address:(mode==='data'?'data.':'')+type+'.'+name,type,name,mode,provider_name,
    change:{actions:[mode==='data'?'read':'create'],before:null,after,after_unknown:{},after_sensitive:{}}};
}
function render(resources,format='json',args=[]) {
  const config=resources.map(({address,type,name,mode,expressions={}})=>({address,type,name,mode,expressions}));
  const plan={format_version:'1.2',terraform_version:'1.12.2',resource_changes:resources,configuration:{root_module:{resources:config}}};
  const output=execFileSync(binary,['-','--format',format,'-o','-',...args],{input:JSON.stringify(plan),encoding:'utf8',maxBuffer:8*1024*1024});
  return format==='json'?JSON.parse(output):output;
}

test('Google links exact cross-provider IDs without guessing from partial or masked values',{skip:!binary},()=>{
  const id='projects/host/global/networks/main';
  const net=resource('google_compute_network','primary',{id,project:'host'});
  const other=resource('google_compute_network','other',{id:id.replace('host','other')});
  const subnet=resource('google_compute_subnetwork','consumer',{network:'https://compute.googleapis.com/compute/v1/'+id},provider+'-beta');
  const links=(...items)=>render(items).relationships.filter(r=>r.kind==='connection');
  assert.equal(links(net,other,subnet).length,1);
  for(const format of ['svg','html']) {
    assert.match(render([net,subnet],format),/data-edge-kind="connection"/);
    assert.ok(!render([net,subnet],format,['--anonymize']).includes(id));
  }
  assert.equal(links(net,subnet,resource(net.type,'duplicate',{id})).length,0);
  assert.equal(links({...net,provider_name:'registry.terraform.io/example/google'},subnet).length,0);
  for (const mask of ['after_unknown','after_sensitive']) {
    const masked=structuredClone(subnet);
    masked.change[mask].network=true;
    assert.equal(links(net,masked).length,0);
  }
  subnet.change.after.network='main';
  assert.equal(links(net,subnet).length,0);
  assert.match(render([net,subnet],'svg'),/incomplete or unavailable identifier/);
  const optional=resource('google_compute_forwarding_rule','optional',{network:null,subnetwork:null,backend_service:null});
  assert.doesNotMatch(render([optional],'svg'),/Unresolved Google reference|incomplete or unavailable identifier/);
  optional.change.after_unknown.network=true;
  assert.match(render([optional],'svg'),/incomplete or unavailable identifier/);
  const west=resource('google_compute_subnetwork','west',{id:'projects/host/regions/west/subnetworks/main',region:'west'});
  const east=resource('google_compute_subnetwork','east',{id:'projects/host/regions/east/subnetworks/main',region:'east'});
  const forwarding=resource('google_compute_forwarding_rule','app',{subnetwork:east.change.after.id});
  assert.equal(links(west,forwarding).length,0);
  assert.equal(links(west,east,forwarding).length,1);
  subnet.expressions={network:{references:[net.address+'.id']}};
  assert.equal(render([net,subnet]).relationships.filter(r=>r.kind==='dependency').length,1);
});

const fs = require('node:fs');
const types = fs.readFileSync('src/provider/google/resources.tsv','utf8').trimEnd().split('\n').slice(1).map(r=>r.split('\t'));

function verifyTypes(owner) {
  const rows = types.filter(r=>Number(r[4])===owner);
  assert.ok(rows.length>0);
  for (let index=0;index<rows.length;index+=12) {
    const group=rows.slice(index,index+12);
    const resources=group.map(([source,mode,type],i)=>resource(type,'item_'+i,{},source,mode));
    for (const format of ['svg','html']) {
      const output=render(resources,format);
      for (const [i,r] of resources.entries()) {
        assert.ok(output.includes(r.address),r.address);
        assert.ok(output.includes('data-service-full-name="'+group[i][3]+'"'),r.type);
      }
    }
  }
}

function contract(parentType,childType,field,relation) {
  const parent=resource(parentType,'source',{});
  const child=resource(childType,'consumer',{private_value:'SHOULD_NEVER_BE_VISIBLE'},provider+'-beta');
  child.change.after_sensitive={private_value:true};
  assert.equal(render([parent,child]).relationships.length,0);
  child.expressions={[field]:{references:[parent.address+'.id']}};
  const graph=render([parent,child]);
  assert.ok(graph.relationships.some(r=>r.kind===relation),JSON.stringify(graph.relationships));
  for (const format of ['svg','html']) {
    const out=render([parent,child],format);
    assert.ok(!out.includes('SHOULD_NEVER_BE_VISIBLE'));
    assert.ok(out.includes(parent.address) && out.includes(child.address));
  }
}

test('Google hierarchy and IAM types render with distinct service contracts',{skip:!binary},()=>{
  verifyTypes(1987);
  const source=resource('google_project','source',{});
  const account=resource('google_service_account','consumer',{});
  for(const [field,kind] of [['project_id','containment'],['labels["target_project"]','dependency']]){
    account.expressions={project:{references:[source.address+'.'+field]}};
    assert.deepEqual(render([source,account]).relationships.map(r=>r.kind),[kind]);
  }
  contract('google_folder','google_project','folder_id','containment');
  contract('google_service_account','google_project_iam_member','member','dependency');
});

test('Google VPC, load balancing and DNS types render with distinct service contracts',{skip:!binary},()=>{
  verifyTypes(1988);
  contract('google_compute_network','google_compute_subnetwork','network','dependency');
  contract('google_compute_target_http_proxy','google_compute_global_forwarding_rule','target','dependency');
  contract('google_dns_managed_zone','google_dns_record_set','managed_zone','dependency');
});

test('Google Compute Engine, GKE and runtime types render with distinct service contracts',{skip:!binary},()=>{
  verifyTypes(1989);
  contract('google_container_cluster','google_container_node_pool','cluster','containment');
  contract('google_compute_disk','google_compute_attached_disk','disk','dependency');
  contract('google_compute_network','google_compute_instance','network_interface.network','dependency');
});

test('Google Storage and databases types render with distinct service contracts',{skip:!binary},()=>{
  verifyTypes(1990);
  const vm=resource('google_compute_instance','vm',{});
  const disk=resource('google_compute_attached_disk','attachment',{});
  disk.expressions={instance:{references:[vm.address+'.id']}};
  for (const format of ['svg','html']) {
    const diagram=render([vm,disk],format);
    assert.doesNotMatch(diagram,/Database instance/);
  }
  contract('google_storage_bucket','google_storage_bucket_object','bucket','containment');
  contract('google_sql_database_instance','google_sql_database','instance','containment');
  contract('google_spanner_instance','google_spanner_database','instance','containment');
});

test('Google Analytics, messaging and AI types render with distinct service contracts',{skip:!binary},()=>{
  verifyTypes(1991);
  contract('google_bigquery_dataset','google_bigquery_table','dataset_id','containment');
  contract('google_pubsub_topic','google_pubsub_subscription','topic','dependency');
  contract('google_pubsub_topic','google_pubsub_subscription','dead_letter_policy.dead_letter_topic','dependency');
});

test('Google KMS, secrets and operations types render with distinct service contracts',{skip:!binary},()=>{
  verifyTypes(1992);
  contract('google_kms_key_ring','google_kms_crypto_key','key_ring','containment');
  contract('google_secret_manager_secret','google_secret_manager_secret_version','secret','containment');
  contract('google_monitoring_notification_channel','google_monitoring_alert_policy','notification_channels','dependency');
});

test('Google reads retain data mode and consumers without inferring same-name resources',{skip:!binary},()=>{
  verifyTypes(1993);
  const managed=resource('google_compute_network','main',{});
  const consumer=resource('google_compute_subnetwork','app',{});
  consumer.expressions={network:{references:[managed.address+'.id']}};
  const resources=[managed,consumer];
  const modulePlan={format_version:'1.2',terraform_version:'1.12.2',
    resource_changes:resources.map(r=>({...r,address:'module.data.'+r.address,module_address:'module.data'})),
    configuration:{root_module:{module_calls:{data:{module:{resources}}}}}};
  const moduleSvg=execFileSync(binary,['-','-o','-'],{input:JSON.stringify(modulePlan),encoding:'utf8'});
  assert.match(moduleSvg,/data-edge-kind="dependency"/);
  assert.doesNotMatch(moduleSvg,/Data result/);
  const net=resource('google_compute_network','main',{name:'internal'});
  const read=resource(net.type,'main',{name:'internal'},provider+'-beta','data');
  const subnet=resource('google_compute_subnetwork','app',{});
  subnet.expressions={network:{references:[read.address+'.id']}};
  const result=render([net,read,subnet]);
  assert.equal(result.relationships.length,1);
  assert.equal(result.relationships[0].from.id,'terraform:'+Buffer.from(read.address).toString('hex')+'-current');
  for (const format of ['svg','html']) {
    const output=render([net,read,subnet],format);
    assert.match(output,/data-mode="data"/);
    assert.match(output,/resource lookup/);
  }
});
