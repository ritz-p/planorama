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
  for (const format of ['svg','html']) {
    for (const after of [{network:null},{}]) {
      optional.change.after=after;
      const diagram=render([optional],format);
      assert.match(diagram,/incomplete or unavailable identifier/);
      assert.equal(links(net,optional).length,0);
    }
    optional.change.after_unknown.network=false;
    assert.doesNotMatch(render([optional],format),/incomplete or unavailable identifier/);
    optional.change.after_unknown.network=true;
  }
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

const verified = new Set();
test('Google direct project references respect evaluated IDs and numbers',{skip:!binary},()=>{
  const source=resource('google_project','base',{project_id:'sample-alpha',number:'745892316123',id:'projects/sample-alpha'});
  const other=resource('google_project','other',{project_id:'sample-bravo'});
  const account=resource('google_service_account','unit',{project:'sample-bravo'},provider+'-beta');
  function check(child,field,kind){
    child.expressions={project:{references:[source.address+'.'+field,source.address]}};
    const {resources,relationships}=render([other,child,source]);
    const address=id=>resources.find(r=>r.identity.id===id).address;
    assert.deepEqual(relationships.map(r=>[address(r.from.id),r.kind,address(r.to.id)]),
      [[source.address,kind,child.address]],field+' → '+child.change.after.project);
  }
  for(const type of ['google_bigquery_dataset','google_cloud_run_v2_service','google_api_gateway_api']){
    check(resource(type,'item',{project:'sample-bravo'}),'project_id','dependency');
  }
  for(const [value,field,kind] of [
    ['sample-bravo','project_id','dependency'],['sample-alpha','project_id','containment'],
    ['projects/sample-alpha','id','containment'],['projects/sample-bravo','id','dependency'],
    ['745892316123','project_id','containment'],['projects/745892316123','number','containment'],
    ['745892316124','number','dependency'],['sample-alpha','number','containment']
  ]){
    account.change.after.project=value;
    check(account,field,kind);
  }
  source.change.after={number:745892316123};
  account.change.after.project='745892316124';
  check(account,'number','dependency');
  account.change.after.project='sample-bravo';
  check(account,'number','containment');
  source.change.after={id:'projects/sample-alpha'};
  check(account,'id','dependency');
  source.change.after={project_id:'sample-alpha'};
  for(const flag of ['after_unknown','after_sensitive']){
    for(const [entity,key] of [[source,'project_id'],[account,'project']]){
      entity.change[flag][key]=true;
      check(account,'project_id','containment');
      delete entity.change[flag][key];
    }
  }
  account.expressions={};
  assert.deepEqual(render([source,other,account]).relationships,[]);
});

test('Google ownership keeps conflicting project and cluster location references as dependencies',{skip:!binary},()=>{
  const project=resource('google_project','destination',{project_id:'b'});
  const dataset=resource('google_bigquery_dataset','source',{project:'a',dataset_id:'shared'});
  const local=resource('google_bigquery_dataset','local',{project:'b',dataset_id:'shared'});
  const table=resource('google_bigquery_table','table',{project:'b',dataset_id:'shared'},provider+'-beta');
  table.expressions={dataset_id:{references:[dataset.address+'.dataset_id']},project:{references:[project.address+'.project_id']}};
  const parents=(child,...sources)=>{
    const {resources,relationships}=render([...sources,child]);
    const address=id=>resources.find(r=>r.identity.id===id).address;
    return relationships.filter(r=>address(r.to.id)===child.address).map(r=>[address(r.from.id),r.kind]).sort();
  };
  assert.deepEqual(parents(table,dataset,local,project),[[dataset.address,'dependency'],[project.address,'containment']]);
  for(const mask of ['after_sensitive','after_unknown']){
    dataset.change[mask].project=true;
    assert.deepEqual(parents(table,dataset),[[dataset.address,'containment']]);
    delete dataset.change[mask].project;
  }
  dataset.change.after.project='b';
  assert.deepEqual(parents(table,dataset),[[dataset.address,'containment']]);
  dataset.change.after.dataset_id='other';
  assert.deepEqual(parents(table,dataset),[[dataset.address,'dependency']]);
  const cluster=resource('google_container_cluster','cluster',{project:'b',location:'west',name:'one'});
  const pool=resource('google_container_node_pool','pool',{project:'b',location:'east',cluster:'one'});
  pool.expressions={cluster:{references:[cluster.address+'.name']}};
  assert.deepEqual(parents(pool,cluster),[[cluster.address,'dependency']]);
  pool.change.after.location='west';
  assert.deepEqual(parents(pool,cluster),[[cluster.address,'containment']]);
});

