use crate::layout::routing_shared::scoring::Occluder;

enum Costs {
    Compact(Vec<u32>),
    Wide(Vec<u128>),
}

impl Costs {
    fn fits(bounds: &[Occluder], horizontal: bool) -> bool {
        bounds
            .iter()
            .try_fold(0u32, |sum, b| {
                let span = if horizontal { b.width } else { b.height };
                let maximum = b.cost.checked_mul(span as u128)?;
                sum.checked_add(u32::try_from(maximum).ok()?)
            })
            .is_some()
    }

    fn copy_line(&mut self, previous: usize, offset: usize) {
        match self {
            Self::Compact(cells) => cells.copy_within(previous..offset, offset),
            Self::Wide(cells) => cells.copy_within(previous..offset, offset),
        }
    }

    fn adjust(&mut self, index: usize, delta: u128, active: bool) {
        match self {
            Self::Compact(cells) => {
                if active {
                    cells[index] += delta as u32;
                } else {
                    cells[index] -= delta as u32;
                }
            }
            Self::Wide(cells) => {
                if active {
                    cells[index] += delta;
                } else {
                    cells[index] -= delta;
                }
            }
        }
    }
}

struct Lines {
    offsets: Vec<usize>,
    costs: Costs,
}

impl Lines {
    fn empty() -> Self {
        Self {
            offsets: Vec::new(),
            costs: Costs::Compact(Vec::new()),
        }
    }

    #[inline]
    fn cost(&self, line: usize, position: usize) -> u128 {
        let i = self.offsets[line] + position;
        match &self.costs {
            Costs::Compact(cells) => cells[i] as u128,
            Costs::Wide(cells) => cells[i],
        }
    }
}

pub(super) struct Grid {
    horizontal: Lines,
    vertical: Lines,
    columns: usize,
}

impl Grid {
    pub(super) fn is_empty(&self) -> bool {
        self.horizontal.offsets.is_empty()
    }

    pub(super) fn line_changes_at(&self, horizontal: bool, index: usize) -> bool {
        let lines = if horizontal {
            &self.horizontal
        } else {
            &self.vertical
        };
        lines.offsets[index] != lines.offsets[index + 1]
    }

    #[cfg(test)]
    pub fn new(xs: &[usize], ys: &[usize], obstacles: &[Occluder]) -> Self {
        crate::work::complete(Self::new_step(xs, ys, obstacles))
    }

    pub async fn new_step(xs: &[usize], ys: &[usize], bounds: &[Occluder]) -> Self {
        if bounds.is_empty() {
            return Self {
                horizontal: Lines::empty(),
                vertical: Lines::empty(),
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
        let mut offsets = crate::work::filled_vec(0, across.len()).await;

        let limits = |frame: &Occluder| {
            if horizontal {
                (frame.origin.y, frame.origin.y + frame.height)
            } else {
                (frame.origin.x, frame.right())
            }
        };
        let events = (!crate::work::limited()).then(|| {
            let mut events = vec![Vec::new(); across.len()];
            for frame in bounds {
                let (low, high) = limits(frame);
                let first = across.partition_point(|&c| c <= low);
                let last = across.partition_point(|&c| c < high);
                if first < last {
                    events[first].push((frame, true));
                    if last < across.len() {
                        events[last].push((frame, false));
                    }
                }
            }
            events
        });
        let capacity = match &events {
            Some(events) => 1 + events.iter().skip(1).filter(|e| !e.is_empty()).count(),
            None => across
                .len()
                .min(bounds.len().saturating_mul(2).saturating_add(1)),
        };
        let size = along.len() * capacity;
        let mut costs = if events.is_some() && Costs::fits(bounds, horizontal) {
            Costs::Compact(vec![0; size])
        } else {
            Costs::Wide(crate::work::filled_vec(0, size).await)
        };
        let mut offset = 0;
        for (line, &coordinate) in across.iter().enumerate() {
            crate::work::checkpoint().await;
            let previous = offset;
            let changes = events
                .as_ref()
                .map_or(&[][..], |rows| rows[line].as_slice());
            let scan = if events.is_none() { bounds } else { &[] };
            let transitions = scan.iter().filter_map(|frame| {
                let (low, high) = limits(frame);
                let inside = |p| low < p && p < high;
                let active = inside(coordinate);
                (active != (line > 0 && inside(across[line - 1]))).then_some((frame, active))
            });
            for (frame, active) in changes.iter().copied().chain(transitions) {
                let (start, end) = if horizontal {
                    (frame.origin.x, frame.right())
                } else {
                    (frame.origin.y, frame.origin.y + frame.height)
                };
                if line > 0 && offset == previous {
                    offset += along.len();
                    costs.copy_line(previous, offset);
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
                    costs.adjust(offset + i, delta, active);
                }
            }
            offsets[line] = offset;
        }
        Lines { offsets, costs }
    }

    #[inline]
    pub(super) fn crossing_cost(&self, horizontal: bool, line: usize, position: usize) -> u32 {
        if self.is_empty() {
            return 0;
        }
        let lines = if horizontal && self.columns > 1 {
            &self.horizontal
        } else {
            &self.vertical
        };
        u32::try_from(lines.cost(line, position)).unwrap_or(u32::MAX)
    }

    #[inline]
    pub fn cost(&self, from: usize, to: usize) -> u128 {
        if self.is_empty() {
            return 0;
        }
        let node = from.min(to);
        let (x, y) = (node % self.columns, node / self.columns);
        if from.abs_diff(to) == 1 && self.columns > 1 {
            self.horizontal.cost(y, x)
        } else {
            self.vertical.cost(x, y)
        }
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/layout/routing_shared/search/occlusion.rs"]
mod tests;
