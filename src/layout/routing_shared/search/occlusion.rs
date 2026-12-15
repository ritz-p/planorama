use crate::layout::routing_shared::scoring::Occluder;

#[derive(Default)]
struct Lines {
    offsets: Vec<usize>,
    costs: Vec<u128>,
}

pub(super) struct Grid {
    horizontal: Lines,
    vertical: Lines,
    columns: usize,
}

impl Grid {
    #[cfg(test)]
    pub fn new(xs: &[usize], ys: &[usize], obstacles: &[Occluder]) -> Self {
        crate::work::complete(Self::new_step(xs, ys, obstacles))
    }

    pub async fn new_step(xs: &[usize], ys: &[usize], bounds: &[Occluder]) -> Self {
        if bounds.is_empty() {
            return Self {
                horizontal: Lines::default(),
                vertical: Lines::default(),
                columns: xs.len(),
            };
        }
        Self {
            horizontal: Self::scan(xs, ys, bounds, true).await,
            vertical: Self::scan(ys, xs, bounds, false).await,
            columns: xs.len(),
        }
    }

    async fn scan(
        along: &[usize],
        across: &[usize],
        bounds: &[Occluder],
        horizontal: bool,
    ) -> Lines {
        let capacity = across
            .len()
            .min(bounds.len().saturating_mul(2).saturating_add(1));
        let mut costs = crate::work::filled_vec(0, along.len() * capacity).await;
        let mut offsets = crate::work::filled_vec(0, across.len()).await;
        let mut offset = 0;
        for (line, &coordinate) in across.iter().enumerate() {
            crate::work::checkpoint().await;
            let previous = offset;
            for frame in bounds {
                let (low, high, start, end) = if horizontal {
                    (
                        frame.origin.y,
                        frame.origin.y + frame.height,
                        frame.origin.x,
                        frame.right(),
                    )
                } else {
                    (
                        frame.origin.x,
                        frame.right(),
                        frame.origin.y,
                        frame.origin.y + frame.height,
                    )
                };
                let inside = |x| low < x && x < high;
                let active = inside(coordinate);
                if active == (line > 0 && inside(across[line - 1])) {
                    continue;
                }
                if line > 0 && offset == previous {
                    offset += along.len();
                    costs.copy_within(previous..offset, offset);
                }
                let first = along.partition_point(|&p| p <= start).saturating_sub(1);
                let last = along.partition_point(|&p| p < end);
                for i in first..last.min(along.len().saturating_sub(1)) {
                    let from = along[i].max(start);
                    let to = along[i + 1].min(end);
                    let length = match frame.step {
                        1 => to - from,
                        2 => to / 2 - from / 2,
                        step => to / step - from / step,
                    };
                    let delta = length as u128 * frame.cost;
                    let cell = &mut costs[offset + i];
                    if active {
                        *cell += delta;
                    } else {
                        *cell -= delta;
                    }
                }
            }
            offsets[line] = offset;
        }
        Lines { offsets, costs }
    }

    #[inline]
    pub fn cost(&self, from: usize, to: usize) -> u128 {
        if self.horizontal.offsets.is_empty() {
            return 0;
        }
        let node = from.min(to);
        let (x, y) = (node % self.columns, node / self.columns);
        if from.abs_diff(to) == 1 && self.columns > 1 {
            self.horizontal.costs[self.horizontal.offsets[y] + x]
        } else {
            self.vertical.costs[self.vertical.offsets[x] + y]
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/layout/routing_shared/search/occlusion.rs"]
mod tests;
