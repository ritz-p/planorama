use super::Bounds;

enum Walls {
    Painted(Vec<u64>),
    Counts(Vec<i32>),
}

impl Walls {
    #[inline]
    fn blocked(&self, index: usize) -> bool {
        match self {
            Self::Painted(cells) => cells[index / 64] & (1 << (index % 64)) != 0,
            Self::Counts(cells) => cells[index] > 0,
        }
    }

    fn mark(words: &mut [u64], start: usize, end: usize) {
        let first = start / 64;
        let last = (end - 1) / 64;
        let left = u64::MAX << (start % 64);
        let right = u64::MAX >> (63 - (end - 1) % 64);
        if first == last {
            words[first] |= left & right;
        } else {
            words[first] |= left;
            words[first + 1..last].fill(u64::MAX);
            words[last] |= right;
        }
    }
}

pub(super) struct Grid {
    horizontal: Walls,
    vertical: Walls,
    columns: usize,
    size: usize,
}

impl Grid {
    #[cfg(test)]
    pub fn new(xs: &[usize], ys: &[usize], obstacles: &[Bounds]) -> Self {
        crate::work::complete(Self::new_step(xs, ys, obstacles))
    }

    pub async fn new_step(xs: &[usize], ys: &[usize], obstacles: &[Bounds]) -> Self {
        let columns = xs.len();
        let size = columns * ys.len();
        if crate::work::unlimited() {
            let mut horizontal = vec![0; size.div_ceil(64)];
            let mut vertical = vec![0; size.div_ceil(64)];
            if Self::paint(xs, ys, obstacles, &mut horizontal, &mut vertical) {
                return Self {
                    horizontal: Walls::Painted(horizontal),
                    vertical: Walls::Painted(vertical),
                    columns,
                    size,
                };
            }
        }
        let mut horizontal = crate::work::filled_vec(0, size).await;
        let mut vertical = crate::work::filled_vec(0, size).await;
        for bounds in obstacles {
            crate::work::checkpoint().await;
            let left = xs
                .partition_point(|&x| x <= bounds.origin.x)
                .saturating_sub(1);
            let right = xs.partition_point(|&x| x < bounds.right()).min(columns - 1);
            let top = ys
                .partition_point(|&y| y <= bounds.origin.y)
                .saturating_sub(1);
            let bottom = ys
                .partition_point(|&y| y < bounds.origin.y + bounds.height)
                .min(ys.len() - 1);
            if left < right {
                for row in ys.partition_point(|&y| y <= bounds.origin.y)
                    ..ys.partition_point(|&y| y < bounds.origin.y + bounds.height)
                {
                    horizontal[row * columns + left] += 1;
                    horizontal[row * columns + right] -= 1;
                }
            }
            if top < bottom {
                for column in xs.partition_point(|&x| x <= bounds.origin.x)
                    ..xs.partition_point(|&x| x < bounds.right())
                {
                    vertical[top * columns + column] += 1;
                    vertical[bottom * columns + column] -= 1;
                }
            }
        }
        for row in horizontal.chunks_mut(columns) {
            crate::work::checkpoint().await;
            let mut count = 0;
            for cell in row {
                count += *cell;
                *cell = count;
            }
        }
        let mut rows = vertical.chunks_exact_mut(columns);
        let mut above = rows.next().unwrap();
        for row in rows {
            crate::work::checkpoint().await;
            for (cell, &prior) in row.iter_mut().zip(above.iter()) {
                *cell += prior;
            }
            above = row;
        }
        Self {
            horizontal: Walls::Counts(horizontal),
            vertical: Walls::Counts(vertical),
            columns,
            size,
        }
    }

    fn paint(
        xs: &[usize],
        ys: &[usize],
        obstacles: &[Bounds],
        horizontal: &mut [u64],
        vertical: &mut [u64],
    ) -> bool {
        let columns = xs.len();
        let mut remaining = (columns * ys.len()).saturating_mul(4);
        let range = |axis: &[usize], low: usize, high: usize| {
            let first = axis.partition_point(|&v| v <= low);
            let last = axis.partition_point(|&v| v < high);
            (
                first..last,
                first.saturating_sub(1)..last.min(axis.len() - 1),
            )
        };
        for bounds in obstacles {
            let (xs_inside, xs_crossing) = range(xs, bounds.origin.x, bounds.right());
            let (ys_inside, ys_crossing) =
                range(ys, bounds.origin.y, bounds.origin.y + bounds.height);
            let cells = xs_crossing.len() * ys_inside.len() + xs_inside.len() * ys_crossing.len();
            if cells > remaining {
                return false;
            }
            remaining -= cells;
            if !xs_crossing.is_empty() {
                for row in ys_inside {
                    let base = row * columns;
                    Walls::mark(horizontal, base + xs_crossing.start, base + xs_crossing.end);
                }
            }
            if !xs_inside.is_empty() {
                for row in ys_crossing {
                    let base = row * columns;
                    Walls::mark(vertical, base + xs_inside.start, base + xs_inside.end);
                }
            }
        }
        true
    }

    pub fn bend_bounds(&self, last: usize, final_direction: usize) -> Vec<[u8; 2]> {
        let size = self.size;
        let mut turns = vec![[u8::MAX; 2]; size];
        let mut frontier = vec![last];
        let mut next = Vec::new();
        let mut axis = final_direction - 1;
        for depth in 0..u8::MAX {
            let (stride, walls) = if axis == 0 {
                (1, &self.horizontal)
            } else {
                (self.columns, &self.vertical)
            };
            for seed in frontier.drain(..) {
                if turns[seed][axis] != u8::MAX {
                    continue;
                }
                let (low, high) = if axis == 0 {
                    let row = seed / self.columns * self.columns;
                    (row, row + self.columns)
                } else {
                    (0, size)
                };
                let mut first = seed;
                while first >= low + stride && !walls.blocked(first - stride) {
                    first -= stride;
                }
                let mut i = first;
                loop {
                    turns[i][axis] = depth;
                    if turns[i][1 - axis] == u8::MAX {
                        next.push(i);
                    }
                    if i + stride >= high || walls.blocked(i) {
                        break;
                    }
                    i += stride;
                }
            }
            if next.is_empty() {
                break;
            }
            std::mem::swap(&mut next, &mut frontier);
            axis = 1 - axis;
        }
        turns
    }

    #[inline]
    pub fn blocks(&self, from: usize, to: usize) -> bool {
        let cells = if self.columns > 1 && from.abs_diff(to) == 1 {
            &self.horizontal
        } else {
            &self.vertical
        };
        cells.blocked(from.min(to))
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/layout/routing_shared/search/obstacles.rs"]
mod tests;
