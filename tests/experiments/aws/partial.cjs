module.exports = patch => {
  const anchor='let mut attempted = std::collections::BTreeSet::new();';
  patch('containers/routing.rs',anchor,`
    let mut partial = Vec::new();
    for group in groups {
        let peer = |i:usize| if group.reverse{graph.edges[i].to}else{graph.edges[i].from};
        if group.edges.len()<4 || group.edges.iter().any(|&i|graph.edges[i].kind!=EdgeKind::Dependency){
            partial.push(group);
            continue;
        }
        let mut edges=group.edges;
        edges.sort_by_key(|&i|{
            let p=layout.bounds[peer(i)].origin;
            (p.y,p.x,i)
        });
        for subset in edges.chunks(3).take(8) {
            if subset.len()>1{
                partial.push(super::affinity::Group{
                    reverse:group.reverse,target:group.target,
                    sources:subset.iter().map(|&i|peer(i)).collect(),edges:subset.to_vec(),
                });
            }
        }
    }
    let groups=partial;
    `+anchor);
  patch('containers/routing/bundles.rs','for clearance in [16, 24, 8]','for clearance in [16, 24, 8, 32, 40]');
};
