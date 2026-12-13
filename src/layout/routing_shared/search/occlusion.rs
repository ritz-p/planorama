use crate::layout::routing_shared::scoring::Occluder;

pub(super) struct Grid {
    horizontal: Vec<u128>,
    vertical: Vec<u128>,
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
                horizontal: Vec::new(),
                vertical: Vec::new(),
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
    ) -> Vec<u128> {
        let mut costs = crate::work::filled_vec(0, along.len() * across.len()).await;
        let (stride, pitch) = if horizontal {
            (1, along.len())
        } else {
            (across.len(), 1)
        };
        for (line, &coordinate) in across.iter().enumerate() {
            crate::work::checkpoint().await;
            let offset = line * pitch;
            if line > 0 {
                for i in 0..along.len() {
                    let index = offset + i * stride;
                    costs[index] = costs[index - pitch];
                }
            }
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
                let first = along.partition_point(|&p| p <= start).saturating_sub(1);
                let last = along.partition_point(|&p| p < end);
                for i in first..last.min(along.len().saturating_sub(1)) {
                    let from = along[i].max(start) / frame.step;
                    let to = along[i + 1].min(end) / frame.step;
                    let delta = (to - from) as u128 * frame.cost;
                    let cell = &mut costs[offset + i * stride];
                    if active {
                        *cell += delta;
                    } else {
                        *cell -= delta;
                    }
                }
            }
        }
        costs
    }

    pub fn cost(&self, from: usize, to: usize) -> u128 {
        if self.horizontal.is_empty() {
            return 0;
        }
        let cells = if from / self.columns == to / self.columns {
            &self.horizontal
        } else {
            &self.vertical
        };
        cells[from.min(to)]
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/layout/routing_shared/search/occlusion.rs"]
mod tests;
