const assert = require('node:assert/strict');
const fs = require('node:fs');
const read = name => JSON.parse(fs.readFileSync(name + '.json'));
const declared = read('before').configuration.root_module.resources;
assert.ok(declared.every(resource => !/^kubernetes_(pod|replica_set)(?:_v1)?$/.test(resource.type)));
const children = read('children').items;
function controlledBy(child, parent) {
  return child.metadata.ownerReferences?.some(ref => ref.controller && ref.uid === parent.metadata.uid && ref.kind === parent.kind);
}
const deployment = read('deployment');
const replicas = children.filter(child => child.kind === 'ReplicaSet' && controlledBy(child, deployment));
assert.ok(replicas.length, 'expected a Deployment-owned ReplicaSet');
assert.ok(children.some(child => child.kind === 'Pod' && replicas.some(replica => controlledBy(child, replica))),
  'expected a Pod owned by the ReplicaSet');
