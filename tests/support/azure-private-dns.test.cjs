const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {execFileSync} = require('node:child_process');
const {binary} = require('./azure-diagrams.cjs');

function inspect(svg) {
  const cards = new Map();
  for (const match of svg.matchAll(/<g id="(slot-\d+)"[^>]*><title>default · ([^<]+)<\/title><rect ([^>]+)\/>/g)) {
    const bounds = Object.fromEntries([...match[3].matchAll(/\b(x|y|width|height)="(\d+)"/g)].map(m => [m[1],m[2]]));
    cards.set(match[2], bounds);
  }
  const edges = [...svg.matchAll(/data-edge-kind="([^"]+)"[^>]*><title>default · (\S+) · [^<]+? · default · (\S+)<\/title>/g)]
    .map(([,kind,from,to]) => [kind,...(kind === 'connection' ? [from,to].sort() : [from,to])].join(' ')).sort();
  return {cards, edges};
}

test('Blob private DNS review adds only the app VNet link at shared positions', () => {
  const dir = 'examples/azurerm/private-dns';
  const temp = fs.mkdtempSync(path.join(os.tmpdir(),'planorama-blob-dns-'));
  try {
    const pair = path.join(temp,'pair');
    execFileSync(binary,['diff',path.join(dir,'before.json'),path.join(dir,'after.json'),'--svg-dir',pair]);
    function read(phase) {
      const file = phase + '.svg';
      const svg = fs.readFileSync(path.join(pair,file),'utf8');
      assert.equal(svg,fs.readFileSync(path.join(dir,file),'utf8'));
      return inspect(svg);
    }
    const before = read('before'), after = read('after');
    const link = 'azurerm_private_dns_zone_virtual_network_link.apps_blob';
    assert.equal(before.cards.size,7);
    assert.deepEqual([...after.cards.keys()].filter(x => !before.cards.has(x)),[link]);
    for (const [address, bounds] of before.cards) {
      assert.equal(Object.keys(bounds).length,4);
      assert.deepEqual(after.cards.get(address),bounds,address);
    }
    const common = [
      'association azapi_resource.blob_zone_group azurerm_private_dns_zone.blob',
      'association azurerm_private_endpoint.blob azurerm_storage_account.archive',
      'containment azurerm_private_endpoint.blob azapi_resource.blob_zone_group',
      'containment azurerm_virtual_network.services azurerm_subnet.endpoints',
      'connection azurerm_private_endpoint.blob azurerm_subnet.endpoints',
    ].sort();
    assert.deepEqual(before.edges,common);
    assert.deepEqual(after.edges,[...common,'connection azurerm_private_dns_zone.blob '+link,'connection '+link+' azurerm_virtual_network.apps'].sort());
  } finally {
    fs.rmSync(temp,{recursive:true,force:true});
  }
});
