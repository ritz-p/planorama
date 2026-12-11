const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const { audit } = require('./check-azurerm-schema.cjs');

const root = path.resolve(__dirname, '..');
const fixture = path.join(root, 'tests/fixtures/azurerm');
const versions = ['4.81.0','5.16.0'];
const inventories = versions.map(v => require(path.join(fixture, v + '-types.json')));
const managed = new Set(inventories.flatMap(inventory => inventory.managed));
const lines = file => fs.readFileSync(file, 'utf8').trimEnd().split('\n');
const catalog = lines(path.join(root, 'src/provider/azurerm/resources.tsv')).slice(1).map(row => row.split('\t'));
const oracle = name => path.join(fixture,'contracts',name);
const containers = new Set(lines(oracle('containers.txt')));
const connectors = new Map(lines(oracle('connectors.tsv')).map(line => {
  const [name,...ends] = line.split('\t');
  return [name,ends.map(end => end.split(' '))];
}));
const templates = new Map(lines(oracle('templates.tsv')).map(row => row.split('\t')));
const captured = new Set(require('../tests/fixtures/azemu/create.json').resource_changes.map(r => r.type));
const source = 'registry.terraform.io/hashicorp/azurerm';

const ownership = new Map();
for (const row of lines(oracle('ownership.tsv'))) {
  const [parent, field, attribute, children] = row.split('\t');
  for (const child of children.split(' ')) {
    assert.ok(managed.has('azurerm_' + child) && containers.has(parent), row);
    const expected = ownership.get(child) ?? [];
    expected.push({parent, field, attribute});
    ownership.set(child, expected);
  }
}

function idFor(type,index) {
  const sub = '00000000-0000-0000-0000-' + String(index+1).padStart(12,'0');
  if (type === 'subscription') return '/subscriptions/'+sub;
  assert.ok(templates.has(type),'missing test ARM ID for '+type);
  return templates.get(type).replace(/^\/subscriptions\/[^/]+/i, '/subscriptions/'+sub);
}

function scenario(name, owner) {
  const resources = [], links = [], config = [];
  function add(type, local, values) {
    const address = 'azurerm_'+type+'.'+local;
    resources.push({address, type:'azurerm_'+type, mode:'managed', provider_name:source, change:{actions:['create'],after:values}});
    const binding = {address,type:'azurerm_'+type,mode:'managed',provider_config_key:'az',expressions:{}};
    config.push(binding);
    return address;
  }
  const values = {};
  const address = add(name, 'sample', values);
  if (owner) {
    const parent = add(owner.parent, 'owner', {});
    config[0].expressions[owner.field] = {references: [parent + '.' + owner.attribute]};
    resources[0].change.after_unknown = {id: true, [owner.field]: true};
    resources[1].change.after_unknown = {[owner.attribute]: true};
    links.push([parent, address, 'containment']);
  } else if (containers.has(name)) {
    values.id = idFor(name,1);
    const child = name === 'subscription' ? add('resource_group','child',{id:values.id+'/resourceGroups/lab'}) :
      name === 'management_group' ? add('management_group','child',{parent_management_group_id:values.id}) :
      add('management_lock','child',{id:values.id+'/providers/Microsoft.Authorization/locks/demo'});
    links.push([address,child,'containment']);
  }
  if (!owner && connectors.has(name)) {
    for (const [i,[field,type,kind]] of connectors.get(name).entries()) {
      const id = idFor(type,i);
      const v = {id,name:'endpoint'+i};
      const target = add(type,'endpoint'+i,v);
      if (field.endsWith('_name')) {
        values[field]=v.name;
        config[0].expressions[field]={references:[target+'.name',target]};
      } else if (type==='application_gateway' && field==='backend_address_pool_id') {
        v.backend_address_pool=[{name:'pool'}];
        values[field]=id+'/backendAddressPools/pool';
      } else {
        values[field]=field.endsWith('_ids')?[id]:id;
      }
      links.push(kind==='directed'?[address,target,'association']:[target,address,kind]);
    }
  }
  return {address,links,plan:{format_version:'1.2',resource_changes:resources,configuration:{provider_config:{az:{full_name:source}},root_module:{resources:config}}}};
}

