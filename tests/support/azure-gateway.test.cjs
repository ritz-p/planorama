const test = require('node:test');
const assert = require('node:assert/strict');
const {render, edges} = require('./azure-diagrams.cjs');

const sub = '/subscriptions/00000000-0000-0000-0000-000000000001';
const network = sub + '/resourceGroups/demo/providers/Microsoft.Network/virtualNetworks/main/subnets/';
const resource = (address, after) => ({
  address, type:address.split('.')[0], mode:'managed', provider_name:'registry.terraform.io/hashicorp/azurerm',
  change:{actions:['create'], after}
});

test('Application Gateway matches each nested subnet expression to its own evaluated block', () => {
  const gateway = 'azurerm_application_gateway.front';
  const subnet = name => 'azurerm_subnet.' + name;
  const ref = name => ({subnet_id:{references:[subnet(name)+'.id']}});
  for (const scenario of ['known','unknown','masked','multiple']) {
    const blocks = [{subnet_id:network+'b'}];
    const expressions = [ref('a')];
    const owner = resource(gateway,{gateway_ip_configuration:blocks});
    if (scenario === 'unknown') {
      blocks[0] = {};
      owner.change.after_unknown = {gateway_ip_configuration:[{subnet_id:true}]};
    }
    if (scenario === 'masked') owner.change.after_sensitive = {gateway_ip_configuration:[{subnet_id:true}]};
    if (scenario === 'multiple') {
      blocks.push({subnet_id:network+'c'});
      expressions.push(ref('c'));
    }
    const changes = [...['a','b','c'].map(n=>resource(subnet(n),{id:network+n})),owner];
    const bindings = changes.map(({address,type,mode})=>({address,type,mode,expressions:address===gateway ? {gateway_ip_configuration:expressions} : {}}));
    const plan = {format_version:'1.2',resource_changes:changes,configuration:{root_module:{resources:bindings}}};
    const targets = {known:['b'],unknown:['a'],masked:[],multiple:['b','c']}[scenario];
    for (const format of ['svg','html']) {
      const actual = edges(render(plan,format)).filter(e=>e.startsWith('connection '));
      assert.deepEqual(actual,targets.map(n=>'connection '+subnet(n)+' '+gateway),scenario+' '+format);
    }
  }
});
