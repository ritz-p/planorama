use super::{Bounds, Point, Side};
use crate::model::architecture::Graph;
use std::cmp::Ordering;
mod bundles;
mod candidates;

mod lanes;
use super::routing_shared::scoring;
use bundles::Bundles;
use candidates::RouteCandidate;
use lanes::VerticalLanes;
use scoring::Scorer;

#[cfg(test)]
#[path = "../../tests/unit/layout/routing.rs"]
mod tests;

pub(super) struct Routed {
    pub paths: Vec<Vec<Point>>,
    pub width: usize,
    pub junctions: Vec<Point>,
}

#[cfg(test)]
pub(super) fn route(
    graph: &Graph,
    ranks: &[usize],
    bounds: &mut [Bounds],
    channels: &[usize],
) -> Routed {
    crate::work::complete(route_step(graph, ranks, bounds, channels))
}

pub(super) async fn route_step(
    graph: &Graph,
    ranks: &[usize],
    bounds: &mut [Bounds],
    channels: &[usize],
) -> Routed {
    crate::work::checkpoint().await;
    route_impl_step(graph, ranks, bounds, channels, true).await
}

#[cfg(test)]
fn route_impl(
    graph: &Graph,
    ranks: &[usize],
    bounds: &mut [Bounds],
    channels: &[usize],
    shortcuts: bool,
) -> Routed {
    crate::work::complete(route_impl_step(graph, ranks, bounds, channels, shortcuts))
}

async fn route_impl_step(
    graph: &Graph,
    ranks: &[usize],
    bounds: &mut [Bounds],
    channels: &[usize],
    shortcuts: bool,
) -> Routed {
    crate::work::checkpoint().await;
    route_selected_step(graph, ranks, bounds, channels, shortcuts, None).await
}

#[cfg(test)]
pub(super) fn route_selected(
    graph: &Graph,
    ranks: &[usize],
    bounds: &mut [Bounds],
    channels: &[usize],
    shortcuts: bool,
    sides: Option<&[[Side; 2]]>,
) -> Routed {
    crate::work::complete(route_selected_step(
        graph, ranks, bounds, channels, shortcuts, sides,
    ))
}

