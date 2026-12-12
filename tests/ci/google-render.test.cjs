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
