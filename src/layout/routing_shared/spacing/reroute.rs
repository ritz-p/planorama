use super::*;
use crate::layout::relationship_markers::{self, Terminal};
use crate::layout::routing_shared::{
    scoring::{Occluder, Scorer, ShortcutScores},
    shortcuts,
};

fn bundled(layout: &Layout<'_>, index: usize) -> bool {
    let path = &layout.paths[index];
    layout.junctions.iter().any(|j| {
        path.windows(2).any(|p| {
            (p[0].x == j.x
                && p[1].x == j.x
                && (p[0].y.min(p[1].y)..=p[0].y.max(p[1].y)).contains(&j.y))
                || (p[0].y == j.y
                    && p[1].y == j.y
                    && (p[0].x.min(p[1].x)..=p[0].x.max(p[1].x)).contains(&j.x))
        })
    }) || layout.paths.iter().enumerate().any(|(i, p)| {
        i != index && !p.is_empty() && (p.first() == path.first() || p.last() == path.last())
    })
}

pub(super) fn movable(layout: &Layout<'_>, index: usize) -> bool {
    layout.paths[index].len() >= 2 && !bundled(layout, index)
}

fn bypass(
    path: &[Point],
    obstacles: &[Bounds],
    clearances: [Terminal; 2],
    layout: &Layout<'_>,
    scorer: &Scorer,
) -> Option<Vec<Point>> {
    let &[a, b] = path else { return None };
    let horizontal = a.y == b.y;
    let start = terminal(path, 0);
    let end = terminal(path, 1);
    let mut lanes = std::collections::BTreeSet::new();
    for &frame in obstacles {
        if !super::super::crosses(a, b, frame) {
            continue;
        }
        let (low, high) = if horizontal {
            (frame.origin.y, frame.origin.y + frame.height)
        } else {
            (frame.origin.x, frame.right())
        };
        for gap in [16, 32, 48, 64] {
            lanes.insert(low.saturating_sub(gap));
            lanes.insert(high + gap);
        }
    }
    let mut best = None;
    for lane in lanes {
        let on_lane = |p: Point| {
            if horizontal {
                Point { x: p.x, y: lane }
            } else {
                Point { x: lane, y: p.y }
            }
        };
        for i in [0, 16, 32] {
            for j in [0, 16, 32] {
                let first = start.outward(clearances[0].clearance + i);
                let last = end.outward(clearances[1].clearance + j);
                let candidate = [a, first, on_lane(first), on_lane(last), last, b];
                if candidate
                    .iter()
                    .any(|p| p.x >= layout.width || p.y >= layout.height)
                    || length(&candidate) > 3 * length(path)
                    || !ports::valid_with_clearances(&candidate, start, end, obstacles, clearances)
                    || !scorer.safe_border_change(path, &candidate)
                {
                    continue;
                }
                let cost = scorer.readability_cost(&candidate);
                if best.as_ref().is_none_or(|(old, _)| cost < *old) {
                    best = Some((cost, candidate));
                }
            }
        }
    }
    best.map(|(_, path)| path.to_vec())
}