pub(super) async fn route_selected_step(
    graph: &Graph,
    ranks: &[usize],
    bounds: &mut [Bounds],
    channels: &[usize],
    shortcuts: bool,
    sides: Option<&[[Side; 2]]>,
) -> Routed {
    crate::work::checkpoint().await;
    let mut source_ports = vec![0; graph.edges.len()];
    let mut target_ports = vec![0; graph.edges.len()];
    let mut sources = vec![Vec::new(); graph.nodes.len()];
    let mut targets = vec![Vec::new(); graph.nodes.len()];
    for (edge, link) in graph.edges.iter().enumerate() {
        crate::work::checkpoint().await;
        let (a, b) = link.endpoints();
        sources[a].push(edge);
        targets[b].push(edge);
    }
    let incident: Vec<_> = sources
        .iter()
        .zip(&targets)
        .map(|(s, t)| {
            s.iter()
                .map(|&e| (e, true))
                .chain(t.iter().map(|&e| (e, false)))
                .collect()
        })
        .collect();
    let (source_slots, target_slots) =
        super::routing_shared::slots::assign_selected(graph, bounds, &incident, sides);
    for (index, edge) in graph.edges.iter().enumerate() {
        crate::work::checkpoint().await;
        source_ports[index] =
            source_slots[index][sides.map_or(Side::Right, |s| s[index][0]) as usize];
        target_ports[index] = target_slots[index][sides.map_or(
            if ranks[edge.to] > ranks[edge.from] {
                Side::Left
            } else {
                Side::Right
            },
            |s| s[index][1],
        ) as usize];
    }
    let mut bundles = Bundles::new(graph, ranks);
    let containment = super::ContainmentTree::new(graph);
    bundles.align_ports(
        graph,
        bounds,
        &mut source_ports,
        &mut target_ports,
        sides,
        ranks,
    );
    let columns = ranks.iter().max().copied().unwrap_or(0) + 1;
    let mut column_widths = vec![0; columns];
    for (node, bound) in bounds.iter().enumerate() {
        crate::work::checkpoint().await;
        column_widths[ranks[node]] = column_widths[ranks[node]].max(bound.width);
    }
    let mut order: Vec<_> = (0..graph.edges.len()).collect();
    order.sort_by_key(|&i| {
        let edge = &graph.edges[i];
        (
            graph.nodes[edge.from].entity.id.as_str(),
            graph.nodes[edge.to].entity.id.as_str(),
            edge.kind,
            edge.change.as_ref().map(|c| (c.address.as_str(), c.action)),
        )
    });
    let mut slots = None;
    let mut column_paths = super::routing_shared::ports::ColumnPaths::default();
    let mut gutter_widths = vec![100; columns];
    loop {
        let mut column_x = Vec::with_capacity(columns);
        let mut x = 60;
        for (column, &width) in gutter_widths.iter().enumerate() {
            crate::work::checkpoint().await;
            column_x.push(x);
            x += column_widths[column] + width;
        }
        for (index, bounds) in bounds.iter_mut().enumerate() {
            crate::work::checkpoint().await;
            bounds.origin.x = column_x[ranks[index]];
        }
        let column_right: Vec<_> = column_x
            .iter()
            .zip(&column_widths)
            .map(|(x, width)| x + width)
            .collect();
        if sides.is_none() {
            slots.get_or_insert_with(|| {
                super::routing_shared::slots::assign(graph, bounds, &incident)
            });
            if !crate::work::limited() {
                column_paths.set_columns(&column_x);
                column_paths.gutters.begin(&column_x, &column_right);
            }
        }
        let mut scorer = Scorer::default();
        scorer.set_borders(bounds);
        let mut lanes = VerticalLanes::default();
        let mut bundle_lanes = vec![None; bundles.len()];
        let mut paths = vec![Vec::new(); graph.edges.len()];
        for &edge in &order {
            crate::work::checkpoint().await;
            let link = &graph.edges[edge];
            let (a, b) = link.endpoints();
            scorer.set_kind(link.kind);
            scorer.set_peers(containment.routing_peers(a, b, bounds));
            let start = bounds[a].port(Side::Right, source_ports[edge]).point;
            let end = bounds[b]
                .port(
                    if ranks[b] > ranks[a] {
                        Side::Left
                    } else {
                        Side::Right
                    },
                    target_ports[edge],
                )
                .point;
            let candidates: Vec<_> = match ranks[b].checked_sub(ranks[a]) {
                Some(0 | 1) => match bundles.group(edge) {
                    Some(group) => {
                        let lane = *bundle_lanes[group].get_or_insert_with(|| {
                            let (from, to) =
                                bundles.span(group, graph, bounds, &source_ports, &target_ports);
                            let lane = lanes
                                .candidates(ranks[a], from, to, 3)
                                .into_iter()
                                .min_by_key(|lane| {
                                    let x = column_right[lane.gutter] + lane.offset();
                                    scorer
                                        .score(&[Point { x, y: from }, Point { x, y: to }], bounds)
                                })
                                .expect("bundling requires a lane");
                            lanes.reserve(lane, from, to);
                            lane
                        });
                        vec![lane]
                    }
                    None => lanes.candidates(ranks[a], start.y, end.y, 3),
                }
                .into_iter()
                .map(|lane| RouteCandidate::direct(start, end, lane, &column_right))
                .collect(),
                _ => {
                    let gutter = match ranks[b].cmp(&ranks[a]) {
                        Ordering::Greater => ranks[b] - 1,
                        Ordering::Equal | Ordering::Less => ranks[b],
                    };
                    channels
                        .iter()
                        .map(|&y| {
                            RouteCandidate::channel(
                                start,
                                end,
                                lanes.preview(ranks[a], start.y, y),
                                lanes.preview(gutter, y, end.y),
                                y,
                                &column_right,
                            )
                        })
                        .collect()
                }
            };
            let chosen = RouteCandidate::best(candidates, &scorer, bounds);
            if bundles.group(edge).is_none() {
                chosen.reserve(&mut lanes);
            }
            let points = if let Some(sides) = sides.filter(|_| bundles.group(edge).is_none()) {
                let selected_start = bounds[a].port(sides[edge][0], source_ports[edge]);
                let selected_end = bounds[b].port(sides[edge][1], target_ports[edge]);
                if selected_start.point == start && selected_end.point == end {
                    chosen.points
                } else {
                    super::routing_shared::ports::connect_step(
                        selected_start,
                        selected_end,
                        bounds,
                        Some(&scorer),
                    )
                    .await
                    .expect("selected sides have an orthogonal corridor")
                }
            } else if bundles.group(edge).is_none() {
                super::routing_shared::ports::select_with_slots_step(
                    bounds[a],
                    bounds[b],
                    chosen.points,
                    bounds,
                    &scorer,
                    slots.as_ref().map(|(s, t)| (&s[edge], &t[edge])),
                    (!crate::work::limited()).then_some(&mut column_paths),
                )
                .await
            } else {
                chosen.points
            };
            column_paths.gutters.record(scorer.len(), &points);
            scorer.insert(points.clone());
            paths[edge] = points;
        }
        let mut expanded = false;
        for (column, width) in gutter_widths.iter_mut().enumerate() {
            crate::work::checkpoint().await;
            let needed = lanes.width(column);
            if needed > *width {
                *width = needed;
                expanded = true;
            }
        }
        match expanded {
            true => continue,
            false => {
                if shortcuts {
                    super::routing_shared::shortcuts::simplify_routes_with_clearances(
                        &mut paths,
                        order
                            .into_iter()
                            .filter(|&edge| bundles.group(edge).is_none()),
                        |_| bounds.to_vec(),
                        |_| Vec::new(),
                        |_| [super::relationship_markers::Terminal::plain(16); 2],
                        |edge| graph.edges[edge].kind,
                        scorer,
                    );
                }
                return Routed {
                    junctions: bundles.junctions(&paths),
                    paths,
                    width: (x + 20).max(1040),
                };
            }
        }
    }
}
fn simplify(points: Vec<Point>) -> Vec<Point> {
    super::routing_shared::simplify(
        points,
        super::routing_shared::Simplification::CollapseCollinear,
    )
}
