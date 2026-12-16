use super::{Simplification, ports, refinement::terminal, simplify};
use crate::layout::{Bounds, Layout, Point};
use crate::model::Graph;
use std::collections::BTreeMap;

pub(crate) const PREFERRED: usize = 16;
const RUN: usize = 64;
const CONVERGENCE: usize = 32;
const ATTEMPTS: usize = 60;
#[derive(Clone, Copy, Debug)]
pub(in crate::layout) struct Budget {
    pub sweeps: usize,
    pub attempts: usize,
    pub growth: [usize; 2],
}

impl Budget {
    fn for_layout(layout: &Layout<'_>) -> Self {
        Self {
            sweeps: 20,
            attempts: layout.paths.len().clamp(ATTEMPTS, 240),
            growth: [layout.width, layout.height].map(|size| (size / 4).clamp(640, 4096)),
        }
    }
}

#[derive(Debug, Default)]
pub(in crate::layout) struct Statistics {
    pub sweeps: usize,
    pub attempts: usize,
    pub accepted: usize,
    pub expansions: usize,
    pub reconsidered: usize,
    pub accepted_reconsiderations: usize,
}

#[derive(Clone, Copy, Debug)]
struct Segment {
    edge: usize,
    index: usize,
    horizontal: bool,
    coordinate: usize,
    low: usize,
    high: usize,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::layout) struct Metrics {
    pub minimum: Option<usize>,
    pub close_length: usize,
    pub deficit: usize,
}

pub(in crate::layout) fn shared_prefix(
    a: &[Point],
    b: &[Point],
    horizontal: bool,
    coordinate: usize,
    low: usize,
    high: usize,
) -> bool {
    if a.first() != b.first() || a.len() < 2 || b.len() < 2 {
        return false;
    }
    let mut current = a[0];
    let (mut i, mut j) = (1, 1);
    while i < a.len() && j < b.len() {
        let (x, y) = (a[i], b[j]);
        if (x.x.cmp(&current.x), x.y.cmp(&current.y)) != (y.x.cmp(&current.x), y.y.cmp(&current.y))
        {
            break;
        }
        let distance = |p: Point| p.x.abs_diff(current.x) + p.y.abs_diff(current.y);
        let next = if distance(x) <= distance(y) { x } else { y };
        let (c, lo, hi) = if horizontal && current.y == next.y {
            (current.y, current.x.min(next.x), current.x.max(next.x))
        } else if !horizontal && current.x == next.x {
            (current.x, current.y.min(next.y), current.y.max(next.y))
        } else {
            (usize::MAX, 0, 0)
        };
        if c == coordinate && lo <= low && high <= hi {
            return true;
        }
        if next == x {
            i += 1;
        }
        if next == y {
            j += 1;
        }
        current = next;
    }
    false
}

fn shared(
    graph: &Graph,
    paths: [&[Point]; 2],
    a: Segment,
    b: Segment,
    low: usize,
    high: usize,
) -> bool {
    if a.coordinate != b.coordinate {
        return false;
    }
    let (ea, eb) = (&graph.edges[a.edge], &graph.edges[b.edge]);
    if ea.from == eb.from
        && shared_prefix(paths[0], paths[1], a.horizontal, a.coordinate, low, high)
    {
        return true;
    }
    ea.to == eb.to
        && shared_prefix(
            &paths[0].iter().copied().rev().collect::<Vec<_>>(),
            &paths[1].iter().copied().rev().collect::<Vec<_>>(),
            a.horizontal,
            a.coordinate,
            low,
            high,
        )
}

fn path_segments(edge: usize, path: &[Point]) -> impl Iterator<Item = Segment> + '_ {
    path.windows(2).enumerate().filter_map(move |(index, p)| {
        let horizontal = p[0].y == p[1].y;
        let (from, to, coordinate) = if horizontal {
            (p[0].x, p[1].x, p[0].y)
        } else {
            (p[0].y, p[1].y, p[0].x)
        };
        let (mut low, mut high) = (from.min(to), from.max(to));
        for (endpoint, trim) in [(from, index == 0), (to, index + 2 == path.len())] {
            if trim {
                if endpoint == from.min(to) {
                    low = low.saturating_add(CONVERGENCE);
                } else {
                    high = high.saturating_sub(CONVERGENCE);
                }
            }
        }
        (high.saturating_sub(low) >= RUN).then_some(Segment {
            edge,
            index,
            horizontal,
            coordinate,
            low,
            high,
        })
    })
}

fn segments(paths: &[Vec<Point>]) -> BTreeMap<(bool, usize), Vec<Segment>> {
    let mut result = BTreeMap::<_, Vec<_>>::new();
    for (edge, path) in paths.iter().enumerate() {
        for segment in path_segments(edge, path) {
            result
                .entry((segment.horizontal, segment.coordinate))
                .or_default()
                .push(segment);
        }
    }
    result
}

fn pair_length(graph: &Graph, paths: [&[Point]; 2], a: Segment, b: Segment) -> usize {
    let (low, high) = (a.low.max(b.low), a.high.min(b.high));
    let length = high.saturating_sub(low);
    if a.edge == b.edge || length < RUN || shared(graph, paths, a, b, low, high) {
        0
    } else {
        length
    }
}

