use super::{BEND_COST, SearchGrid, obstacles, occlusion};

#[derive(Default)]
struct RadixQueue {
    base: u32,
    bins: [Vec<(u32, usize)>; 32],
    ready: Vec<(u32, usize)>,
    occupied: u32,
}

impl RadixQueue {
    fn push(&mut self, cost: u32, state: usize) {
        debug_assert!(cost >= self.base);
        if cost == self.base {
            self.ready.push((cost, state));
        } else {
            let bit = (cost ^ self.base).ilog2();
            self.bins[bit as usize].push((cost, state));
            self.occupied |= 1 << bit;
        }
    }

    fn pop(&mut self) -> Option<(u32, usize)> {
        if self.ready.is_empty() && self.occupied != 0 {
            let first = self.occupied.trailing_zeros() as usize;
            self.occupied &= self.occupied - 1;
            let mut items = std::mem::take(&mut self.bins[first]);
            self.base = items.iter().map(|p| p.0).min().unwrap();
            for (cost, state) in items.drain(..) {
                self.push(cost, state);
            }
            self.bins[first] = items;
        }
        self.ready.pop()
    }
}

enum Refinement<'a> {
    Dense(&'a occlusion::Grid),
    Sparse,
}

struct Axis<'a> {
    coordinates: &'a [usize],
    cuts: Vec<usize>,
    group: Vec<usize>,
    stride: usize,
    target: usize,
    clipped: [bool; 2],
}

impl<'a> Axis<'a> {
    fn new(
        coordinates: &'a [usize],
        stride: usize,
        target: usize,
        clipped: [bool; 2],
        window: usize,
        refinement: Option<Refinement<'_>>,
    ) -> Self {
        let mut cuts = vec![0];
        let mut extra = Vec::new();
        for first in (0..coordinates.len() - 1).step_by(window) {
            let end = (first + window).min(coordinates.len() - 1);
            if let Some(gap) = (first..end).max_by_key(|&i| coordinates[i + 1] - coordinates[i]) {
                cuts.push(gap + 1);
                if let Some(refinement) = &refinement {
                    for i in first..end {
                        if i == gap {
                            continue;
                        }
                        let span = coordinates[i + 1] - coordinates[i];
                        let split = match refinement {
                            Refinement::Dense(mask) => {
                                span >= 4 || mask.line_changes_at(stride != 1, i)
                            }
                            Refinement::Sparse => span >= 32,
                        };
                        if split {
                            extra.push(i + 1);
                        }
                    }
                }
            }
        }
        let budget = if matches!(refinement, Some(Refinement::Dense(_))) {
            2
        } else {
            1
        };
        if extra.len() <= budget * cuts.len() {
            cuts.extend(extra);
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
            clipped,
        }
    }

    fn round_trip(&self, cut: usize) -> u32 {
        let width = self.coordinates[cut] - self.coordinates[cut - 1];
        u32::try_from(width).unwrap_or(u32::MAX).saturating_mul(2)
    }

    fn detours(&self, source: usize) -> Vec<u32> {
        let mut costs = vec![0u32; self.cuts.len() - 1];
        let low = self.group[source.min(self.target)];
        let high = self.group[source.max(self.target)];
        for i in (0..low).rev() {
            costs[i] = costs[i + 1].saturating_add(self.round_trip(self.cuts[i + 1]));
        }
        for i in high + 1..costs.len() {
            costs[i] = costs[i - 1].saturating_add(self.round_trip(self.cuts[i]));
        }
        costs
    }

