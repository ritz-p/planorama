function changeReview({ byId }, index, { select, button }) {
  const panel = byId('review'), list = byId('review-targets');
  const source = byId('viewer-semantic-diagnostics');
  const data = source && JSON.parse(source.textContent);
  const available = data?.schema_version === 1 && data.available;
  const key = r => JSON.stringify([r.state, r.address, r.mode, r.deposed]);
  const unresolved = new Set(available ? data.records.filter(r => r.category === 'unresolved').map(key) : []);
  function render() {
    if (!panel.open) return;
    const visible = index.resources.filter(r => index.available(r.id));
    const actions = byId('review-actions'), categories = byId('review-categories');
    actions.replaceChildren();
    categories.replaceChildren();
    list.replaceChildren();
    byId('review-count').textContent = visible.length + ' of ' + index.resources.length + ' generated resources visible. Review categories can overlap.';
    function add(container, title, predicate) {
      const matches = visible.filter(predicate);
      const control = button(title + ' (' + matches.length + ')', () => {
        for (const el of panel.querySelectorAll('[aria-pressed]')) el.setAttribute('aria-pressed', String(el === control));
        list.replaceChildren();
        for (const r of matches) {
          const item = document.createElement('li');
          item.append(button(index.label(r), () => select(r.id)));
          list.append(item);
        }
        list.scrollTop = 0;
        list.firstElementChild?.firstElementChild.focus();
      });
      control.setAttribute('aria-pressed', 'false');
      control.disabled = !matches.length;
      container.append(control);
    }
    for (const action of ['Create', 'Update', 'Delete', 'Replace', 'Read', 'Unchanged', 'Other']) {
      add(actions, action, r => r.action.toLowerCase() === action.toLowerCase());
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
  panel.addEventListener('toggle', render);
  return render;
}