fn pairs(graph: &Graph, paths: &[Vec<Point>], distance: usize) -> Vec<(Segment, Segment, usize)> {
    let index = segments(paths);
    let mut result = Vec::new();
    for (&(horizontal, coordinate), group) in &index {
        for a in group {
            for (_, others) in index
                .range((horizontal, coordinate)..=(horizontal, coordinate.saturating_add(distance)))
            {
                for b in others {
                    if a.edge == b.edge
                        || (coordinate == b.coordinate && (a.edge, a.index) >= (b.edge, b.index))
                    {
                        continue;
                    }
                    let length = pair_length(graph, [&paths[a.edge], &paths[b.edge]], *a, *b);
                    if length > 0 {
                        result.push((*a, *b, length));
                    }
                }
            }
        }
    }
    result
}

pub(in crate::layout) fn measure(graph: &Graph, paths: &[Vec<Point>]) -> Metrics {
    let mut result = Metrics::default();
    for (a, b, length) in pairs(graph, paths, PREFERRED) {
        let distance = a.coordinate.abs_diff(b.coordinate);
        result.minimum = Some(result.minimum.map_or(distance, |n| n.min(distance)));
        if distance < PREFERRED {
            result.close_length += length;
            result.deficit += length * (PREFERRED - distance);
        }
    }
    result
}

fn length(path: &[Point]) -> usize {
    path.windows(2)
        .map(|p| p[0].x.abs_diff(p[1].x) + p[0].y.abs_diff(p[1].y))
        .sum()
}

pub(in crate::layout) fn barriers(graph: &Graph, layout: &Layout<'_>, edge: usize) -> Vec<Bounds> {
    let mut result = crate::layout::containers::routing::obstacles(layout, &graph.edges[edge]);
    result.extend(
        layout
            .bounds
            .iter()
            .enumerate()
            .filter(|(n, _)| !layout.containers.contains(n))
            .map(|(_, b)| *b),
    );
    result.extend(
        layout
            .occluders(&graph.edges[edge])
            .into_iter()
            .map(|n| layout.bounds[n]),
    );
    reserve_terminals(graph, layout, edge, &mut result);
    result
}

fn border_barriers(graph: &Graph, layout: &Layout<'_>, edge: usize) -> Vec<Bounds> {
    let mut result = crate::layout::containers::routing::obstacles(layout, &graph.edges[edge]);
    let hidden = layout.occluders(&graph.edges[edge]);
    result.extend(
        layout
            .bounds
            .iter()
            .enumerate()
            .filter(|(node, _)| {
                !layout.containers.contains(node)
                    && !hidden
                        .iter()
                        .any(|&parent| layout.containment.is_ancestor(parent, *node))
            })
            .map(|(_, &bounds)| bounds),
    );
    reserve_terminals(graph, layout, edge, &mut result);
    result
}

fn reserve_terminals(graph: &Graph, layout: &Layout<'_>, edge: usize, result: &mut Vec<Bounds>) {
    let numbers = crate::layout::relationship_markers::numbers(graph);
    for (i, path) in layout.paths.iter().enumerate() {
        if i == edge || path.len() < 2 {
            continue;
        }
        let p = [terminal(path, 0), terminal(path, 1)];
        result.extend(ports::terminal_corridors(
            p[0],
            p[1],
            crate::layout::relationship_markers::terminals(graph, i, numbers[i], p.map(|p| p.side)),
        ));
        result.extend(p.iter().map(|p| Bounds {
            origin: Point {
                x: p.point.x.saturating_sub(1),
                y: p.point.y.saturating_sub(1),
            },
            width: 2,
            height: 2,
        }));
    }
}

fn updated_borders(
    graph: &Graph,
    layout: &Layout<'_>,
    before: &expansion::Snapshot,
    metrics: &[super::borders::Metrics],
) -> Vec<super::borders::Metrics> {
    if before.bounds != layout.bounds {
        return border_metrics(graph, layout);
    }
    measure_borders(graph, layout, |edge, path| {
        (before.paths[edge] == path).then_some(metrics[edge])
    })
}

pub(in crate::layout) fn border_metrics(
    graph: &Graph,
    layout: &Layout<'_>,
) -> Vec<super::borders::Metrics> {
    measure_borders(graph, layout, |_, _| None)
}

fn measure_borders(
    graph: &Graph,
    layout: &Layout<'_>,
    previous: impl Fn(usize, &[Point]) -> Option<super::borders::Metrics>,
) -> Vec<super::borders::Metrics> {
    let mut scorer = super::scoring::Scorer::default();
    scorer.set_layout(graph, layout);
    layout
        .paths
        .iter()
        .enumerate()
        .map(|(edge, path)| {
            if let Some(metrics) = previous(edge, path) {
                return metrics;
            }
            scorer.set_kind(graph.edges[edge].kind);
            scorer.set_soft(crate::layout::containers::routing::soft_obstacles(
                layout,
                &graph.edges[edge],
            ));
            scorer.border_metrics(path)
        })
        .collect()
}