    fn crossing(
        &self,
        cut: usize,
        across: &Axis,
        line: usize,
        blocked: &obstacles::Grid,
        occlusion: &occlusion::Grid,
    ) -> u32 {
        let outside = (line == 0 && across.clipped[0])
            || (line + 2 == across.cuts.len() && across.clipped[1]);
        let mut minimum = u32::MAX;
        if outside {
            minimum = 0;
        } else {
            for k in across.cuts[line]..across.cuts[line + 1] {
                let a = (cut - 1) * self.stride + k * across.stride;
                let b = a + self.stride;
                if !blocked.blocks(a, b) {
                    let penalty = occlusion.crossing_cost(self.stride == 1, k, cut - 1);
                    minimum = minimum.min(penalty);
                    if minimum == 0 {
                        break;
                    }
                }
            }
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
    pub(super) fn windows(width: usize, height: usize, masked: bool) -> [usize; 2] {
        if !masked {
            return [6, 6];
        }
        if width * height < 512 * 1024 {
            return [4, 4];
        }
        if width >= 12 && height >= 2 * width {
            [12, 3]
        } else if height >= 12 && width >= 2 * height {
            [3, 12]
        } else {
            [6, 6]
        }
    }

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
        let [left, right, top, bottom] = grid.clipped;
        let height = grid.ys.len();
        let [horizontal, vertical] = Self::windows(width, height, !occlusion.is_empty());
        let focus = !occlusion.is_empty() && width > 1 && height > 1;
        let refine = focus
            && width * height >= 128 * 1024
            && width.min(height) >= 12
            && width.max(height) >= 2 * width.min(height);
        let refinement = |dense| {
            refine.then_some(if dense {
                Refinement::Dense(occlusion)
            } else {
                Refinement::Sparse
            })
        };
        let x = Axis::new(
            grid.xs,
            1,
            last % width,
            [left, right],
            horizontal,
            refinement(width > height),
        );
        let y = Axis::new(
            grid.ys,
            width,
            last / width,
            [top, bottom],
            vertical,
            refinement(height > width),
        );
        let slack = if focus { 8 } else { 2 } * BEND_COST as u32;
        let columns = x.cuts.len() - 1;
        let cell = |node: usize| y.group[node / width] * columns + x.group[node % width];
        let origin = cell(first);
        let target = cell(last) * 2 + final_direction - 1;
        let mut extra = vec![u32::MAX; columns * (y.cuts.len() - 1) * 2];
        let mut limit = u32::MAX;
        let mut queue = RadixQueue::default();
        extra[target] = 0;
        queue.push(0, target);
        while let Some((cost, state)) = queue.pop() {
            if cost >= limit {
                break;
            }
            if extra[state] != cost {
                continue;
            }
            let settle = |at: usize, limit: &mut u32, extra: &mut [u32], queue: &mut RadixQueue| {
                if at / 2 == origin {
                    *limit = (*limit).min(cost.saturating_add(slack));
                }
                let turned = cost.saturating_add(BEND_COST as u32);
                if turned < *limit && turned < extra[at ^ 1] {
                    extra[at ^ 1] = turned;
                    queue.push(turned, at ^ 1);
                }
            };
            settle(state, &mut limit, &mut extra, &mut queue);
            let column = state / 2 % columns;
            let row = state / 2 / columns;
            let (along, across, index, line, step, source) = if state % 2 == 0 {
                (&x, &y, column, row, 2, first % width)
            } else {
                (&y, &x, row, column, 2 * columns, first / width)
            };
            for from_high in [false, true] {
                let mut at = state;
                let mut boundary = index + usize::from(from_high);
                loop {
                    let cut = along.cuts[boundary];
                    if cut == 0 || cut == along.coordinates.len() {
                        break;
                    }
                    let to = if from_high { at + step } else { at - step };
                    if extra[to] <= cost {
                        break;
                    }
                    let detour = if focus {
                        from_high == (cut > source)
                    } else {
                        from_high == (cut <= along.target)
                    };
                    let lower = cost.saturating_add(if detour { along.round_trip(cut) } else { 0 });
                    let ceiling = extra[to].min(limit);
                    if lower >= ceiling {
                        break;
                    }
                    let delta = if let Some(penalties) = approach.filter(|_| at / 2 == target / 2) {
                        penalties[2 * (state % 2) + usize::from(from_high)]
                    } else {
                        along.crossing(cut, across, line, blocked, occlusion)
                    };
                    let candidate = lower.saturating_add(delta);
                    if candidate >= ceiling {
                        break;
                    }
                    extra[to] = candidate;
                    if candidate != cost {
                        queue.push(candidate, to);
                        break;
                    }
                    settle(to, &mut limit, &mut extra, &mut queue);
                    at = to;
                    if from_high {
                        boundary += 1;
                    } else {
                        boundary -= 1;
                    }
                }
            }
        }
        if focus {
            let dx = x.detours(first % width);
            let dy = y.detours(first / width);
            for (line, row) in extra.chunks_exact_mut(columns * 2).zip(dy) {
                for (pair, &column) in line.chunks_exact_mut(2).zip(&dx) {
                    let detour = row.saturating_add(column);
                    for cost in pair {
                        *cost = (*cost).min(limit).saturating_sub(detour);
                    }
                }
            }
        } else {
            for cost in &mut extra {
                *cost = (*cost).min(limit);
            }
        }
        Self {
            columns,
            x: x.group,
            y: y.group,
            extra,
        }
    }
}
