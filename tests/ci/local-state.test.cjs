const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const {execFileSync} = require('node:child_process');

test('local Terraform state preserves module moves and replacements', {skip:!process.env.STATE_TEST_BINARY}, t=>{
  const root=fs.mkdtempSync(path.join(os.tmpdir(),'planorama-local-'));
  t.after(()=>fs.rmSync(root,{recursive:true,force:true}));
  const run=(cmd,args)=>execFileSync(cmd,args,{cwd:root,encoding:'utf8',env:{
    PATH:process.env.PATH,HOME:root,TF_IN_AUTOMATION:'1',CHECKPOINT_DISABLE:'1'
  }});
  const tf=(...args)=>run(process.env.STATE_TERRAFORM || 'terraform',args);
  const diagram=file=>JSON.parse(run(path.resolve(process.env.STATE_TEST_BINARY),[file,'--format','json','-o','-']));
  const config=(name,move)=>fs.writeFileSync(path.join(root,'main.tf'),`
resource "terraform_data" "${name}" { input = "PRIVATE-TOKEN" }
module "app" {
  source = "./child"
  value = terraform_data.${name}.output
}
${move?'moved {\n from = terraform_data.source\n to = terraform_data.renamed\n}':''}
`);
  fs.mkdirSync(path.join(root,'child'));
  fs.writeFileSync(path.join(root,'child','main.tf'),`
variable "value" {}
resource "terraform_data" "consumer" {
  for_each = toset(["web","worker"])
  input = var.value
}
`);
  const consumer='module.app.terraform_data.consumer["web"]';
  function check(name){
    const raw=diagram('terraform.tfstate');
    fs.writeFileSync(path.join(root,'shown.json'),tf('show','-json','terraform.tfstate'));
    assert.deepEqual(raw,diagram('shown.json'));
    assert.equal(raw.resources.length,3);
    assert.ok(raw.resources.some(r=>r.address===consumer));
    assert.ok(raw.resources.some(r=>r.address==='terraform_data.'+name));
    assert.equal(raw.relationships.length,2);
    assert.ok(!JSON.stringify(raw).includes('PRIVATE-TOKEN'));
    return JSON.parse(fs.readFileSync(path.join(root,'shown.json'))).values.root_module;
  }
  config('source',false);
  tf('init','-input=false','-no-color');
  tf('apply','-auto-approve','-input=false','-no-color');
  const first=check('source');
  config('renamed',true);
  tf('apply','-auto-approve','-input=false','-no-color','-replace='+consumer);
  const next=check('renamed');
  assert.equal(first.resources[0].values.id,next.resources[0].values.id);
  const id=state=>state.child_modules[0].resources.find(r=>r.address===consumer).values.id;
  assert.notEqual(id(first),id(next));
});
