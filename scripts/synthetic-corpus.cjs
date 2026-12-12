'use strict';

const fs = require('node:fs');

function sample(index) {
  const names = Array.from({length:7}, (_,i) => 'terraform_data.n' + i);
  let edge = 0;
  const resource_changes = [], resources = [];
  for (const [i,address] of names.entries()) {
    const references = [];
    for (let j = 0; j < i; j++) {
      if (index & (1 << edge)) references.push(names[j] + '.output');
      edge++;
    }
    const item = {type:'terraform_data', address, mode:'managed', name:'n' + i};
    resource_changes.push({...item,provider_name:'terraform.io/builtin/terraform',
      change:{actions:['create'],before:null,after:{},after_unknown:{output:true}}});
    resources.push({...item,expressions:{input:{references}}});
  }
  return {id:'dag-'+index,plan:{format_version:'1.2',resource_changes,configuration:{root_module:{resources}}}};
}

function check(data, tier) {
  const count = {pr:75, main:500, nightly:3000, full:21130}[tier];
  if (!Number.isInteger(count) || data.version !== 1 || data.tier !== tier || data.rows.length !== count)
    throw new Error('Incomplete replay');
  for (const [index, row] of data.rows.entries()) {
    const edges = index.toString(2).split('1').length - 1;
    if (row.id !== 'dag-' + index || row.json.status !== 'ok' || row.svg.status !== 'ok' ||
        row.json.resources !== 7 || row.json.edges !== edges || row.svg.visible !== 7)
      throw new Error('Unexpected diagram for dag-' + index);
  }
  return 'Validated ' + count + ' synthetic cases in ' + data.ms + ' ms.';
}

if (require.main === module && process.argv[2] === 'check') {
  console.log(check(JSON.parse(fs.readFileSync(process.argv[3], 'utf8')), process.argv[4]));
} else if (require.main === module) {
  const count = Number(process.argv[2]);
  if (!Number.isInteger(count) || count < 1 || count > 21130) throw new Error('Expected 1 to 21130 cases');
  const fd = fs.openSync(process.argv[3], 'wx', 0o600);
  try {
    for (let i = 0; i < count; i++) fs.writeSync(fd,JSON.stringify(sample(i))+'\n');
  } finally {
    fs.closeSync(fd);
  }
}
module.exports = { sample, check };
