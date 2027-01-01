mod columns;
mod gutters;
use super::{Bounds, Point, Scorer, Simplification, crosses, search, simplify};
use crate::layout::{Port, Side, relationship_markers::Terminal};
pub(in crate::layout) use columns::ColumnPaths;

#[cfg(test)]
pub(in crate::layout) fn select(
    source: Bounds,
    target: Bounds,
    baseline: Vec<Point>,
    obstacles: &[Bounds],
    scorer: &Scorer,
) -> Vec<Point> {
    crate::work::complete(select_step(source, target, baseline, obstacles, scorer))
}

#[cfg(test)]
pub(in crate::layout) async fn select_step(
    source: Bounds,
    target: Bounds,
    baseline: Vec<Point>,
    obstacles: &[Bounds],
    scorer: &Scorer,
) -> Vec<Point> {
    crate::work::checkpoint().await;
    select_with_slots_step(source, target, baseline, obstacles, scorer, None, None).await
}

pub(in crate::layout) fn facing_pairs(source: Bounds, target: Bounds) -> Vec<(Side, Side)> {
    let mut pairs = Vec::new();
    if source.right() < target.origin.x {
        pairs.push((Side::Right, Side::Left));
    }
    if target.right() < source.origin.x {
        pairs.push((Side::Left, Side::Right));
    }
    if source.origin.y + source.height < target.origin.y {
        pairs.push((Side::Bottom, Side::Top));
    }
    if target.origin.y + target.height < source.origin.y {
        pairs.push((Side::Top, Side::Bottom));
    }
    pairs
}

pub(in crate::layout) fn candidate_pairs(source: Bounds, target: Bounds) -> Vec<(Side, Side)> {
    let mut pairs = facing_pairs(source, target);
    for a in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
        for b in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            if !pairs.contains(&(a, b)) {
                pairs.push((a, b));
            }
        }
    }
    pairs
}

pub(in crate::layout) fn pair_batches(
    source: Bounds,
    target: Bounds,
) -> impl Iterator<Item = Vec<(usize, (Side, Side))>> {
    std::iter::once_with(move || {
        facing_pairs(source, target)
            .into_iter()
            .enumerate()
            .collect()
    })
    .chain(std::iter::once_with(move || {
        let primary = facing_pairs(source, target).len();
        candidate_pairs(source, target)
            .into_iter()
            .enumerate()
            .skip(primary)
            .collect()
    }))
}