pub(in crate::layout) async fn clear_occluded_routes_step(graph: &Graph, layout: &mut Layout<'_>) {
    let mut order = Vec::new();
    for (index, edge) in graph.edges.iter().enumerate() {
        crate::work::checkpoint().await;
        let path = &layout.paths[index];
        if path.len() >= 2
            && (layout.occluders(edge).into_iter().any(|node| {
                path.windows(2)
                    .any(|p| super::super::crosses(p[0], p[1], layout.bounds[node]))
            }) || (path.len() == 2
                && layout.bounds.iter().enumerate().any(|(node, &frame)| {
                    node != edge.from
                        && node != edge.to
                        && !layout.containers.contains(&node)
                        && super::super::crosses(path[0], path[1], frame)
                })))
            && !bundled(layout, index)
        {
            order.push(index);
        }
    }
    if order.is_empty() {
        return;
    }
    order.sort_by_key(|&i| {
        let edge = &graph.edges[i];
        (
            &graph.nodes[edge.from].entity.id,
            &graph.nodes[edge.to].entity.id,
            edge.kind,
            edge.change.as_ref().map(|c| (&c.address, c.action)),
        )
    });
    let numbers = relationship_markers::numbers(graph);
    let mut scorer = Scorer::default();
    scorer.set_layout(graph, layout);
    for path in &layout.paths {
        crate::work::checkpoint().await;
        scorer.insert(path.clone());
    }
    for index in order {
        crate::work::checkpoint().await;
        let edge = &graph.edges[index];
        scorer.remove(index);
        scorer.set_kind(edge.kind);
        scorer.set_soft(crate::layout::containers::routing::soft_obstacles(
            layout, edge,
        ));
        let path = &layout.paths[index];
        let start = terminal(path, 0);
        let end = terminal(path, 1);
        let clearances =
            relationship_markers::terminals(graph, index, numbers[index], [start.side, end.side]);
        let mut obstacles = barriers(graph, layout, index);
        obstacles.extend(
            layout
                .occluders(edge)
                .into_iter()
                .map(|n| layout.bounds[n].container_mask()),
        );
        if let Some(candidate) =
            ports::connect_with_clearances_step(start, end, &obstacles, Some(&scorer), clearances)
                .await
        {
            let max_points = if path.len() == 2 { 6 } else { path.len() + 2 };
            if candidate.len() <= max_points
                && length(&candidate) <= 2 * length(path)
                && candidate
                    .iter()
                    .all(|p| p.x < layout.width && p.y < layout.height)
                && scorer.safe_border_change(path, &candidate)
                && crate::layout::diagnostics::preserves_visible_pairs(
                    graph,
                    layout,
                    [index],
                    std::slice::from_ref(&candidate),
                )
            {
                layout.paths[index] = candidate;
            }
        }
        if layout.paths[index].len() == 2 {
            if let Some(candidate) = bypass(
                &layout.paths[index],
                &obstacles,
                clearances,
                layout,
                &scorer,
            ) {
                layout.paths[index] = candidate;
            }
        }
        scorer.replace(index, layout.paths[index].clone());
    }
}

fn lane_candidates(
    path: &[Point],
    corridor: &plan::Corridor,
    coordinate: usize,
    clearances: [Terminal; 2],
) -> Vec<Vec<Point>> {
    let start = terminal(path, 0);
    let end = terminal(path, 1);
    let first = start.outward(clearances[0].clearance);
    let last = end.outward(clearances[1].clearance);
    let on_lane = |p: Point| {
        if corridor.horizontal {
            Point {
                x: p.x,
                y: coordinate,
            }
        } else {
            Point {
                x: coordinate,
                y: p.y,
            }
        }
    };
    let mut candidates = vec![
        simplify(
            [
                start.point,
                on_lane(start.point),
                on_lane(end.point),
                end.point,
            ],
            Simplification::PreserveReversals,
        ),
        simplify(
            [
                start.point,
                first,
                on_lane(first),
                on_lane(last),
                last,
                end.point,
            ],
            Simplification::PreserveReversals,
        ),
    ];
    for index in 1..path.len().saturating_sub(2) {
        let (a, b) = (path[index], path[index + 1]);
        let (horizontal, low, high) = if a.y == b.y {
            (true, a.x.min(b.x), a.x.max(b.x))
        } else {
            (false, a.y.min(b.y), a.y.max(b.y))
        };
        if horizontal != corridor.horizontal
            || high
                .min(corridor.high)
                .saturating_sub(low.max(corridor.low))
                < if corridor.border { 1 } else { RUN }
        {
            continue;
        }
        let mut candidate = path.to_vec();
        candidate[index] = on_lane(a);
        candidate[index + 1] = on_lane(b);
        candidates.push(simplify(candidate, Simplification::PreserveReversals));
    }
    candidates
}

pub(super) fn unique_candidates(paths: &[Vec<Point>]) -> impl Iterator<Item = &[Point]> {
    let mut seen = std::collections::HashSet::new();
    let deduplicate = crate::work::unlimited();
    paths
        .iter()
        .map(Vec::as_slice)
        .filter(move |&path| !deduplicate || seen.insert(path))
}

pub(super) fn preserves_overlap(
    before: &[Vec<Point>],
    after: &[Vec<Point>],
    order: &[usize],
) -> bool {
    order.iter().all(|&i| {
        let overlap = |paths: &[Vec<Point>]| {
            paths
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, p)| super::super::refinement::overlap(&paths[i], p))
                .sum::<usize>()
        };
        overlap(after) <= overlap(before)
    })
}

#[cfg(test)]
pub(super) fn apply(
    graph: &Graph,
    layout: &mut Layout<'_>,
    plan: &plan::Corridor,
    before: &expansion::Snapshot,
    baseline: &[Shape],
    expanded: bool,
) -> bool {
    crate::work::complete(apply_step(
        graph,
        layout,
        plan,
        before,
        baseline,
        expanded,
        &mut Default::default(),
    ))
}

