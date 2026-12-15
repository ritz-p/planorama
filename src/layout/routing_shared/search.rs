use super::{Bounds, Point, Scorer};
mod cache;
pub(super) use cache::Cache;
mod costs;
mod estimate;
mod frontier;
mod labels;
mod obstacles;
mod occlusion;
use super::scoring::BEND_COST;
use crate::layout::Side;

#[cfg(test)]
std::thread_local! {
    pub(in crate::layout) static GRID_SEARCH_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(in crate::layout) static GRID_POINT_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
#[path = "../../../tests/unit/layout/containers/search.rs"]
mod tests;

#[cfg(test)]
pub(in crate::layout) fn find_path(
    start: Point,
    end: Point,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
) -> Vec<Point> {
    crate::work::complete(find_path_step(start, end, obstacles, scorer))
}

pub(in crate::layout) async fn find_path_step(
    start: Point,
    end: Point,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
) -> Vec<Point> {
    crate::work::checkpoint().await;
    search_step(
        start,
        end,
        obstacles,
        scorer,
        Some((Side::Right, Side::Right)),
    )
    .await
    .expect("nested layout leaves routing corridors around every card")
}

pub(in crate::layout) fn to_margin(start: Point, end: Point, obstacles: &[Bounds]) -> Vec<Point> {
    search(start, end, obstacles, None, None).expect("state margin is reachable")
}

pub(super) fn search(
    start: Point,
    end: Point,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    ports: Option<(Side, Side)>,
) -> Option<Vec<Point>> {
    crate::work::complete(search_step(start, end, obstacles, scorer, ports))
}

pub(super) async fn search_step(
    start: Point,
    end: Point,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    ports: Option<(Side, Side)>,
) -> Option<Vec<Point>> {
    crate::work::checkpoint().await;
    search_grid_step(start, end, obstacles, scorer, ports, false, None).await
}

#[cfg(test)]
pub(in crate::layout) fn shortest(
    start: Point,
    end: Point,
    obstacles: &[Bounds],
    ports: (Side, Side),
) -> Option<Vec<Point>> {
    search_grid(start, end, obstacles, None, Some(ports), true)
}

#[cfg(test)]
fn search_grid(
    start: Point,
    end: Point,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    ports: Option<(Side, Side)>,
    exact: bool,
) -> Option<Vec<Point>> {
    crate::work::complete(search_grid_step(
        start, end, obstacles, scorer, ports, exact, None,
    ))
}

pub(super) async fn search_grid_step(
    start: Point,
    end: Point,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    ports: Option<(Side, Side)>,
    exact: bool,
    cache: Option<&mut Cache>,
) -> Option<Vec<Point>> {
    if scorer.is_none() && !crate::work::limited() {
        if let Some(cache) = cache {
            return cache
                .unscored_step(start, end, obstacles, ports, exact)
                .await;
        }
    }
    traverse_step(start, end, obstacles, scorer, ports, exact, cache).await
}

async fn traverse_step(
    start: Point,
    end: Point,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    ports: Option<(Side, Side)>,
    exact: bool,
    cache: Option<&mut Cache>,
) -> Option<Vec<Point>> {
    crate::work::checkpoint().await;
    let mut xs = vec![start.x, end.x];
    let mut ys = vec![start.y, end.y];
    for &(horizontal, coordinate) in scorer.into_iter().flat_map(|s| &s.routing_axes) {
        crate::work::checkpoint().await;
        if horizontal {
            ys.push(coordinate);
        } else {
            xs.push(coordinate);
        }
    }
    for (horizontal, coordinate) in scorer.into_iter().flat_map(|s| s.border_axes(start, end)) {
        crate::work::checkpoint().await;
        if horizontal {
            ys.push(coordinate);
        } else {
            xs.push(coordinate);
        }
    }
    for bounds in obstacles
        .iter()
        .chain(scorer.into_iter().flat_map(|s| s.soft()).map(|o| &o.bounds))
    {
        if exact {
            xs.extend([bounds.origin.x, bounds.right()]);
            ys.extend([bounds.origin.y, bounds.origin.y + bounds.height]);
        }
        for clearance in if scorer.is_some() {
            crate::work::checkpoint().await;
            &[8, 16, 24][..]
        } else {
            &[16][..]
        } {
            xs.extend([
                bounds.origin.x.saturating_sub(*clearance),
                bounds.right() + clearance,
            ]);
            ys.extend([
                bounds.origin.y.saturating_sub(*clearance),
                bounds.origin.y + bounds.height + clearance,
            ]);
        }
    }
    xs.sort_unstable();
    xs.dedup();
    ys.sort_unstable();
    ys.dedup();
    crate::generation::budget::Limit::Routing
        .check(xs.len().saturating_mul(ys.len()), 131_072)
        .await;
    crate::work::search_work(xs.len().saturating_mul(ys.len())).await;
    crate::work::check_memory(
        (xs.len() as u64)
            .saturating_mul(ys.len() as u64)
            .saturating_mul(256),
    )
    .await;
    crate::work::checkpoint().await;
    #[cfg(test)]
    GRID_POINT_COUNT.set(xs.len() * ys.len());
    let reuse = cache
        .zip(scorer)
        .filter(|_| !crate::work::limited())
        .map(|(cache, scorer)| {
            (
                cache,
                cache::Request {
                    start,
                    end,
                    ports,
                    obstacles,
                    scorer,
                    xs: &xs,
                    ys: &ys,
                },
            )
        });
    if let Some((cache, request)) = &reuse {
        if let Some(path) = cache.lookup(request) {
            return Some(path);
        }
    }
    #[cfg(test)]
    GRID_SEARCH_COUNT.set(GRID_SEARCH_COUNT.get() + 1);
    let grid = SearchGrid {
        xs: &xs,
        ys: &ys,
        clipped: [false; 4],
    };
    let local = if scorer.is_some() && !crate::work::limited() {
        grid.local(start, end)
    } else {
        None
    };
    let mut visited = [start; 2];
    for region in local.into_iter().chain([grid]) {
        if let Some((path, cost)) = route_step(
            region,
            start,
            end,
            obstacles,
            scorer,
            ports,
            reuse.as_ref().map(|_| &mut visited),
        )
        .await
        {
            if let Some((cache, request)) = reuse {
                cache.insert(request, &path, cost, visited);
            }
            return Some(path);
        }
    }
    None
}

struct SearchGrid<'a> {
    xs: &'a [usize],
    ys: &'a [usize],
    clipped: [bool; 4],
}