function verifyTypes(owner) {
  const rows = types.filter(r=>Number(r[4])===owner);
  assert.ok(rows.length>0);
  for (let index=0;index<rows.length;index+=12) {
    const group=rows.slice(index,index+12);
    const resources=group.map(([source,mode,type],i)=>resource(type,'item_'+i,{},source,mode));
    for (const format of ['svg','html']) {
      const output=render(resources,format);
      const safe=render(resources,format,['--anonymize']);
      const cards=output.split('data-terraform-address="').slice(1);
      assert.equal(cards.length,resources.length);
      for (const [i,r] of resources.entries()) {
        const card=cards.find(c=>c.startsWith(r.address+'"'));
        assert.ok(card,r.address);
        assert.ok(card.includes('data-service-full-name="'+group[i][3]+'"'),r.type);
        const idTag='resource-'+Buffer.from(r.address).toString('hex')+'-current';
        const frame=output.split('data-container="'+idTag+'"')[1]?.split('</g>')[0];
        if(group[i][6]==='container') {
          assert.ok(frame?.includes('data-mode="'+r.mode+'"'),r.address);
          assert.ok(card.includes('data-presentation-header='),r.address);
        } else {
          assert.ok(card.includes('data-mode="'+r.mode+'"'),r.address);
          assert.equal(frame,undefined,r.address);
        }
        assert.ok(!safe.includes(r.address),r.address);
        const id=[r.provider_name,r.mode,r.type,format].join('/');
        assert.ok(!verified.has(id),'duplicate '+id);
        verified.add(id);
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
  const identity = item => 'terraform:'+Buffer.from(item.address).toString('hex')+'-current';
  const matches = graph.relationships.filter(r=>r.kind===relation);
  assert.deepEqual(matches.map(r=>[r.from.id,r.to.id]),[[identity(parent),identity(child)]],field);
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

test('Shared VPC keeps hosts, consumers, IAM and failed delivery distinct',{skip:!binary},()=>{
  const fixture='examples/google/shared.json';
  const run=(args,input)=>execFileSync(binary,[...(input?['-']:[fixture]),...args,'-o','-'],
    {encoding:'utf8',input,maxBuffer:16*1024*1024});
  const decode=object=>Buffer.from(object.id.split(':')[1].split('-')[0],'hex').toString();
  const graph=JSON.parse(run(['--format','json']));
  const pairs=graph.relationships.map(r=>[decode(r.from),decode(r.to),r.kind].join('/'));
  assert.equal(new Set(pairs).size,pairs.length);
  const expect=(a,b,kind='dependency')=>assert.ok(pairs.includes('google_'+a+'/google_'+b+'/'+kind),a+' -> '+b);
  expect('project.host','compute_subnetwork.apps','containment');
  expect('project.app','compute_instance.worker','containment');
  expect('compute_subnetwork.apps','compute_instance.worker');
  expect('service_account.worker','storage_bucket_iam_member.write');
  expect('storage_bucket.archive','storage_bucket_iam_member.write');
  expect('pubsub_topic.events','pubsub_subscription.work');
  expect('pubsub_topic.failed','pubsub_subscription.work');
  const chain=['compute_instance.worker','compute_instance_group.pool','compute_backend_service.api','compute_url_map.api','compute_target_http_proxy.api','compute_global_forwarding_rule.front'];
  for(let i=1;i<chain.length;i++) expect(chain[i-1],chain[i]);
  assert.ok(!pairs.some(p=>p.startsWith('google_compute_subnetwork.other/google_compute_instance.worker/')));
  assert.ok(!pairs.includes('google_project.host/google_compute_instance.worker/containment'));
  const plan=JSON.parse(fs.readFileSync(fixture));
  for(const format of ['svg','html']){
    const out=run(['--format',format]);
    for(const item of plan.resource_changes)assert.ok(out.includes(item.address),item.address);
    const safe=run(['--format',format,'--anonymize']);
    assert.ok(!safe.includes('demo-host') && !safe.includes('demo-app'));
    assert.ok(!safe.includes('google_compute_instance.worker'));
  }
});

test('Google rendering coverage exactly matches the pinned keys for both formats',{skip:!binary},()=>{
  const inventory = require('../fixtures/google/types.json');
  const wanted=new Set();
  for(const [source,modes] of Object.entries(inventory)) for(const [mode,names] of Object.entries(modes)) {
    for(const name of names) for(const format of ['svg','html']){
      const id=[source,mode,name,format].join('/');
      assert.ok(!wanted.has(id),'duplicate '+id);
      wanted.add(id);
    }
  }
  assert.deepEqual([...verified].sort(),[...wanted].sort());
});

test('Google representative service labels are independent of the generated inventory',{skip:!binary},()=>{
  for(const [type,source,service] of [
    ['google_api_gateway_api',provider+'-beta','Api Gateway'],
    ['google_kms_crypto_key',provider,'Cloud KMS'],
    ['google_cloud_run_v2_service',provider,'Cloud Run'],
    ['google_sql_database_instance',provider+'-beta','Cloud SQL'],
  ]) {
    for(const format of ['svg','html']) {
      const diagram=render([resource(type,'example',{},source)],format);
      assert.ok(diagram.includes('data-service-full-name="'+service+'"'),type+' '+format);
    }
  }
});
