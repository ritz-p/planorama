use super::Bounds;

pub(super) struct Grid {
    horizontal: Vec<i32>,
    vertical: Vec<i32>,
    columns: usize,
}

impl Grid {
    #[cfg(test)]
    pub fn new(xs: &[usize], ys: &[usize], obstacles: &[Bounds]) -> Self {
        crate::work::complete(Self::new_step(xs, ys, obstacles))
    }

    pub async fn new_step(xs: &[usize], ys: &[usize], obstacles: &[Bounds]) -> Self {
        let columns = xs.len();
        let mut horizontal = crate::work::filled_vec(0, columns * ys.len()).await;
        let mut vertical = crate::work::filled_vec(0, columns * ys.len()).await;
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
            horizontal,
            vertical,
            columns,
        }
    }

    pub fn bend_bounds(&self, last: usize, final_direction: usize) -> Vec<[u8; 2]> {
        let size = self.horizontal.len();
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
                while first >= low + stride && walls[first - stride] == 0 {
                    first -= stride;
                }
                let mut i = first;
                loop {
                    turns[i][axis] = depth;
                    if turns[i][1 - axis] == u8::MAX {
                        next.push(i);
                    }
                    if i + stride >= high || walls[i] != 0 {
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
        cells[from.min(to)] > 0
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/layout/routing_shared/search/obstacles.rs"]
mod tests;