impl<'a> SearchGrid<'a> {
    fn use_coarse_bounds(&self, scorer: &Scorer) -> bool {
        !crate::work::limited()
            && self.xs.len() * self.ys.len() >= 4096
            && (!scorer.soft().is_empty()
                || self.ys.len().max(self.xs.len()) / self.xs.len().min(self.ys.len()) >= 4)
    }

    fn local(&self, start: Point, end: Point) -> Option<SearchGrid<'a>> {
        const MARGIN: usize = 384;
        let axis = |values: &[usize], a: usize, b: usize| {
            let low = a.min(b).saturating_sub(MARGIN);
            let high = a.max(b).saturating_add(MARGIN);
            let first = values.partition_point(|&v| v < low).saturating_sub(1);
            let last = (values.partition_point(|&v| v <= high) + 1).min(values.len());
            first..last
        };
        let x = axis(self.xs, start.x, end.x);
        let y = axis(self.ys, start.y, end.y);
        let full = self.xs.len() * self.ys.len();
        (full >= 4096 && x.len() * y.len() <= full / 2).then(|| SearchGrid {
            clipped: [
                x.start > 0,
                x.end < self.xs.len(),
                y.start > 0,
                y.end < self.ys.len(),
            ],
            xs: &self.xs[x],
            ys: &self.ys[y],
        })
    }

    fn minimum_exit_detour(&self, a: Point, end: Point) -> u128 {
        let [left, right, top, bottom] = self.clipped;
        let mut gap = usize::MAX;
        if left {
            gap = gap.min(a.x.min(end.x) - self.xs[0]);
        }
        if right {
            gap = gap.min(self.xs[self.xs.len() - 1] - a.x.max(end.x));
        }
        if top {
            gap = gap.min(a.y.min(end.y) - self.ys[0]);
        }
        if bottom {
            gap = gap.min(self.ys[self.ys.len() - 1] - a.y.max(end.y));
        }
        2 * gap as u128
    }

    fn touches_cut(&self, x: usize, y: usize) -> bool {
        let [left, right, top, bottom] = self.clipped;
        (left && x == 0)
            || (right && x + 1 == self.xs.len())
            || (top && y == 0)
            || (bottom && y + 1 == self.ys.len())
    }
}

async fn route_step(
    grid: SearchGrid<'_>,
    start: Point,
    end: Point,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    ports: Option<(Side, Side)>,
    visited: Option<&mut [Point; 2]>,
) -> Option<(Vec<Point>, u128)> {
    if crate::work::unlimited() {
        route_grid::<false>(grid, start, end, obstacles, scorer, ports, visited).await
    } else {
        route_grid::<true>(grid, start, end, obstacles, scorer, ports, visited).await
    }
}