pub(super) async fn apply_step(
    graph: &Graph,
    layout: &mut Layout<'_>,
    plan: &plan::Corridor,
    before: &expansion::Snapshot,
    baseline: &[Shape],
    expanded: bool,
    cache: &mut super::super::search::Cache,
) -> bool {
    crate::work::checkpoint().await;
    let numbers = relationship_markers::numbers(graph);
    let legal = |layout: &Layout<'_>, i: usize| {
        let path = &layout.paths[i];
        if path.len() < 2 {
            return true;
        }
        let start = terminal(path, 0);
        let end = terminal(path, 1);
        let mut obstacles = crate::layout::containers::routing::obstacles(layout, &graph.edges[i]);
        reserve_terminals(graph, layout, i, &mut obstacles);
        ports::valid_with_clearances(
            path,
            start,
            end,
            &obstacles,
            relationship_markers::terminals(graph, i, numbers[i], [start.side, end.side]),
        )
    };
    let mut order: Vec<_> = layout
        .paths
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            movable(layout, *i)
                && (plan.lanes.iter().any(|l| l.edge == *i)
                    || (expanded
                        && *p != &before.paths[*i]
                        && (!Shape::measure(p).fits(baseline[*i]) || !legal(layout, *i))))
        })
        .map(|(i, _)| i)
        .collect();
    if order.len() > 32 {
        return false;
    }
    order.sort_by_key(|&i| {
        let e = &graph.edges[i];
        (
            plan.lanes
                .iter()
                .position(|l| l.edge == i)
                .unwrap_or(usize::MAX),
            &graph.nodes[e.from].entity.id,
            &graph.nodes[e.to].entity.id,
            e.kind,
            e.change.as_ref().map(|c| (&c.address, c.action)),
        )
    });
    let mut routed = 0;
    let mut shortcuts = Vec::new();
    for &i in &order {
        crate::work::checkpoint().await;
        let overlap_before: usize = before
            .paths
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, p)| super::super::refinement::overlap(&before.paths[i], p))
            .sum();
        let seed = &layout.paths[i];
        let parallel = parallel::Index::new(&layout.paths, i);
        let start = terminal(seed, 0);
        let end = terminal(seed, 1);
        let clearances =
            relationship_markers::terminals(graph, i, numbers[i], [start.side, end.side]);
        let mut obstacles = if plan.border {
            border_barriers(graph, layout, i)
        } else {
            barriers(graph, layout, i)
        };
        let mut scorer = Scorer::default();
        scorer.set_layout(graph, layout);
        scorer.set_kind(graph.edges[i].kind);
        for (other, path) in layout.paths.iter().enumerate() {
            crate::work::checkpoint().await;
            if other != i {
                scorer.insert(path.clone());
            }
        }
        scorer.routing_axes = plan
            .lanes
            .iter()
            .map(|l| (plan.horizontal, l.coordinate))
            .collect();
        let mut reservations =
            crate::layout::containers::routing::soft_obstacles(layout, &graph.edges[i]);
        reservations.extend(plan.lanes.iter().filter(|l| l.edge != i).map(|l| {
            let low = l.coordinate.saturating_sub(PREFERRED - 1);
            let bounds = if plan.horizontal {
                Bounds {
                    origin: Point {
                        x: plan.low,
                        y: low,
                    },
                    width: plan.high - plan.low,
                    height: 2 * (PREFERRED - 1),
                }
            } else {
                Bounds {
                    origin: Point {
                        x: low,
                        y: plan.low,
                    },
                    width: 2 * (PREFERRED - 1),
                    height: plan.high - plan.low,
                }
            };
            Occluder {
                bounds,
                cost: 1,
                step: 1,
            }
        }));
        scorer.set_soft(reservations);
        let mut candidates = super::super::simple::candidates(start.point, end.point);
        if let Some(lane) = plan.lanes.iter().find(|l| l.edge == i) {
            let axis = |point: Point| if plan.horizontal { point.y } else { point.x };
            let first = axis(start.outward(clearances[0].clearance));
            let last = axis(end.outward(clearances[1].clearance));
            let middle = (first + last) / 2;
            let coordinates = parallel.axes(
                plan,
                [start.point, end.point],
                [lane.coordinate, middle],
                scorer
                    .border_axes(start.point, end.point)
                    .into_iter()
                    .filter_map(|(horizontal, coordinate)| {
                        (horizontal == plan.horizontal).then_some(coordinate)
                    }),
                if plan.horizontal {
                    layout.height
                } else {
                    layout.width
                },
            );
            for coordinate in coordinates {
                crate::work::checkpoint().await;
                scorer.routing_axes.push((plan.horizontal, coordinate));
                candidates.extend(lane_candidates(seed, plan, coordinate, clearances));
            }
        }
        candidates.push(seed.clone());
        let bound = ports::cost_bound(start, end, clearances);
        if (expanded || plan.border)
            && !candidates.iter().any(|p| {
                let s = Shape::measure(p);
                s.fits(baseline[i])
                    && scorer.attains_bound(p, bound)
                    && parallel.deficit(graph, p) == 0
                    && ports::valid_with_clearances(p, start, end, &obstacles, clearances)
                    && scorer.overlap_length(p) <= overlap_before as u128
            })
        {
            candidates.extend(
                ports::candidates_impl_step::<true>(
                    start,
                    end,
                    &obstacles,
                    Some(&scorer),
                    clearances,
                    Some(cache),
                    None,
                )
                .await,
            );
        }
        let mut low = start.point;
        let mut high = start.point;
        for p in candidates.iter().flatten() {
            low.x = low.x.min(p.x);
            low.y = low.y.min(p.y);
            high.x = high.x.max(p.x);
            high.y = high.y.max(p.y);
        }
        obstacles.retain(|b| {
            b.origin.x < high.x
                && b.right() > low.x
                && b.origin.y < high.y
                && b.origin.y + b.height > low.y
        });
        let mut best = None;
        let mut seed_metrics = None;
        let mut scores = ShortcutScores::batch(&scorer, &mut shortcuts);
        for candidate in unique_candidates(&candidates) {
            crate::work::checkpoint().await;
            if !ports::valid_with_clearances(candidate, start, end, &obstacles, clearances) {
                continue;
            }

            let candidate = candidate.to_vec();
            let candidate = if Scorer::base_cost(&candidate) == bound {
                candidate
            } else {
                shortcuts::simplify_candidate(candidate, &obstacles, &mut scores, clearances)
            };

            let shape = Shape::measure(&candidate);
            let rank = (shape.s_jogs, shape.offsets, shape.reversals, shape.bends);
            if !shape.fits(baseline[i])
                || best.as_ref().is_some_and(|((prev, cost), path)| {
                    rank > *prev
                        || (rank == *prev
                            && (path == &candidate || Scorer::base_cost(&candidate) >= *cost))
                })
                || candidate
                    .iter()
                    .any(|p| p.x >= layout.width || p.y >= layout.height)
            {
                continue;
            }
            let metrics = scorer.border_metrics(&candidate);
            if !Scorer::preserves_clearance(
                *seed_metrics.get_or_insert_with(|| scorer.border_metrics(seed)),
                metrics,
            ) {
                continue;
            }
            if scorer.overlap_length(&candidate) > overlap_before as u128 {
                continue;
            }
            let key = (
                rank,
                scorer.cost_with_border(&candidate, metrics)
                    + (parallel.deficit(graph, &candidate) / 4) as u128,
            );
            if best.as_ref().is_none_or(|(score, _)| key < *score) {
                best = Some((key, candidate));
            }
        }
        let Some((_, path)) = best else {
            if !expanded {
                continue;
            }
            return false;
        };
        layout.paths[i] = path;
        routed += 1;
    }
    if expanded && routed == 0 {
        return false;
    }
    let changed: Vec<_> = layout
        .paths
        .iter()
        .enumerate()
        .filter(|(i, path)| *path != &before.paths[*i] && !bundled(layout, *i))
        .map(|(i, _)| i)
        .collect();
    !super::super::slots::opposite_roles_collide(graph, &layout.paths)
        && preserves_overlap(&before.paths, &layout.paths, &changed)
        && layout
            .paths
            .iter()
            .enumerate()
            .all(|(i, path)| path == &before.paths[i] || legal(layout, i))
        && layout.paths.iter().enumerate().all(|(i, path)| {
            path.len() < 2
                || [graph.edges[i].from, graph.edges[i].to]
                    .into_iter()
                    .enumerate()
                    .all(|(end, node)| {
                        ports::embedded_marker_fits(
                            graph,
                            layout,
                            node,
                            numbers[i][end],
                            terminal(path, end),
                        )
                    })
        })
        && layout
            .paths
            .iter()
            .zip(baseline)
            .all(|(p, &s)| Shape::measure(p).fits(s))
}
