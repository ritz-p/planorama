const hex = s => Buffer.from(s).toString('hex');
const key = ({state, id}) => JSON.stringify([state, id]);
function resourceKey({state, address, deposed}) {
  return key({state, id:'terraform:' + hex(address) + (deposed == null ? '-current' : '-deposed-' + hex(deposed))});
}

function clip([x,y], [u,v], box) {
  const horizontal = y === v;
  const [at, lo, hi, a, b, min, max] = horizontal
    ? [y, box.y, box.y + box.height, x, u, box.x, box.x + box.width]
    : [x, box.x, box.x + box.width, y, v, box.y, box.y + box.height];
  if (at <= lo || at >= hi) return;
  const start = Math.max(min, Math.min(a,b));
  const end = Math.min(max, Math.max(a,b));
  if (start >= end) return;
  return (a < b ? [start,end] : [end,start]).map(p => horizontal ? [p,at] : [at,p]);
}

function occlusions({resource_geometry:geometry, states, edges}) {
  const frames = new Map();
  const findings = [];
  const unavailable = [];
  const nonSpatial = [];
  if (geometry?.schema_version !== 1 || !Array.isArray(geometry.records))
    return {count:null, unavailable:['missing or unsupported resource geometry'], findings};
  if (geometry.records.length !== states.reduce((sum,s) => sum + s.resources, 0))
    unavailable.push('incomplete resource inventory');
  for (const record of geometry.records) {
    const {bounds, identity, representation, scopes} = record;
    if (['logical','lowered'].includes(representation)) {
      nonSpatial.push({identity, representation, reason:record.unavailable_reason});
      continue;
    }
    if (!['spatial','embedded'].includes(representation) || !Array.isArray(scopes) ||
        !identity?.address || ![bounds?.x,bounds?.y,bounds?.width,bounds?.height].every(Number.isFinite) ||
        bounds.width <= 0 || bounds.height <= 0 || frames.has(resourceKey(identity))) {
      unavailable.push({identity, reason:record.unavailable_reason || 'invalid or duplicate frame'});
      continue;
    }
    frames.set(resourceKey(identity), record);
  }
  for (const {id, identity, polyline} of edges) {
    const terminals = [identity.source, identity.target].map(endpoint => endpoint && frames.get(key(endpoint)));
    if (terminals.some(t => !t) || polyline.some(([x,y],i) => i && polyline[i-1][0] !== x && polyline[i-1][1] !== y)) {
      unavailable.push({id, reason:'unknown endpoint or non-orthogonal path'});
      continue;
    }
    const excluded = new Set(terminals.map(t => resourceKey(t.identity)));
    for (const terminal of terminals) {
      for (const scope of terminal.scopes) {
        const parent = scope.identity?.resource;
        if (parent?.address) excluded.add(resourceKey(parent));
      }
    }
    for (const [name, frame] of frames) {
      if (excluded.has(name)) continue;
      for (let i = 1; i < polyline.length; i++) {
        const interval = clip(polyline[i-1], polyline[i], frame.bounds);
        if (interval) findings.push({id, source:terminals[0].identity, target:terminals[1].identity,
          blocker:frame.identity, bounds:frame.bounds, segment:i-1, interval});
      }
    }
  }
  return {count:unavailable.length ? null : new Set(findings.map(f => f.id)).size, nonSpatial, unavailable, findings};
}

module.exports = {occlusions};
