function changeReview({ byId, svg }, index, { select, button }, coordinator) {
  const panel = byId('review'), list = byId('review-targets');
  const source = byId('viewer-semantic-diagnostics');
  const data = source && JSON.parse(source.textContent);
  const available = data?.schema_version === 1 && data.available;
  const key = r => JSON.stringify([r.state, r.address, r.mode, r.deposed]);
  const unresolved = new Set(available ? data.records.filter(r => r.category === 'unresolved').map(key) : []);
  const actions = byId('review-actions');
  const categories = byId('review-categories');
  function clear() {
    for (const el of svg.querySelectorAll('[data-viewer-match]')) el.removeAttribute('data-viewer-match');
    for (const el of document.querySelectorAll('#review [aria-pressed="true"], #review-actions [aria-pressed="true"]')) el.setAttribute('aria-pressed', 'false');
    list.replaceChildren();
  }
  coordinator.clearReview = clear;
  function render() {
    clear();
    const visible = index.resources.filter(r => index.available(r.id));
    actions.replaceChildren();
    categories.replaceChildren();
    byId('review-count').textContent = visible.length + ' of ' + index.resources.length + ' generated resources visible. Review categories can overlap.';
    function add(container, title, predicate, action) {
      const matches = visible.filter(predicate);
      const control = button(title + ' (' + matches.length + ')', () => {
        const active = control.getAttribute('aria-pressed') === 'true';
        coordinator.clear();
        if (active) return;
        control.setAttribute('aria-pressed', 'true');
        if (!panel.open) panel.open = true;
        for (const r of matches) {
          byId(r.id)?.setAttribute('data-viewer-match', r.action.toLowerCase());
          const item = document.createElement('li');
          item.append(button(index.label(r), () => select(r.id)));
          list.append(item);
        }
        list.scrollTop = 0;
        if (!action) list.firstElementChild?.firstElementChild.focus();
      });
      control.setAttribute('aria-pressed', 'false');
      if (action) control.dataset.action = action;
      control.disabled = !matches.length;
      container.append(control);
    }
    for (const title of ['Delete', 'Replace', 'Update', 'Create', 'Read', 'Unchanged', 'Other']) {
      const action = title.toLowerCase();
      if (visible.some(r => r.action.toLowerCase() === action)) {
        add(actions, title, r => r.action.toLowerCase() === action, action);
      }
    }
    add(categories, 'RDS replacements', r => r.action.toLowerCase() === 'replace' && /^aws_(db_instance|rds_cluster|rds_cluster_instance)$/.test(r.type));
    add(categories, 'S3 bucket deletions', r => r.action.toLowerCase() === 'delete' && r.type === 'aws_s3_bucket');
    add(categories, 'IAM policy changes', r => !['read','unchanged'].includes(r.action.toLowerCase()) && /^aws_iam_(?:(?:role|group|user)_)?policy$/.test(r.type));
    add(categories, 'Drift', r => r.hasDrift || byId(r.id).hasAttribute('data-drift'));
    if (available) add(categories, 'Unresolved references', r => unresolved.has(key(r)));
    byId('review-findings').textContent = available
      ? 'Unresolved references count resources with embedded findings. ' + data.omitted + ' findings omitted. Input completeness: ' + (data.input_complete === null ? 'unknown' : data.input_complete ? 'complete' : 'incomplete') + '.'
      : 'Unresolved references unavailable. Generate HTML with semantic diagnostics to include findings.';
  }
  panel.addEventListener('toggle', () => { if (!panel.open) clear(); });
  return render;
}
