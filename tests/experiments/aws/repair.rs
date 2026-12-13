async fn repair(graph: &Graph, layout: &mut Layout<'_>) {
    use crate::layout::diagnostics::preserves_visible_pairs;
    let markers = relationship_markers::numbers(graph);
    let mut attempts = 0;
    let mut accepted = 0;
    let mut worst = 0;
    let mut blocked: Vec<_> = (0..layout.paths.len())
        .map(|i| {
            if !movable(layout, i) {
                return false;
            }
            let boxes = barriers(graph, layout, i);
            layout.paths[i].windows(2).any(|w| {
                boxes
                    .iter()
                    .any(|&box_| super::super::crosses(w[0], w[1], box_))
            })
        })
        .collect();
    for a in 0..layout.paths.len() {
        if !movable(layout, a) {
            continue;
        }
        for b in 0..a {
            if !movable(layout, b) || attempts >= 12 {
                continue;
            }
            let pair = [a, b];
            let affected = blocked[a] || blocked[b];
            let overlap = |x: &[Point], y: &[Point]| super::super::refinement::overlap(x, y);
            let original = overlap(&layout.paths[a], &layout.paths[b]);
            if !affected && original == 0 {
                continue;
            }
            for order in [pair, [b, a]] {
                if attempts >= 12 {
                    break;
                }
                attempts += 1;
                crate::work::checkpoint().await;
                let mut scorer = Scorer::default();
                scorer.set_layout(graph, layout);
                for (i, p) in layout.paths.iter().enumerate() {
                    if !pair.contains(&i) {
                        scorer.insert(p.clone());
                    }
                }
                let mut paths = Vec::new();
                for i in order {
                    let old = &layout.paths[i];
                    let start = terminal(old, 0);
                    let end = terminal(old, 1);
                    scorer.set_kind(graph.edges[i].kind);
                    scorer.set_soft(crate::layout::containers::routing::soft_obstacles(
                        layout,
                        &graph.edges[i],
                    ));
                    let terminals = relationship_markers::terminals(
                        graph,
                        i,
                        markers[i],
                        [start.side, end.side],
                    );
                    let obstacles = barriers(graph, layout, i);
                    let Some(path) = ports::connect_with_clearances_step(
                        start,
                        end,
                        &obstacles,
                        Some(&scorer),
                        terminals,
                    )
                    .await
                    else {
                        break;
                    };
                    if path.windows(2).any(|w| {
                        obstacles
                            .iter()
                            .any(|&box_| super::super::crosses(w[0], w[1], box_))
                    }) || path
                        .iter()
                        .any(|p| p.x >= layout.width || p.y >= layout.height)
                        || !scorer.safe_border_change(old, &path)
                        || length(&path) > length(old) * 2
                    {
                        break;
                    }
                    scorer.insert(path.clone());
                    paths.push(path);
                }
                if paths.len() == 2
                    && (affected || overlap(&paths[0], &paths[1]) < original)
                    && preserves_visible_pairs(graph, layout, order, &paths)
                {
                    for (i, path) in order.into_iter().zip(paths) {
                        worst = worst.max(length(&path).saturating_sub(length(&layout.paths[i])));
                        layout.paths[i] = path;
                        blocked[i] = false;
                    }
                    accepted += 1;
                    break;
                }
            }
        }
    }
    eprintln!("experiment=repair attempts={attempts} accepted={accepted} maximum_detour={worst}");
}
