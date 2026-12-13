use super::*;
use crate::layout::relationship_markers::Terminal;
use crate::layout::routing_shared::scoring::Scorer;
use crate::model::EdgeKind;
use crate::view::geometry::relationship_stroke;

fn close_runs(a: &[Point], b: &[Point], width: usize) -> Option<(usize, usize, bool)> {
    for (i, p) in a.windows(2).enumerate() {
        let horizontal = p[0].y == p[1].y;
        let axis = |v: Point| if horizontal { v.y } else { v.x };
        let along = |v: Point| if horizontal { v.x } else { v.y };
        for q in b.windows(2) {
            if axis(q[0]) != axis(q[1]) {
                continue;
            }
            let gap = axis(p[0]).abs_diff(axis(q[0]));
            if gap * 8 >= width {
                continue;
            }
            let low = along(p[0])
                .min(along(p[1]))
                .max(along(q[0]).min(along(q[1])));
            let high = along(p[0])
                .max(along(p[1]))
                .min(along(q[0]).max(along(q[1])));
            if high.saturating_sub(low) >= 24 {
                return Some((i, axis(q[0]), horizontal));
            }
        }
    }
    None
}

fn fits_port(p: Point, b: Bounds, horizontal: bool) -> bool {
    if horizontal {
        p.y >= b.origin.y + 12 && p.y + 12 <= b.origin.y + b.height
    } else {
        p.x >= b.origin.x + 12 && p.x + 12 <= b.right()
    }
}

fn shift(
    graph: &Graph,
    layout: &Layout<'_>,
    a: usize,
    b: usize,
    scorer: &Scorer,
) -> Option<Vec<Point>> {
    let edge = &graph.edges[a];
    let path = &layout.paths[a];
    let other = &layout.paths[b];
    let width = relationship_stroke(edge.kind) + relationship_stroke(graph.edges[b].kind);
    let (i, coordinate, horizontal) = close_runs(path, other, width)?;
    if i + 3 < path.len() {
        return None;
    }
    let obstacles = barriers(graph, layout, a);
    let start = terminal(path, 0);
    let end = terminal(path, 1);
    let mut best = None;
    for shift in [6, 4, 3, 2, 1] {
        for direction in [-1, 1] {
            let mut candidate = path.clone();
            for p in &mut candidate[i..=i + 1] {
                let axis = if horizontal { &mut p.y } else { &mut p.x };
                *axis = axis.saturating_add_signed(direction * shift);
            }
            let p = candidate[i];
            if (if horizontal { p.y } else { p.x }).abs_diff(coordinate) < 3
                || p.x >= layout.width
                || p.y >= layout.height
                || close_runs(&candidate, other, width).is_some()
                || !candidate.windows(2).zip(path.windows(2)).all(|(x, y)| {
                    x[0].x.cmp(&x[1].x) == y[0].x.cmp(&y[1].x)
                        && x[0].y.cmp(&x[1].y) == y[0].y.cmp(&y[1].y)
                })
            {
                continue;
            }
            let s = terminal(&candidate, 0);
            let t = terminal(&candidate, 1);
            if (s != start && !fits_port(s.point, layout.bounds[edge.from], horizontal))
                || (t != end && !fits_port(t.point, layout.bounds[edge.to], horizontal))
                || !ports::valid_with_clearances(
                    &candidate,
                    s,
                    t,
                    &obstacles,
                    [Terminal::plain(16); 2],
                )
                || !scorer.safe_border_change(path, &candidate)
            {
                continue;
            }
            let Some(cost) =
                crate::layout::diagnostics::separation_cost(graph, layout, a, b, &candidate)
            else {
                continue;
            };
            let key = (cost, shift);
            if best.as_ref().is_none_or(|(old, _)| key < *old) {
                best = Some((key, candidate))
            }
        }
    }
    best.map(|(_, candidate)| candidate)
}

pub(in crate::layout) async fn separate_step(graph: &Graph, layout: &mut Layout<'_>) {
    if graph.edges.len() > 96 {
        return;
    }
    let mut scorer = Scorer::default();
    scorer.set_layout(graph, layout);
    scorer.set_kind(EdgeKind::Dependency);
    let mut budget = 32;
    let mut order: Vec<_> = (0..graph.edges.len()).collect();
    order.sort_by_key(|&i| (graph.edges[i].from, graph.edges[i].to));
    for (index, &a) in order.iter().enumerate() {
        let edge = &graph.edges[a];
        crate::work::checkpoint().await;
        if edge.kind != EdgeKind::Dependency || !reroute::movable(layout, a) {
            continue;
        }
        for &b in &order[..index] {
            let peer = &graph.edges[b];
            if peer.kind != EdgeKind::Dependency
                || edge.from == peer.from
                || edge.to == peer.to
                || graph.nodes[edge.to].resource_type != graph.nodes[peer.to].resource_type
                || !reroute::movable(layout, b)
                || close_runs(
                    &layout.paths[a],
                    &layout.paths[b],
                    relationship_stroke(edge.kind) * 2,
                )
                .is_none()
            {
                continue;
            }
            for (i, j) in [(a, b), (b, a)] {
                if budget == 0 {
                    return;
                }
                budget -= 1;
                crate::work::checkpoint().await;
                if let Some(candidate) = shift(graph, layout, i, j, &scorer) {
                    layout.paths[i] = candidate;
                    break;
                }
            }
        }
    }
}
