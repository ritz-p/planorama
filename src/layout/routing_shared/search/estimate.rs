use super::{BEND_COST, SearchGrid, obstacles, occlusion};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

struct Axis<'a> {
    coordinates: &'a [usize],
    cuts: Vec<usize>,
    group: Vec<usize>,
    stride: usize,
    target: usize,
}

impl<'a> Axis<'a> {
    fn new(coordinates: &'a [usize], stride: usize, target: usize) -> Self {
        const WINDOW: usize = 6;
        let mut cuts = vec![0];
        for first in (0..coordinates.len() - 1).step_by(WINDOW) {
            let end = (first + WINDOW).min(coordinates.len() - 1);
            if let Some(gap) = (first..end).max_by_key(|&i| coordinates[i + 1] - coordinates[i]) {
                cuts.push(gap + 1);
            }
        }
        for cut in target.max(1)..=(target + 1).min(coordinates.len() - 1) {
            cuts.push(cut);
        }
        cuts.sort_unstable();
        cuts.dedup();
        cuts.push(coordinates.len());
        let mut group = vec![0; coordinates.len()];
        for (i, span) in cuts.windows(2).enumerate() {
            group[span[0]..span[1]].fill(i);
        }
        Self {
            coordinates,
            cuts,
            group,
            stride,
            target,
        }
    }

    fn crossing(
        &self,
        cut: usize,
        from_high: bool,
        across: &Axis,
        line: usize,
        blocked: &obstacles::Grid,
        occlusion: &occlusion::Grid,
    ) -> u32 {
        let mut minimum = u32::MAX;
        for k in across.cuts[line]..across.cuts[line + 1] {
            let a = (cut - 1) * self.stride + k * across.stride;
            let b = a + self.stride;
            if !blocked.blocks(a, b) {
                let penalty = u32::try_from(occlusion.cost(a, b)).unwrap_or(u32::MAX);
                minimum = minimum.min(penalty);
                if minimum == 0 {
                    break;
                }
            }
        }
        if from_high == (cut <= self.target) {
            let width = self.coordinates[cut] - self.coordinates[cut - 1];
            let extra = u32::try_from(width).unwrap_or(u32::MAX).saturating_mul(2);
            minimum = minimum.saturating_add(extra);
        }
        minimum
    }
}

pub(super) struct Estimate {
    columns: usize,
    x: Vec<usize>,
    y: Vec<usize>,
    extra: Vec<u32>,
}

impl Estimate {
    #[inline]
    pub fn get(&self, x: usize, y: usize, direction: usize) -> u128 {
        let cell = self.y[y] * self.columns + self.x[x];
        self.extra[2 * cell + direction - 1] as u128
    }

    pub fn new(
        grid: &SearchGrid<'_>,
        first: usize,
        last: usize,
        final_direction: usize,
        approach: Option<[u32; 4]>,
        blocked: &obstacles::Grid,
        occlusion: &occlusion::Grid,
    ) -> Self {
        let width = grid.xs.len();
        let x = Axis::new(grid.xs, 1, last % width);
        let y = Axis::new(grid.ys, width, last / width);
        let columns = x.cuts.len() - 1;
        let cell = |node: usize| y.group[node / width] * columns + x.group[node % width];
        let origin = cell(first);
        let target = cell(last) * 2 + final_direction - 1;
        let mut extra = vec![u32::MAX; columns * (y.cuts.len() - 1) * 2];
        let mut limit = u32::MAX;
        let mut queue = BinaryHeap::new();
        let mut same_cost = Vec::new();
        extra[target] = 0;
        queue.push(Reverse((0u32, target)));
        while let Some(Reverse((cost, state))) = same_cost.pop().or_else(|| queue.pop()) {
            if cost >= limit {
                break;
            }
            if extra[state] != cost {
                continue;
            }
            if state / 2 == origin {
                limit = limit.min(cost.saturating_add(2 * BEND_COST as u32));
            }
            let mut relax = |to: usize, delta: u32| {
                let candidate = cost.saturating_add(delta);
                if candidate < extra[to] {
                    extra[to] = candidate;
                    if candidate == cost {
                        same_cost.push(Reverse((candidate, to)));
                    } else {
                        queue.push(Reverse((candidate, to)));
                    }
                }
            };
            relax(state ^ 1, BEND_COST as u32);
            let column = state / 2 % columns;
            let row = state / 2 / columns;
            let (along, across, index, line, step) = if state % 2 == 0 {
                (&x, &y, column, row, 2)
            } else {
                (&y, &x, row, column, 2 * columns)
            };
            for from_high in [false, true] {
                let cut = along.cuts[index + usize::from(from_high)];
                if cut == 0 || cut == along.coordinates.len() {
                    continue;
                }
                let delta = if let Some(penalties) = approach.filter(|_| state / 2 == target / 2) {
                    penalties[2 * (state % 2) + usize::from(from_high)]
                } else {
                    along.crossing(cut, from_high, across, line, blocked, occlusion)
                };
                relax(
                    if from_high {
                        state + step
                    } else {
                        state - step
                    },
                    delta,
                );
            }
        }
        for cost in &mut extra {
            *cost = (*cost).min(limit);
        }
        Self {
            columns,
            x: x.group,
            y: y.group,
            extra,
        }
    }
}
