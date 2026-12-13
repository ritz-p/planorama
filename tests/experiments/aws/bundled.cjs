module.exports = patch => {
  patch('containers/routing/bundles.rs','if cost <= independent_cost && best.as_ref()', 'if (group.edges.iter().all(|&i|graph.edges[i].kind==EdgeKind::Dependency) || cost <= independent_cost) && best.as_ref()');
};