mod expansion;
mod parallel;
mod plan;
mod quality;
mod reroute;
mod separate;
pub(in crate::layout) use quality::Shape;
pub(in crate::layout) use separate::separate_step;

pub(in crate::layout) use reroute::clear_occluded_routes_step;

#[cfg(test)]
pub(in crate::layout) fn refine(graph: &Graph, layout: &mut Layout<'_>) -> Statistics {
    crate::work::complete(refine_step(graph, layout))
}

pub(in crate::layout) async fn refine_step(graph: &Graph, layout: &mut Layout<'_>) -> Statistics {
    crate::work::checkpoint().await;
    refine_with_budget_step(graph, layout, Budget::for_layout(layout)).await
}

#[cfg(test)]
fn refine_with_budget(graph: &Graph, layout: &mut Layout<'_>, budget: Budget) -> Statistics {
    crate::work::complete(refine_with_budget_step(graph, layout, budget))
}

async fn refine_with_budget_step(
    graph: &Graph,
    layout: &mut Layout<'_>,
    budget: Budget,
) -> Statistics {
    crate::work::checkpoint().await;
    let original = (layout.width, layout.height);
    let baseline: Vec<_> = layout.paths.iter().map(|p| Shape::measure(p)).collect();
    let slack = quality::terminal_lane_slack(graph, &layout.paths);
    let mut reference = layout.paths.clone();
    let mut stats = Statistics::default();
    let mut cache = super::search::Cache::default();
    let mut history = std::collections::BTreeSet::new();
    for _ in 0..budget.sweeps {
        crate::work::checkpoint().await;
        if stats.attempts == budget.attempts {
            break;
        }
        stats.sweeps += 1;
        let (mut corridors, before_borders) = plan::corridors(graph, layout);
        let mut queued = std::collections::BTreeSet::new();
        corridors.retain(|corridor| {
            corridor
                .lanes
                .iter()
                .any(|lane| reroute::movable(layout, lane.edge))
                && queued.insert(corridor.key())
        });
        plan::reserve_urgent(&mut corridors, budget.attempts - stats.attempts);
        let current_baseline = quality::translated_baseline(&baseline, &reference, &slack);
        let mut changed = false;
        for corridor in corridors {
            crate::work::checkpoint().await;
            if stats.attempts >= budget.attempts {
                break;
            }
            let reconsidered = !history.insert(corridor.key());
            stats.reconsidered += usize::from(reconsidered);
            stats.attempts += 1;
            let before = expansion::Snapshot::capture(layout);
            let mut planned = corridor.clone();
            let mut planned_reference = None;
            if let Some((cut, amount)) = planned.demand(layout) {
                let current = if planned.horizontal {
                    layout.height - original.1
                } else {
                    layout.width - original.0
                };
                if current + amount <= budget.growth[usize::from(planned.horizontal)]
                    && expansion::allocate(layout, planned.horizontal, cut, amount)
                {
                    expansion::translate_paths(
                        planned_reference.insert(reference.clone()),
                        planned.horizontal,
                        cut,
                        amount,
                    );
                    planned.translate(cut, amount);
                }
            }
            let expanded = planned_reference.is_some();
            planned.allocate(layout);
            let planned_baseline = planned_reference
                .as_ref()
                .map(|paths| quality::translated_baseline(&baseline, paths, &slack));
            if reroute::apply_step(
                graph,
                layout,
                &planned,
                &before,
                planned_baseline.as_deref().unwrap_or(&current_baseline),
                expanded,
                &mut cache,
            )
            .await
                && (expanded || before.paths != layout.paths)
                && quality::improves(
                    graph,
                    &before.paths,
                    &layout.paths,
                    &before_borders,
                    &updated_borders(graph, layout, &before, &before_borders),
                    expanded,
                )
            {
                changed = true;
                if let Some(paths) = planned_reference {
                    reference = paths;
                }
                stats.accepted += 1;
                stats.accepted_reconsiderations += usize::from(reconsidered);
                stats.expansions += usize::from(expanded);
                break;
            }
            before.restore(layout);
            if expanded {
                let fallback = expansion::Snapshot::capture(layout);
                let mut planned = corridor;
                planned.allocate(layout);
                if reroute::apply_step(
                    graph,
                    layout,
                    &planned,
                    &fallback,
                    &current_baseline,
                    false,
                    &mut cache,
                )
                .await
                    && fallback.paths != layout.paths
                    && quality::improves(
                        graph,
                        &fallback.paths,
                        &layout.paths,
                        &before_borders,
                        &updated_borders(graph, layout, &fallback, &before_borders),
                        false,
                    )
                {
                    changed = true;
                    stats.accepted += 1;
                    stats.accepted_reconsiderations += usize::from(reconsidered);
                    break;
                } else {
                    fallback.restore(layout);
                }
            }
        }
        if !changed {
            break;
        }
    }
    stats
}

#[cfg(test)]
#[path = "../../../tests/unit/layout/routing_shared/spacing.rs"]
mod tests;