fn approach_costs(
    grid: &SearchGrid<'_>,
    last: usize,
    side: Option<Side>,
    final_direction: usize,
    blocked: &obstacles::Grid,
    costs: &mut costs::Grid<'_>,
) -> [u32; 4] {
    let (xs, ys) = (grid.xs, grid.ys);
    let end = Point {
        x: xs[last % xs.len()],
        y: ys[last / xs.len()],
    };
    let x = last % xs.len();
    let y = last / xs.len();
    [
        (x.wrapping_sub(1), y),
        (x + 1, y),
        (x, y.wrapping_sub(1)),
        (x, y + 1),
    ]
    .map(|(nx, ny)| {
        if nx >= xs.len() || ny >= ys.len() {
            return u32::MAX;
        }
        let from = ny * xs.len() + nx;
        let a = Point {
            x: xs[nx],
            y: ys[ny],
        };
        if blocked.blocks(from, last) || side.is_some_and(|side| reverses(side, end, a)) {
            return u32::MAX;
        }
        let horizontal = ny == y;
        let charge = costs.segment(from, last, a, end).saturating_add(
            if horizontal == (final_direction == 1) {
                costs.junction(last, end, horizontal)
            } else {
                0
            },
        );
        u32::try_from(charge).unwrap_or(u32::MAX)
    })
}