const identity = address => 'resource-'+Buffer.from(address).toString('hex')+'-current';
function checkDrawing(svg, {address, links, plan}) {
  const tags = svg.match(/<(?:g|path|rect)\b[^>]*>/g) ?? [];
  const addresses = plan?.resource_changes.map(resource => resource.address) ?? [address];
  for (const resource of addresses) {
    const cards = tags.filter(tag => tag.includes('data-terraform-address="' + resource + '"'));
    assert.equal(cards.length, 1, resource + ' card count');
    const card = cards[0];
    const start = svg.indexOf(card);
    const end = svg.indexOf('</g>', start);
    assert.ok(svg.slice(start, end).includes('data-service-badge="true"'), resource + ' service label');
    assert.ok(!card.includes('data-placement="logical"'), resource + ' spatial card');
  }
  for (const [from, to, kind] of links) {
    const matches = tags.filter(tag =>
      tag.includes('data-edge-kind="' + kind + '"') &&
      tag.includes('data-source="' + identity(from) + '"') &&
      tag.includes('data-target="' + identity(to) + '"'));
    const label = kind + ' ' + from + ' → ' + to;
    assert.ok(matches.length, address + ' missing ' + label);
    assert.equal(matches.length, 1, address + ' duplicate ' + label);
    if (kind === 'containment') {
      const duplicateConnection = tags.some(tag => tag.includes('data-edge-kind="connection"') &&
        tag.includes('data-source="' + identity(from) + '"') &&
        tag.includes('data-target="' + identity(to) + '"'));
      assert.ok(!duplicateConnection, address + ' unexpected connection alongside ' + label);
      assert.ok(tags.some(tag => tag.includes('data-container="' + identity(from) + '"')), address + ' visible parent');
    } else if (kind === 'association' || kind === 'connection') {
      const direction = kind === 'association' ? 'directed' : 'undirected';
      assert.ok(matches[0].includes('data-directionality="' + direction + '"'), address + ' direction');
    }
  }
}

function run(binary,prefix) {
  const errors=audit(catalog,managed);
  assert.deepEqual(errors,[]);
  const report=[];
  const failures=[];
  for (const [type,service,owner,,shape,,status] of catalog) {
    if (!type.startsWith(prefix)) continue;
    try {
      const name=type.slice(8);
      const expected=containers.has(name)?'container':connectors.has(name)?'connection':'individual';
      assert.equal(shape,expected,type+' class');
      assert.equal(status,'implemented',type+' implementation');
      const test=scenario(name);
      const owners = ownership.get(name) ?? [];
      for (const sample of [test, ...owners.map(owner => scenario(name, owner))]) {
        for (const format of ['svg', 'html']) {
          const result = spawnSync(binary, ['-', '-o', '-', '--format', format], {
            input: JSON.stringify(sample.plan), encoding: 'utf8', maxBuffer: 8 * 1024 * 1024
          });
          if (result.error) throw result.error;
          assert.equal(result.status, 0, type + ' ' + format + ' ' + result.stderr);
          const start = result.stdout.indexOf('<svg ');
          const end = result.stdout.indexOf('</svg>', start);
          assert.ok(start >= 0 && end > start, type + ' embedded SVG');
          checkDrawing(result.stdout.slice(start, end + 6), sample);
        }
      }
      report.push([type,service,owner,versions.filter((_,i)=>inventories[i].managed.includes(type)).join(','),shape,status,'SVG+HTML',captured.has(type)?'create/refreshed/update/destroy':'none',owners.length?'create-time ownership checked':test.links.length?'endpoints checked':'card checked'].join('\t'));
    } catch(error) {failures.push(type+': '+error.message);}
  }
  if (failures.length) throw Error(failures.join('\n'));
  assert.ok(report.length,'no matching AzureRM types for '+prefix);
  const directory=path.join(root,'output/resource-support');
  fs.mkdirSync(directory,{recursive:true});
  fs.writeFileSync(path.join(directory,'azurerm.tsv'),'type\tservice\tissue\tschemas\tclass\timplementation\tsynthetic\tazemu\tcontract\n'+report.join('\n')+'\n');
  console.log(report.length+' AzureRM types verified; output/resource-support/azurerm.tsv');
}
if(require.main===module) run(process.argv[2],process.argv[3]??'azurerm_');
module.exports={scenario,checkDrawing};
