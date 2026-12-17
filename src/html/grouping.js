function grouping({ byId }, index, { select, button }) {
  const dialog = byId('groups'), mode = byId('group-by'), list = byId('group-list');
  function category(r) {
    switch (mode.value) {
      case 'scope': return [r.scope?.account || r.cloudflare_scope?.account || 'Unknown account', r.scope?.global ? 'global' : r.scope?.region || 'Unknown region'];
      case 'service': return [r.provider, r.service || r.type];
      case 'type': return [r.provider, r.type];
      case 'instances': {
        const base = r.address.replace(/\[(?:\d+|"(?:[^"\\]|\\.)*")\]$/, '');
        return [r.provider, base];
      }
      default: return [r.module || 'root'];
    }
  }
  function render() {
    const groups = new Map();
    let visible = 0;
    for (const r of index.resources) {
      if (!index.available(r.id)) continue;
      const fields = [r.state, ...category(r)];
      const key = JSON.stringify(fields);
      if (!groups.has(key)) groups.set(key, { label: fields.filter(Boolean).join(' · '), members: [] });
      groups.get(key).members.push(r);
      visible++;
    }
    byId('group-count').textContent = groups.size + ' groups · ' + visible + ' of ' + index.resources.length + ' resources visible. Search filters apply only to search results.';
    list.replaceChildren();
    for (const group of [...groups.values()].sort((a, b) => a.label.localeCompare(b.label))) {
      const card = document.createElement('details');
      const summary = document.createElement('summary');
      summary.textContent = group.label + ' (' + group.members.length + ')';
      card.append(summary);
      card.addEventListener('toggle', () => {
        if (!card.open || card.childElementCount > 1) return;
        for (const r of group.members) {
          card.append(button(index.label(r) + ' · ' + r.action, () => {
            dialog.close();
            select(r.id);
          }));
        }
      });
      list.append(card);
    }
  }
  mode.addEventListener('change', render);
  byId('open-groups').addEventListener('click', () => {
    render();
    dialog.showModal();
    dialog.scrollTop = 0;
    mode.focus();
  });
}