#[cfg(test)]
std::thread_local! {
    static CANDIDATE_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(in crate::layout) fn distance_bound(source: Bounds, target: Bounds) -> u128 {
    (source.origin.x.saturating_sub(target.right())
        + target.origin.x.saturating_sub(source.right())
        + source
            .origin
            .y
            .saturating_sub(target.origin.y + target.height)
        + target
            .origin
            .y
            .saturating_sub(source.origin.y + source.height)) as u128
}

pub(in crate::layout) fn cost_bound(start: Port, end: Port, terminals: [Terminal; 2]) -> u128 {
    let distance = |a: Point, b: Point| a.x.abs_diff(b.x) as u128 + a.y.abs_diff(b.y) as u128;
    if valid_with_clearances(&[start.point, end.point], start, end, &[], terminals) {
        return distance(start.point, end.point);
    }
    let vertical = |side| matches!(side, Side::Top | Side::Bottom);
    let bends = if vertical(start.side) == vertical(end.side) {
        2
    } else {
        1
    };
    distance(
        start.outward(terminals[0].clearance),
        end.outward(terminals[1].clearance),
    ) + terminals
        .iter()
        .map(|terminal| terminal.clearance)
        .sum::<usize>() as u128
        + bends * super::scoring::BEND_COST
}

fn extra_bends(start: Port, end: Port, obstacles: &[Bounds]) -> u128 {
    let first = start.outward(ColumnPaths::CLEARANCE);
    let last = end.outward(ColumnPaths::CLEARANCE);
    let horizontal = |side| matches!(side, Side::Left | Side::Right);
    let backwards = |side, a: Point, b: Point| match side {
        Side::Left => a.x < b.x,
        Side::Right => a.x > b.x,
        Side::Top => a.y < b.y,
        Side::Bottom => a.y > b.y,
    };
    let blocked = |side, a: Point, b: Point| {
        let corner = if horizontal(side) {
            Point { x: b.x, y: a.y }
        } else {
            Point { x: a.x, y: b.y }
        };
        obstacles.iter().any(|&bounds| crosses(a, corner, bounds))
    };
    if horizontal(start.side) == horizontal(end.side) {
        let aligned = if horizontal(start.side) {
            first.y == last.y
        } else {
            first.x == last.x
        };
        if aligned || start.side == end.side || !backwards(start.side, first, last) {
            return 0;
        }
        return 1 + u128::from(blocked(start.side, first, last) && blocked(end.side, last, first));
    }
    if blocked(start.side, first, last) || blocked(end.side, last, first) {
        return 2;
    }
    u128::from(backwards(start.side, first, last)) + u128::from(backwards(end.side, last, first))
}

#[cfg(test)]
pub(in crate::layout) fn select_with_slots(
    source: Bounds,
    target: Bounds,
    baseline: Vec<Point>,
    obstacles: &[Bounds],
    scorer: &Scorer,
    slots: Option<(&[usize; 4], &[usize; 4])>,
) -> Vec<Point> {
    crate::work::complete(select_with_slots_step(
        source, target, baseline, obstacles, scorer, slots, None,
    ))
}

pub(in crate::layout) async fn select_with_slots_step(
    source: Bounds,
    target: Bounds,
    baseline: Vec<Point>,
    obstacles: &[Bounds],
    scorer: &Scorer,
    slots: Option<(&[usize; 4], &[usize; 4])>,
    columns: Option<&mut ColumnPaths>,
) -> Vec<Point> {
    crate::work::checkpoint().await;
    select_candidates_step(source, target, &baseline, obstacles, scorer, slots, columns)
        .await
        .unwrap_or(baseline)
}

#[cfg(test)]
pub(in crate::layout) fn select_from_ports(
    source: Bounds,
    target: Bounds,
    ports: [Port; 2],
    obstacles: &[Bounds],
    scorer: &Scorer,
    slots: (&[usize; 4], &[usize; 4]),
) -> Option<Vec<Point>> {
    crate::work::complete(select_from_ports_step(
        source, target, ports, obstacles, scorer, slots,
    ))
}

pub(in crate::layout) async fn select_from_ports_step(
    source: Bounds,
    target: Bounds,
    ports: [Port; 2],
    obstacles: &[Bounds],
    scorer: &Scorer,
    slots: (&[usize; 4], &[usize; 4]),
) -> Option<Vec<Point>> {
    crate::work::checkpoint().await;
    select_candidates_step(
        source,
        target,
        &ports.map(|p| p.point),
        obstacles,
        scorer,
        Some(slots),
        None,
    )
    .await
}

async fn select_candidates_step(
    source: Bounds,
    target: Bounds,
    baseline: &[Point],
    obstacles: &[Bounds],
    scorer: &Scorer,
    slots: Option<(&[usize; 4], &[usize; 4])>,
    mut columns: Option<&mut ColumnPaths>,
) -> Option<Vec<Point>> {
    crate::work::checkpoint().await;
    let offset = |bounds: Bounds, point: Point, side| {
        let horizontal = point.x > bounds.origin.x
            && point.x < bounds.right()
            && (point.y == bounds.origin.y || point.y == bounds.origin.y + bounds.height);
        let (position, extent) = if horizontal {
            (point.x.saturating_sub(bounds.origin.x), bounds.width)
        } else {
            (point.y.saturating_sub(bounds.origin.y), bounds.height)
        };
        let size = match side {
            Side::Left | Side::Right => bounds.height,
            Side::Top | Side::Bottom => bounds.width,
        };
        position.min(extent) * size / extent.max(1)
    };
    let (Some(&first), Some(&last)) = (baseline.first(), baseline.last()) else {
        return None;
    };
    let mut candidates = Vec::new();
    let mut limit = u128::MAX;
    let mut always_eligible = false;
    let mut baseline_cost = u128::MAX;
    let minimum_length = distance_bound(source, target);
    for batch in pair_batches(source, target) {
        crate::work::checkpoint().await;
        let mut pairs: Vec<_> = batch
            .into_iter()
            .map(|(rank, (a, b))| {
                let start = source.port(
                    a,
                    if on_side(source, first, a) {
                        offset(source, first, a)
                    } else {
                        slots.map_or_else(|| offset(source, first, a), |s| s.0[a as usize])
                    },
                );
                let end = target.port(
                    b,
                    if on_side(target, last, b) {
                        offset(target, last, b)
                    } else {
                        slots.map_or_else(|| offset(target, last, b), |s| s.1[b as usize])
                    },
                );
                (
                    cost_bound(start, end, [Terminal::plain(16); 2]),
                    rank,
                    start,
                    end,
                )
            })
            .collect();
        pairs.sort_by_key(|&(bound, rank, _, _)| (bound, rank));
        for (bound, rank, start, end) in pairs {
            crate::work::checkpoint().await;
            if bound > limit {
                break;
            }
            if (start.point != first && scorer.uses_endpoint(start.point))
                || (end.point != last && scorer.uses_endpoint(end.point))
            {
                continue;
            }
            if always_eligible {
                let geometric =
                    bound + extra_bends(start, end, obstacles) * super::scoring::BEND_COST;
                if geometric > limit {
                    continue;
                }
                if geometric > baseline_cost
                    && start.point.x != end.point.x
                    && start.point.y != end.point.y
                {
                    let a = start.outward(ColumnPaths::CLEARANCE);
                    let b = end.outward(ColumnPaths::CLEARANCE);
                    if scorer
                        .soft()
                        .iter()
                        .any(|m| m.crossing_bound(a, b) > limit - geometric)
                    {
                        continue;
                    }
                }
            }
            if start.point == first
                && end.point == last
                && valid_with_clearances(baseline, start, end, obstacles, [Terminal::plain(16); 2])
            {
                candidates.push((rank, baseline.to_vec(), scorer.score(baseline, &[])));
            }
            crate::work::checkpoint().await;
            for candidate in candidates_impl_step::<true>(
                start,
                end,
                obstacles,
                Some(scorer),
                [Terminal::plain(ColumnPaths::CLEARANCE); 2],
                None,
                columns.as_deref_mut(),
            )
            .await
            {
                let score = if always_eligible {
                    let Some(score) =
                        scorer.port_score(&candidate, minimum_length, baseline_cost, limit)
                    else {
                        continue;
                    };
                    score
                } else {
                    scorer.score(&candidate, &[])
                };
                if score.cost == minimum_length {
                    return Some(candidate);
                }
                candidates.push((rank, candidate, score));
            }
            if let Some((best, cost)) =
                Scorer::best_with_baseline(candidates.iter().map(|(_, _, score)| score))
            {
                baseline_cost = cost;
                limit = candidates[best].2.cost;
                always_eligible = columns.is_none()
                    && !crate::work::limited()
                    && candidates[best].2.within_detour_limits(0, minimum_length);
            }
        }
    }
    candidates.sort_by_key(|(rank, _, _)| *rank);
    let best = Scorer::best_score_index(candidates.iter().map(|(_, _, score)| score))?;
    Some(candidates.swap_remove(best).1)
}

fn on_side(bounds: Bounds, point: Point, side: Side) -> bool {
    match side {
        Side::Left => point.x == bounds.origin.x,
        Side::Right => point.x == bounds.right(),
        Side::Top => point.y == bounds.origin.y,
        Side::Bottom => point.y == bounds.origin.y + bounds.height,
    }
}

#[cfg(test)]
pub(in crate::layout) fn connect(
    start: Port,
    end: Port,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
) -> Option<Vec<Point>> {
    crate::work::complete(connect_step(start, end, obstacles, scorer))
}

pub(in crate::layout) async fn connect_step(
    start: Port,
    end: Port,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
) -> Option<Vec<Point>> {
    crate::work::checkpoint().await;
    connect_with_clearances_step(start, end, obstacles, scorer, [Terminal::plain(16); 2]).await
}

#[cfg(test)]
pub(in crate::layout) fn connect_with_clearances(
    start: Port,
    end: Port,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    terminals: [Terminal; 2],
) -> Option<Vec<Point>> {
    crate::work::complete(connect_with_clearances_step(
        start, end, obstacles, scorer, terminals,
    ))
}

pub(in crate::layout) async fn connect_with_clearances_step(
    start: Port,
    end: Port,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    terminals: [Terminal; 2],
) -> Option<Vec<Point>> {
    crate::work::checkpoint().await;
    let default_scorer = Scorer::default();
    scorer.unwrap_or(&default_scorer).choose(
        candidates_with_clearances_step(start, end, obstacles, scorer, terminals).await,
        obstacles,
    )
}

#[cfg(test)]
pub(in crate::layout) fn candidates_with_clearances(
    start: Port,
    end: Port,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    terminals: [Terminal; 2],
) -> Vec<Vec<Point>> {
    crate::work::complete(candidates_with_clearances_step(
        start, end, obstacles, scorer, terminals,
    ))
}

pub(in crate::layout) async fn candidates_with_clearances_step(
    start: Port,
    end: Port,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    terminals: [Terminal; 2],
) -> Vec<Vec<Point>> {
    crate::work::checkpoint().await;
    candidates_impl_step::<true>(start, end, obstacles, scorer, terminals, None, None).await
}

#[cfg(test)]
fn candidates_impl<const PRUNE: bool>(
    start: Port,
    end: Port,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    terminals: [Terminal; 2],
) -> Vec<Vec<Point>> {
    crate::work::complete(candidates_impl_step::<PRUNE>(
        start, end, obstacles, scorer, terminals, None, None,
    ))
}

pub(super) async fn candidates_impl_step<const PRUNE: bool>(
    start: Port,
    end: Port,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    terminals: [Terminal; 2],
    mut cache: Option<&mut search::Cache>,
    mut columns: Option<&mut ColumnPaths>,
) -> Vec<Vec<Point>> {
    crate::work::checkpoint().await;
    #[cfg(test)]
    CANDIDATE_COUNT.set(CANDIDATE_COUNT.get() + 1);
    let first = start.outward(terminals[0].clearance);
    let last = end.outward(terminals[1].clearance);
    if first == start.point
        || last == end.point
        || obstacles
            .iter()
            .any(|&b| crosses(start.point, first, b) || crosses(last, end.point, b))
    {
        return Vec::new();
    }
    let default_scorer = Scorer::default();
    let quality = scorer.unwrap_or(&default_scorer);
    let mut candidates = super::simple::candidates(start.point, end.point)
        .into_iter()
        .filter(|path| valid_with_clearances(path, start, end, obstacles, terminals))
        .collect::<Vec<_>>();
    let tracks =
        quality
            .border_axes(first, last)
            .into_iter()
            .chain(quality.peers().iter().flat_map(|peer| {
                [8, 16, 24].into_iter().flat_map(move |gap| {
                    [
                        (true, peer.origin.y.saturating_sub(gap)),
                        (true, peer.origin.y + peer.height + gap),
                    ]
                })
            }));
    for (horizontal, coordinate) in tracks {
        crate::work::checkpoint().await;
        let bends = if horizontal {
            [
                Point {
                    x: first.x,
                    y: coordinate,
                },
                Point {
                    x: last.x,
                    y: coordinate,
                },
            ]
        } else {
            [
                Point {
                    x: coordinate,
                    y: first.y,
                },
                Point {
                    x: coordinate,
                    y: last.y,
                },
            ]
        };
        let path = simplify(
            [start.point, first, bends[0], bends[1], last, end.point],
            Simplification::PreserveReversals,
        );
        if valid_with_clearances(&path, start, end, obstacles, terminals)
            && !candidates.contains(&path)
        {
            candidates.push(path);
        }
    }
    let bound = cost_bound(start, end, terminals);
    if PRUNE
        && candidates
            .iter()
            .any(|path| quality.attains_bound(path, bound))
    {
        return candidates;
    }
    let checked = candidates.len();
    let mut barriers = obstacles.to_vec();
    barriers.extend(terminal_corridors(start, end, terminals));
    for occupancy in [None, scorer]
        .into_iter()
        .take(if scorer.is_some() { 2 } else { 1 })
    {
        if PRUNE
            && occupancy.is_some()
            && candidates[checked..]
                .iter()
                .any(|path| quality.attains_bound(path, bound))
        {
            break;
        }
        crate::work::checkpoint().await;
        let middle = if let Some(paths) = columns.as_deref_mut() {
            let sides = (start.side, end.side);
            match occupancy {
                None => paths.search_step(first, last, sides, &barriers).await,
                Some(scorer) => {
                    paths
                        .gutters
                        .search_step(first, last, sides, &barriers, scorer)
                        .await
                }
            }
        } else {
            search::search_grid_step(
                first,
                last,
                &barriers,
                occupancy,
                Some((start.side, end.side)),
                false,
                cache.as_deref_mut(),
            )
            .await
        };
        if let Some(middle) = middle {
            let path = simplify(
                std::iter::once(start.point)
                    .chain(middle)
                    .chain(std::iter::once(end.point)),
                Simplification::PreserveReversals,
            );
            if valid_with_clearances(&path, start, end, obstacles, terminals) {
                candidates.push(path);
            }
        }
    }
    candidates
}

#[cfg(test)]
pub(in crate::layout) fn valid(
    path: &[Point],
    start: Port,
    end: Port,
    obstacles: &[Bounds],
) -> bool {
    valid_with_clearance(path, start, end, obstacles, 16)
}

pub(in crate::layout) fn valid_with_clearance(
    path: &[Point],
    start: Port,
    end: Port,
    obstacles: &[Bounds],
    clearance: usize,
) -> bool {
    valid_with_clearances(path, start, end, obstacles, [Terminal::plain(clearance); 2])
}

pub(in crate::layout) fn terminal_corridors(
    start: Port,
    end: Port,
    terminals: [Terminal; 2],
) -> Vec<Bounds> {
    [start, end]
        .into_iter()
        .zip(terminals)
        .filter_map(|(port, terminal)| terminal.corridor(port))
        .collect()
}

pub(in crate::layout) fn embedded_marker_fits(
    graph: &crate::model::Graph,
    layout: &crate::layout::Layout<'_>,
    node: usize,
    number: Option<usize>,
    port: Port,
) -> bool {
    let Some(number) = number else {
        return true;
    };
    let Some(parent) = crate::view::routes::owner(graph, &graph.nodes[node]) else {
        return true;
    };
    let marker = crate::layout::relationship_markers::bounds(number, port);
    let bounds = layout.bounds[parent];
    marker.origin.x >= bounds.origin.x + 4
        && marker.right() + 4 <= bounds.right()
        && marker.origin.y >= bounds.origin.y + layout.header_heights[parent] + 4
        && marker.origin.y + marker.height + 28 <= bounds.origin.y + bounds.height
}

pub(in crate::layout) fn valid_with_clearances(
    path: &[Point],
    start: Port,
    end: Port,
    obstacles: &[Bounds],
    terminals: [Terminal; 2],
) -> bool {
    let forward = |port: Port, other: Point| match port.side {
        Side::Left => other.y == port.point.y && other.x < port.point.x,
        Side::Right => other.y == port.point.y && other.x > port.point.x,
        Side::Top => other.x == port.point.x && other.y < port.point.y,
        Side::Bottom => other.x == port.point.x && other.y > port.point.y,
    };
    let corridors = [terminals[0].corridor(start), terminals[1].corridor(end)];
    path.len() >= 2
        && path[0] == start.point
        && path[path.len() - 1] == end.point
        && forward(start, path[1])
        && forward(end, path[path.len() - 2])
        && (path.len() == 2
            || (start.point.x.abs_diff(path[1].x) + start.point.y.abs_diff(path[1].y)
                >= terminals[0].clearance
                && end.point.x.abs_diff(path[path.len() - 2].x)
                    + end.point.y.abs_diff(path[path.len() - 2].y)
                    >= terminals[1].clearance))
        && (path.len() != 2
            || terminals.iter().all(|terminal| terminal.span == 0)
            || start.point.x.abs_diff(end.point.x) + start.point.y.abs_diff(end.point.y)
                >= terminals.iter().map(|terminal| terminal.clearance).sum())
        && path.windows(2).enumerate().all(|(index, p)| {
            (p[0].x == p[1].x || p[0].y == p[1].y)
                && obstacles.iter().all(|&b| !crosses(p[0], p[1], b))
                && corridors.iter().enumerate().all(|(endpoint, corridor)| {
                    (endpoint == 0 && index == 0)
                        || (endpoint == 1 && index + 2 == path.len())
                        || corridor.is_none_or(|bounds| !crosses(p[0], p[1], bounds))
                })
        })
}

#[cfg(test)]
#[path = "../../../tests/unit/layout/routing_shared/ports.rs"]
mod tests;
