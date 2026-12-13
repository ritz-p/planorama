module.exports = patch => {
  patch('containers/routing.rs','groups.extend(bundles::dependencies(graph, layout));','groups.extend(bundles::dependencies(graph, layout)); groups.retain(|g|g.edges.iter().all(|&i|graph.edges[i].kind!=EdgeKind::Dependency));');
};
