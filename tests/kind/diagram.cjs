const fs = require('node:fs');
const assert = require('node:assert/strict');

function diagrams(name) {
  return ['svg', 'html'].map(format => {
    const text = fs.readFileSync(name + '.' + format, 'utf8');
    const addresses = new Map();
    for (const [, id, address] of text.matchAll(/<g id="(resource-[^"]+)"[^>]* data-terraform-address="([^"]+)"/g)) {
      addresses.set(id, address.replaceAll('&quot;', '"'));
    }
    const edges = [...text.matchAll(/<path [^>]*data-edge-kind="association"[^>]* data-source="([^"]+)" data-target="([^"]+)"/g)];
    function targets(address) {
      assert.ok([...addresses.values()].includes(address), format + ' missing ' + address);
      return edges.filter(([, from]) => addresses.get(from) === address).map(([, , to]) => addresses.get(to)).sort();
    }
    return {text, cards: [...addresses.values()].sort(), targets};
  });
}

module.exports = {diagrams};
