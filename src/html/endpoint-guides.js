function endpointGuides(context, index, navigation, select) {
  const { viewport, byId } = context;
  const sides = new Map();
  for (const side of ['left', 'right', 'top', 'bottom']) {
    const group = document.createElement('div');
    group.className = 'endpoint-guides ' + side;
    viewport.append(group);
    sides.set(side, group);
  }
  let guides = [];
  function reset() {
    for (const {button} of guides) button.remove();
    guides = [];
  }
  function update() {
    if (!guides.length) return;
    const frame = viewport.getBoundingClientRect();
    for (const {button, target, label} of guides) {
      const bounds = target.getBoundingClientRect();
      const x = bounds.right < frame.left ? -1 : bounds.left > frame.right ? 1 : 0;
      const y = bounds.bottom < frame.top ? -1 : bounds.top > frame.bottom ? 1 : 0;
      if (!x && !y) { button.remove(); continue; }
      const group = sides.get(y < 0 ? 'top' : y > 0 ? 'bottom' : x < 0 ? 'left' : 'right');
      const arrow = [['↖','↑','↗'],['←','','→'],['↙','↓','↘']][y + 1][x + 1];
      button.textContent = arrow + ' ' + label;
      if (button.parentNode !== group) group.append(button);
    }
  }
  navigation.subscribe(update);
  new ResizeObserver(update).observe(viewport);
  return { reset, show(entry) {
    reset();
    const ids = new Set([...entry.querySelectorAll('[data-relationship-endpoint]')].map(link => link.getAttribute('href').slice(1)));
    for (const id of ids) {
      const target = byId(id), resource = index.targets.get(id);
      if (!target || !resource) continue;
      const button = document.createElement('button');
      button.type = 'button';
      button.addEventListener('pointerdown', event => event.stopPropagation());
      button.addEventListener('click', () => { select(id); target.focus({preventScroll:true}); });
      guides.push({button, target, label:index.label(resource)});
    }
    update();
  }};
}
