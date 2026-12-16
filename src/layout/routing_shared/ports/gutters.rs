use super::{Bounds, Point, Scorer, Side, search};
use std::collections::HashMap;
use std::ops::Range;

#[derive(Clone, Copy)]
struct Expansion {
    left: usize,
    right: usize,
    growth: usize,
}

impl Expansion {
    const OFFSET: usize = 24;
    const MIN_SPAN: usize = 128;

    fn between(old: &[usize], new: &[usize], right: &[usize]) -> Option<Self> {
        if old.len() != new.len() {
            return None;
        }
        let column = old.iter().zip(new).position(|(a, b)| a != b)?;
        let growth = new[column].checked_sub(old[column])?;
        let previous = column.checked_sub(1)?;
        if right[previous] == new[previous] || right[column] == new[column] {
            return None;
        }
        let left = right[previous] + Self::OFFSET;
        let right = old[column].checked_sub(Self::OFFSET)?;
        (left + Self::MIN_SPAN < right
            && old[column..]
                .iter()
                .zip(&new[column..])
                .all(|(a, b)| a + growth == *b))
        .then_some(Self {
            left,
            right,
            growth,
        })
    }

    fn preserves(&self, before: &[Point], after: &[Point]) -> bool {
        if before.len() != after.len() {
            return false;
        }
        let right = self.right + self.growth;
        for (a, b) in before.iter().zip(after) {
            let stable = if a.x <= self.left {
                b.x == a.x
            } else if a.x >= self.right {
                b.x == a.x + self.growth
            } else {
                b.x > self.left && b.x < right
            };
            if a.y != b.y || !stable {
                return false;
            }
        }
        let span = |p: &[Point], r| {
            p[0].x
                .clamp(self.left, r)
                .abs_diff(p[1].x.clamp(self.left, r))
        };
        let mut interior = false;
        for (a, b) in before.windows(2).zip(after.windows(2)) {
            if a[0].x == a[1].x && self.left < a[0].x && a[0].x < self.right {
                if interior {
                    return false;
                }
                interior = true;
            }
            if span(a, self.right) > span(b, right) {
                return false;
            }
        }
        true
    }

    fn translate(
        &self,
        path: &[Point],
        start: Point,
        end: Point,
        scorer: &Scorer,
    ) -> Option<Vec<Point>> {
        let right = self.right + self.growth;
        if scorer.len() / 2 >= self.right - self.left
            || start.x > self.left
            || end.x < right
            || *path.first()? != start
            || *path.last()?
                != (Point {
                    x: end.x - self.growth,
                    y: end.y,
                })
        {
            return None;
        }
        let mut crossing = None;
        for pair in path.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let approaches_from_right = a.x > self.right && b.x == self.right;
            let recrosses = a.x >= self.right && b.x <= self.left;
            if approaches_from_right || recrosses {
                return None;
            }
            if a.x <= self.left && b.x >= self.right {
                crossing = Some(a.y);
            }
        }
        let y = crossing?;
        if scorer.overlap_length(&[Point { x: self.left, y }, Point { x: right, y }]) != 0 {
            return None;
        }
        Some(
            path.iter()
                .map(|&p| {
                    if p.x >= self.right {
                        Point {
                            x: p.x + self.growth,
                            ..p
                        }
                    } else {
                        p
                    }
                })
                .collect(),
        )
    }
}

type Key = (usize, usize, usize);

#[derive(Default)]
struct Routes {
    points: Vec<Point>,
    candidates: HashMap<Key, Range<usize>>,
    chosen: Vec<Range<usize>>,
}

impl Routes {
    fn clear(&mut self) {
        self.points.clear();
        self.candidates.clear();
        self.chosen.clear();
    }

    fn append(points: &mut Vec<Point>, path: &[Point]) -> Range<usize> {
        let start = points.len();
        points.extend_from_slice(path);
        start..points.len()
    }

    fn save(&mut self, key: Key, path: &[Point]) {
        self.candidates
            .entry(key)
            .or_insert_with(|| Self::append(&mut self.points, path));
    }

    fn candidate(&self, key: Key) -> Option<&[Point]> {
        Some(&self.points[self.candidates.get(&key)?.clone()])
    }

    fn chosen(&self, index: usize) -> Option<&[Point]> {
        Some(&self.points[self.chosen.get(index)?.clone()])
    }
}

#[derive(Default)]
pub(in crate::layout) struct GutterPaths {
    columns: Vec<usize>,
    expansion: Option<Expansion>,
    previous: Routes,
    current: Routes,
}

impl GutterPaths {
    const MAX_ENTRIES: usize = 6144;
    const MAX_POINTS: usize = 16;

    pub(in crate::layout) fn begin(&mut self, columns: &[usize], right: &[usize]) {
        self.expansion = Expansion::between(&self.columns, columns, right);
        self.columns.clear();
        if right
            .iter()
            .zip(columns.iter().skip(1))
            .any(|(a, b)| *b > *a + Expansion::MIN_SPAN + 2 * Expansion::OFFSET)
        {
            self.columns.extend_from_slice(columns);
        }
        std::mem::swap(&mut self.current, &mut self.previous);
        self.current.clear();
    }

    pub(in crate::layout) fn record(&mut self, index: usize, points: &[Point]) {
        if self.columns.is_empty() {
            return;
        }
        if index != self.current.chosen.len()
            || index >= Self::MAX_ENTRIES
            || points.len() > Self::MAX_POINTS
        {
            self.expansion = None;
            self.columns.clear();
            self.current.clear();
            return;
        }
        if let Some(gap) = self.expansion {
            if !self
                .previous
                .chosen(index)
                .is_some_and(|old| gap.preserves(old, points))
            {
                self.expansion = None;
            }
        }
        let range = Routes::append(&mut self.current.points, points);
        self.current.chosen.push(range);
    }

    pub(super) async fn search_step(
        &mut self,
        start: Point,
        end: Point,
        sides: (Side, Side),
        obstacles: &[Bounds],
        scorer: &Scorer,
    ) -> Option<Vec<Point>> {
        if self.columns.is_empty() || !scorer.soft().is_empty() || !scorer.routing_axes.is_empty() {
            return search::search_step(start, end, obstacles, Some(scorer), Some(sides)).await;
        }
        let key = (scorer.len(), sides.0 as usize, sides.1 as usize);
        let saved = self
            .expansion
            .and_then(|gap| gap.translate(self.previous.candidate(key)?, start, end, scorer));
        let path = match saved {
            Some(path) => path,
            None => search::search_step(start, end, obstacles, Some(scorer), Some(sides)).await?,
        };
        if self.current.candidates.len() < Self::MAX_ENTRIES && path.len() <= Self::MAX_POINTS {
            self.current.save(key, &path);
        }
        Some(path)
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/layout/routing_shared/ports/gutters.rs"]
mod tests;