async fn route_grid<const COOPERATIVE: bool>(
    grid: SearchGrid<'_>,
    start: Point,
    end: Point,
    obstacles: &[Bounds],
    scorer: Option<&Scorer>,
    ports: Option<(Side, Side)>,
    visited: Option<&mut [Point; 2]>,
) -> Option<(Vec<Point>, u128)> {
    let (xs, ys) = (grid.xs, grid.ys);
    let blocked = obstacles::Grid::new_step(xs, ys, obstacles).await;
    if COOPERATIVE {
        crate::work::checkpoint().await;
    }
    let index =
        |p: Point| ys.binary_search(&p.y).unwrap() * xs.len() + xs.binary_search(&p.x).unwrap();
    let point = |i: usize| Point {
        x: xs[i % xs.len()],
        y: ys[i / xs.len()],
    };
    let (first, last) = (index(start), index(end));
    let (initial_direction, final_direction) = directions(ports);
    let mut costs = if let Some(scorer) = scorer {
        Some(costs::Grid::new_step(xs, ys, scorer).await)
    } else {
        None
    };
    let full = !crate::work::limited() && grid.clipped == [false; 4];
    let coarse = scorer.is_some_and(|scorer| grid.use_coarse_bounds(scorer));
    let coarse_bounds = costs.as_mut().filter(|_| coarse).map(|costs| {
        let penalties = approach_costs(
            &grid,
            last,
            ports.map(|(_, target)| target),
            final_direction,
            &blocked,
            costs,
        );
        estimate::Estimate::new(
            &grid,
            first,
            last,
            final_direction,
            Some(penalties),
            &blocked,
            &costs.occlusion,
        )
    });
    let bend_bounds =
        (full && !coarse && scorer.is_some()).then(|| blocked.bend_bounds(last, final_direction));
    let mut labels = labels::Labels::new_step(xs.len() * ys.len() * 2).await;
    let state_index = |node: usize, direction: usize| node * 2 + (direction - 1);
    let initial = state_index(first, initial_direction);
    let mut queue = frontier::Frontier::new(initial);
    let prune = !crate::work::limited() && scorer.is_some();
    labels.set(initial, 0, usize::MAX);
    let mut low = [first % xs.len(), first / xs.len()];
    let mut high = low;
    let mut final_state = None;
    while let Some((distance, state)) = queue.pop() {
        if COOPERATIVE {
            crate::work::search_work(1).await;
            crate::work::checkpoint().await;
        }
        let (current, direction) = (state / 2, state % 2 + 1);
        if distance != labels.distance(state) {
            continue;
        }
        if current == last {
            final_state = Some(state);
            break;
        }
        let (x, y) = (current % xs.len(), current / xs.len());
        if visited.is_some() {
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
        }
        if grid.touches_cut(x, y) {
            return None;
        }
        let a = Point { x: xs[x], y: ys[y] };
        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx >= xs.len() || ny >= ys.len() {
                continue;
            }
            if COOPERATIVE {
                crate::work::checkpoint().await;
            }
            let next = ny * xs.len() + nx;
            let b = Point {
                x: xs[nx],
                y: ys[ny],
            };
            if ports.is_some_and(|(source, target)| {
                (current == first && reverses(source, a, b))
                    || (next == last && reverses(target, b, a))
            }) {
                continue;
            }
            if blocked.blocks(current, next) {
                continue;
            }
            let next_direction = if a.y == b.y { 1 } else { 2 };
            let next_state = state_index(next, next_direction);
            let turns = if costs.is_some() {
                u128::from(direction != next_direction)
                    + u128::from(next == last && next_direction != final_direction)
            } else {
                0
            };
            let base = distance
                + a.x.abs_diff(b.x) as u128
                + a.y.abs_diff(b.y) as u128
                + turns * BEND_COST;
            if base > labels.distance(next_state) {
                continue;
            }
            let penalty = costs.as_mut().map_or(0, |costs| {
                costs.segment(current, next, a, b)
                    + if direction == next_direction {
                        costs.junction(current, a, next_direction == 1)
                    } else {
                        0
                    }
                    + if next == last && next_direction == final_direction {
                        costs.junction(next, b, final_direction == 1)
                    } else {
                        0
                    }
            });
            let candidate = base + penalty;
            if candidate == labels.distance(next_state) {
                let old = labels.previous(next_state);
                if old != usize::MAX && (distance, state) < (labels.distance(old), old) {
                    labels.set(next_state, candidate, state);
                }
                continue;
            }
            if candidate < labels.distance(next_state) {
                if prune
                    && next != last
                    && candidate.saturating_sub(labels.distance(next_state ^ 1)) >= BEND_COST
                    && costs.as_mut().is_some_and(|grid| {
                        grid.junction(next, b, next_direction == 2) <= 2 * BEND_COST
                    })
                {
                    continue;
                }
                labels.set(next_state, candidate, state);
                if COOPERATIVE {
                    queue.check_capacity().await;
                }
                let estimate = candidate
                    + match (&coarse_bounds, &bend_bounds) {
                        (Some(table), _) if next != last => {
                            let inside = b.x.abs_diff(end.x) as u128
                                + b.y.abs_diff(end.y) as u128
                                + table.get(nx, ny, next_direction);
                            if full {
                                inside
                            } else {
                                inside.min(
                                    grid.minimum_exit_detour(b, end)
                                        + remaining_cost(
                                            b,
                                            end,
                                            next_direction,
                                            final_direction,
                                            true,
                                        ),
                                )
                            }
                        }
                        (_, Some(bounds)) if next != last => {
                            b.x.abs_diff(end.x) as u128
                                + b.y.abs_diff(end.y) as u128
                                + u128::from(bounds[next][next_direction - 1]) * BEND_COST
                        }
                        _ => remaining_cost(
                            b,
                            end,
                            next_direction,
                            final_direction,
                            scorer.is_some(),
                        ),
                    };
                queue.push(estimate, candidate, next_state);
            }
        }
    }
    let mut state = final_state?;
    let cost = labels.distance(state);
    if let Some(bounds) = visited {
        if coarse {
            let (x, y) = (last % xs.len(), last / xs.len());
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
        }
        bounds[0] = Point {
            x: xs[low[0].saturating_sub(1)],
            y: ys[low[1].saturating_sub(1)],
        };
        bounds[1] = Point {
            x: xs[(high[0] + 1).min(xs.len() - 1)],
            y: ys[(high[1] + 1).min(ys.len() - 1)],
        };
    }
    let mut path = vec![end];
    while state != initial {
        if COOPERATIVE {
            crate::work::checkpoint().await;
        }
        state = labels.previous(state);
        path.push(point(state / 2));
    }
    path.reverse();
    Some((
        super::simplify(path, super::Simplification::CollapseCollinear),
        cost,
    ))
}

fn directions(ports: Option<(Side, Side)>) -> (usize, usize) {
    let direction = |side| match side {
        Side::Left | Side::Right => 1,
        Side::Top | Side::Bottom => 2,
    };

    ports.map_or((1, 1), |(a, b)| (direction(a), direction(b)))
}

fn remaining_cost(
    a: Point,
    end: Point,
    direction: usize,
    final_direction: usize,
    scored: bool,
) -> u128 {
    let dx = a.x.abs_diff(end.x);
    let dy = a.y.abs_diff(end.y);
    let turns = match (dx, dy) {
        (0, 0) => 0,
        (_, _) if !scored => 0,
        (0, _) => u128::from(direction != 2) + u128::from(final_direction != 2),
        (_, 0) => u128::from(direction != 1) + u128::from(final_direction != 1),
        _ => 1 + u128::from(direction == final_direction),
    };
    dx as u128 + dy as u128 + turns * BEND_COST
}

fn reverses(side: Side, a: Point, b: Point) -> bool {
    match side {
        Side::Right => b.x < a.x,
        Side::Left => b.x > a.x,
        Side::Bottom => b.y < a.y,
        Side::Top => b.y > a.y,
    }
}
