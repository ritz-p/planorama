use super::{borders, coverage::Coverage};
use crate::layout::{Bounds, Layout, Point};
use crate::model::{EdgeKind, Graph};
use crate::view::geometry;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
#[path = "../../../tests/unit/layout/routing/scoring.rs"]
mod tests;

pub(in crate::layout) const CROSSING_COST: u128 = 1;
pub(in crate::layout) const BEND_COST: u128 = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::layout) struct Occluder {
    pub bounds: Bounds,
    pub cost: u128,
    pub step: usize,
}

impl Occluder {
    pub(super) fn crossing_bound(&self, a: Point, b: Point) -> u128 {
        let left = a.x.min(b.x);
        let right = a.x.max(b.x);
        let top = a.y.min(b.y);
        let bottom = a.y.max(b.y);
        let x = self.origin.x;
        let y = self.origin.y;
        let end_y = y + self.height;
        let axis = |from: usize, to: usize, low: usize, high: usize, detour: usize| {
            if detour == 0 {
                return 0;
            }
            let span = (to.min(high) / self.step).saturating_sub(from.max(low) / self.step);
            (span as u128)
                .saturating_mul(self.cost)
                .min(2 * detour as u128)
        };
        axis(
            left,
            right,
            x,
            self.right(),
            top.saturating_sub(y).min(end_y.saturating_sub(bottom)),
        ) + axis(
            top,
            bottom,
            y,
            end_y,
            left.saturating_sub(x)
                .min(self.right().saturating_sub(right)),
        )
    }
}

impl From<Bounds> for Occluder {
    fn from(bounds: Bounds) -> Self {
        Self {
            bounds,
            cost: 2,
            step: 1,
        }
    }
}

impl std::ops::Deref for Occluder {
    type Target = Bounds;
    fn deref(&self) -> &Bounds {
        &self.bounds
    }
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::layout) struct Score {
    node_crossings: usize,
    pub(in crate::layout) cost: u128,
    overlap: u128,
    crossings: usize,
    bends: usize,
    length: u128,
    upper_detours: usize,
}

impl Score {
    const EXTRA_BENDS: usize = 6;

    pub(super) fn within_detour_limits(&self, bends: usize, length: u128) -> bool {
        self.bends <= bends + Self::EXTRA_BENDS && self.length <= length * 2 + 512
    }
}

#[derive(Default)]
struct Line {
    segments: Vec<(usize, usize, usize)>,
    coverage: Option<Box<Coverage>>,
}

impl Line {
    const DIRECT_LIMIT: usize = 8;

    fn insert(&mut self, path: usize, a: usize, b: usize) {
        self.segments.push((path, a.min(b), a.max(b)));
        if let Some(coverage) = &mut self.coverage {
            coverage.insert(a, b);
        } else if self.segments.len() > Self::DIRECT_LIMIT {
            let mut coverage = Coverage::default();
            for &(_, from, to) in &self.segments {
                coverage.insert(from, to);
            }
            self.coverage = Some(Box::new(coverage));
        }
    }

    fn remove(&mut self, path: usize) {
        self.segments.retain(|&(index, from, to)| {
            if index != path {
                return true;
            }
            if let Some(coverage) = &mut self.coverage {
                coverage.remove(from, to);
            }
            false
        });
        if self.coverage.as_deref().is_some_and(Coverage::is_empty) {
            self.coverage = None;
        }
    }

    fn overlap(&self, a: usize, b: usize) -> u128 {
        if let Some(coverage) = &self.coverage {
            return coverage.overlap(a, b);
        }
        overlap(&self.segments, a.min(b), a.max(b))
    }
}

fn overlap(segments: &[(usize, usize, usize)], low: usize, high: usize) -> u128 {
    segments
        .iter()
        .map(|&(_, start, end)| high.min(end).saturating_sub(low.max(start)) as u128)
        .sum()
}

#[derive(Default)]
pub(in crate::layout) struct Scorer {
    pub(in crate::layout) routing_axes: Vec<(bool, usize)>,
    horizontal: BTreeMap<usize, Line>,
    vertical: BTreeMap<usize, Line>,
    paths: Vec<Vec<Point>>,
    peers: Vec<Bounds>,
    soft: Vec<Occluder>,
    borders: borders::Index,
    kind: Option<EdgeKind>,
}

const MAX_SHORTCUTS: usize = 16;
const MAX_SHORTCUT_POINTS: usize = 8;

pub(super) struct ShortcutEvaluation {
    metrics: borders::Metrics,
    score: Option<Score>,
}

pub(super) struct ShortcutEntry {
    points: [Point; MAX_SHORTCUT_POINTS],
    len: usize,
    evaluation: ShortcutEvaluation,
}

impl ShortcutEntry {
    fn path(&self) -> &[Point] {
        &self.points[..self.len]
    }
}

type ShortcutCache = Vec<ShortcutEntry>;

pub(super) struct ShortcutScores<'a> {
    scorer: &'a Scorer,
    candidates: Option<&'a mut ShortcutCache>,
}

impl<'a> ShortcutScores<'a> {
    pub(super) fn new(scorer: &'a Scorer) -> Self {
        Self {
            scorer,
            candidates: None,
        }
    }

    pub(super) fn batch(scorer: &'a Scorer, entries: &'a mut ShortcutCache) -> Self {
        entries.clear();
        Self {
            scorer,
            candidates: crate::work::unlimited().then_some(entries),
        }
    }

    pub(super) fn improves(
        &mut self,
        old: &[Point],
        new: &[Point],
        baseline: &mut Option<ShortcutEvaluation>,
    ) -> bool {
        self.scorer
            .safe_shortcut(old, new, &[], baseline, self.candidates.as_deref_mut())
    }
}

impl Scorer {
    pub(in crate::layout) fn set_borders(&mut self, borders: &[Bounds]) {
        self.borders =
            borders::Index::new(borders.iter().copied().map(borders::Frame::card).collect());
    }

    pub(in crate::layout) fn set_layout(&mut self, graph: &Graph, layout: &Layout<'_>) {
        self.borders = borders::Index::new(borders::frames(graph, layout));
    }

    pub(in crate::layout) fn set_kind(&mut self, kind: EdgeKind) {
        self.kind = Some(kind);
    }

    pub(in crate::layout) fn kind(&self) -> EdgeKind {
        self.kind.unwrap_or(EdgeKind::Dependency)
    }

    pub(in crate::layout) fn border_frames(&self) -> &[borders::Frame] {
        self.borders.frames()
    }

    pub(in crate::layout) fn border_axes(&self, start: Point, end: Point) -> Vec<(bool, usize)> {
        if self.border_frames().is_empty() {
            return Vec::new();
        }
        self.borders
            .axes(start, end, geometry::relationship_stroke(self.kind()))
    }

    pub(in crate::layout) fn border_metrics(&self, path: &[Point]) -> borders::Metrics {
        self.borders
            .path(path, geometry::relationship_stroke(self.kind()), &self.soft)
    }

    pub(in crate::layout) fn border_contacts(&self, path: &[Point]) -> Vec<borders::Contact> {
        self.borders
            .contacts(path, geometry::relationship_stroke(self.kind()), &self.soft)
    }

    pub(in crate::layout) fn safe_border_change(&self, old: &[Point], new: &[Point]) -> bool {
        Self::preserves_clearance(self.border_metrics(old), self.border_metrics(new))
    }

    pub(super) fn preserves_clearance(before: borders::Metrics, after: borders::Metrics) -> bool {
        after.minimum_deficit <= before.minimum_deficit
            && after.minimum.unwrap_or(i64::MAX)
                >= before
                    .minimum
                    .unwrap_or(i64::MAX)
                    .min((borders::MINIMUM * 4) as i64)
    }

    fn border_cost(&self, a: Point, b: Point, soft: &[Occluder]) -> u128 {
        self.borders
            .segment(a, b, geometry::relationship_stroke(self.kind()), soft)
            .cost()
    }

    pub(in crate::layout) fn choose(
        &self,
        mut candidates: Vec<Vec<Point>>,
        obstacles: &[Bounds],
    ) -> Option<Vec<Point>> {
        let index = self.best_index(candidates.iter().map(Vec::as_slice), obstacles)?;
        Some(candidates.swap_remove(index))
    }

    pub(in crate::layout) fn best_index<'a>(
        &self,
        candidates: impl Iterator<Item = &'a [Point]>,
        obstacles: &[Bounds],
    ) -> Option<usize> {
        let scores = candidates
            .map(|p| self.score(p, obstacles))
            .collect::<Vec<_>>();
        Self::best_score_index(scores.iter())
    }

    pub(in crate::layout) fn best_score_index<'a>(
        scores: impl Iterator<Item = &'a Score> + Clone,
    ) -> Option<usize> {
        Self::best_with_baseline(scores).map(|(index, _)| index)
    }

    pub(super) fn best_with_baseline<'a>(
        scores: impl Iterator<Item = &'a Score> + Clone,
    ) -> Option<(usize, u128)> {
        let baseline = scores
            .clone()
            .min_by_key(|s| (s.node_crossings, s.length + s.bends as u128 * BEND_COST))?;
        scores
            .enumerate()
            .filter(|(_, s)| {
                s.node_crossings <= baseline.node_crossings
                    && s.within_detour_limits(baseline.bends, baseline.length)
            })
            .min_by_key(|(_, s)| *s)
            .map(|(index, _)| (index, baseline.length + baseline.bends as u128 * BEND_COST))
    }
    pub(in crate::layout) fn set_soft(&mut self, soft: Vec<impl Into<Occluder>>) {
        self.soft = soft.into_iter().map(Into::into).collect();
    }

    pub(in crate::layout) fn soft(&self) -> &[Occluder] {
        &self.soft
    }

    fn occlusion_in(soft: &[Occluder], a: Point, b: Point) -> u128 {
        soft.iter()
            .filter(|bounds| super::crosses(a, b, bounds.bounds))
            .map(|bounds| {
                (if a.y == b.y {
                    (a.x.max(b.x).min(bounds.right()) / bounds.step)
                        .saturating_sub(a.x.min(b.x).max(bounds.origin.x) / bounds.step)
                        as u128
                } else {
                    (a.y.max(b.y).min(bounds.origin.y + bounds.height) / bounds.step)
                        .saturating_sub(a.y.min(b.y).max(bounds.origin.y) / bounds.step)
                        as u128
                }) * bounds.cost
            })
            .sum::<u128>()
    }
    pub(in crate::layout) fn len(&self) -> usize {
        self.paths.len()
    }

    pub(in crate::layout) fn truncate(&mut self, len: usize) {
        for index in (len..self.paths.len()).rev() {
            self.remove(index);
        }
        self.paths.truncate(len);
    }

    fn measure_shortcut(&self, path: &[Point]) -> ShortcutEvaluation {
        ShortcutEvaluation {
            metrics: self.border_metrics(path),
            score: None,
        }
    }

    fn shortcut_entry<'a>(
        &self,
        entries: &'a mut ShortcutCache,
        path: &[Point],
    ) -> Option<&'a mut ShortcutEvaluation> {
        if path.len() > MAX_SHORTCUT_POINTS {
            return None;
        }
        if let Some(index) = entries.iter().position(|entry| entry.path() == path) {
            return Some(&mut entries[index].evaluation);
        }
        if entries.len() == MAX_SHORTCUTS {
            return None;
        }
        let mut points = [Point { x: 0, y: 0 }; MAX_SHORTCUT_POINTS];
        points[..path.len()].copy_from_slice(path);
        entries.push(ShortcutEntry {
            points,
            len: path.len(),
            evaluation: self.measure_shortcut(path),
        });
        entries.last_mut().map(|entry| &mut entry.evaluation)
    }

    pub(super) fn safe_shortcut(
        &self,
        old: &[Point],
        new: &[Point],
        obstacles: &[Bounds],
        baseline: &mut Option<ShortcutEvaluation>,
        cache: Option<&mut ShortcutCache>,
    ) -> bool {
        let ShortcutEvaluation {
            metrics: before,
            score: original,
        } = baseline.get_or_insert_with(|| self.measure_shortcut(old));
        let mut temporary;
        let evaluation = match cache.and_then(|entries| self.shortcut_entry(entries, new)) {
            Some(entry) => entry,
            None => {
                temporary = self.measure_shortcut(new);
                &mut temporary
            }
        };
        let after = evaluation.metrics;
        if !Self::preserves_clearance(*before, after) {
            return false;
        }
        let a = original.get_or_insert_with(|| self.score_in(old, &[], &self.soft, *before));
        let b = evaluation
            .score
            .get_or_insert_with(|| self.score_in(new, obstacles, &self.soft, after));
        b.node_crossings == 0
            && b.cost < a.cost
            && b.bends <= a.bends
            && b.length <= a.length
            && (b.bends < a.bends || b.length < a.length)
    }

    pub(in crate::layout) fn set_peers(&mut self, peers: Vec<Bounds>) {
        self.peers = peers;
    }

    pub(in crate::layout) fn peers(&self) -> &[Bounds] {
        &self.peers
    }
    pub(in crate::layout) fn uses_endpoint(&self, point: Point) -> bool {
        self.paths
            .iter()
            .any(|path| path.first() == Some(&point) || path.last() == Some(&point))
    }
    pub(in crate::layout) fn overlaps(&self, points: &[Point]) -> bool {
        points
            .windows(2)
            .any(|pair| self.segment_overlap(pair[0], pair[1]) > 0)
    }

    pub(super) fn overlap_length(&self, points: &[Point]) -> u128 {
        points
            .windows(2)
            .map(|pair| self.segment_overlap(pair[0], pair[1]))
            .sum()
    }

    fn segment_overlap(&self, a: Point, b: Point) -> u128 {
        let (index, coordinate, from, to) = if a.y == b.y {
            (&self.horizontal, a.y, a.x, b.x)
        } else {
            (&self.vertical, a.x, a.y, b.y)
        };
        index
            .get(&coordinate)
            .map_or(0, |line| line.overlap(from, to))
    }

    #[cfg(test)]
    pub(in crate::layout) fn junction_cost(&self, point: Point, horizontal: bool) -> u128 {
        let (index, coordinate, along) = if horizontal {
            (&self.vertical, point.x, point.y)
        } else {
            (&self.horizontal, point.y, point.x)
        };
        index.get(&coordinate).map_or(0, |line| {
            line.segments
                .iter()
                .filter(|&&(_, from, to)| from < along && along < to)
                .map(|&(path, _, _)| path)
                .collect::<BTreeSet<_>>()
                .len() as u128
                * CROSSING_COST
        })
    }

    pub(in crate::layout) fn readability_cost(&self, points: &[Point]) -> u128 {
        self.score(points, &[]).cost
    }

    pub(super) fn base_cost(points: &[Point]) -> u128 {
        points.len().saturating_sub(2) as u128 * BEND_COST
            + points
                .windows(2)
                .map(|pair| {
                    pair[0].x.abs_diff(pair[1].x) as u128 + pair[0].y.abs_diff(pair[1].y) as u128
                })
                .sum::<u128>()
    }

    pub(in crate::layout) fn attains_bound(&self, points: &[Point], bound: u128) -> bool {
        let base = Self::base_cost(points);
        if base > bound
            || (base == bound
                && (self.overlaps(points)
                    || points
                        .windows(2)
                        .any(|p| Self::occlusion_in(&self.soft, p[0], p[1]) != 0)))
        {
            return false;
        }
        let score = self.score(points, &[]);
        score.cost == bound && score.upper_detours == 0
    }

    pub(super) fn cost_with_border(&self, points: &[Point], metrics: borders::Metrics) -> u128 {
        self.score_in(points, &[], &self.soft, metrics).cost
    }

    #[cfg(test)]
    pub(in crate::layout) fn readability_cost_with_soft(
        &self,
        points: &[Point],
        soft: &[Occluder],
    ) -> u128 {
        self.readability_cost_for(points, soft, self.kind())
    }

    pub(in crate::layout) fn readability_cost_for(
        &self,
        points: &[Point],
        soft: &[Occluder],
        kind: EdgeKind,
    ) -> u128 {
        let border = self
            .borders
            .path(points, geometry::relationship_stroke(kind), soft);
        self.score_in(points, &[], soft, border).cost
    }

    pub(in crate::layout) fn score(&self, points: &[Point], nodes: &[Bounds]) -> Score {
        self.score_in(points, nodes, &self.soft, self.border_metrics(points))
    }

    pub(super) fn port_score(
        &self,
        points: &[Point],
        minimum_length: u128,
        baseline_cost: u128,
        limit: u128,
    ) -> Option<Score> {
        let max_baseline_bends = baseline_cost.saturating_sub(minimum_length) / BEND_COST;
        if points.len().saturating_sub(2 + Score::EXTRA_BENDS) as u128 > max_baseline_bends {
            return None;
        }
        let mut bound = Self::base_cost(points);
        if bound > baseline_cost {
            if bound > limit {
                return None;
            }
            for pair in points.windows(2) {
                bound += Self::occlusion_in(&self.soft, pair[0], pair[1]);
                if bound > limit {
                    return None;
                }
            }
        }
        Some(self.score(points, &[]))
    }

    pub(in crate::layout) fn improving_score(
        &self,
        points: &[Point],
        nodes: &[Bounds],
        best: &Score,
    ) -> Option<Score> {
        let base = Self::base_cost(points);
        if best.node_crossings == 0 && base > best.cost {
            return None;
        }
        let mut crossings = 0;
        for pair in points.windows(2) {
            for &node in nodes {
                if super::crosses(pair[0], pair[1], node) {
                    crossings += 1;
                    if crossings > best.node_crossings {
                        return None;
                    }
                }
            }
        }
        if crossings == best.node_crossings && base > best.cost {
            return None;
        }
        let mut score = self.score(points, &[]);
        score.node_crossings = crossings;
        (score < *best).then_some(score)
    }

    fn score_in(
        &self,
        points: &[Point],
        nodes: &[Bounds],
        soft: &[Occluder],
        border: borders::Metrics,
    ) -> Score {
        let mut score = Score {
            node_crossings: 0,
            cost: 0,
            overlap: 0,
            crossings: 0,
            bends: points.len().saturating_sub(2),
            length: 0,
            upper_detours: self
                .peers
                .iter()
                .filter(|b| {
                    points.windows(2).any(|p| {
                        p[0].y == p[1].y
                            && p[0].y <= b.origin.y
                            && p[0].x.min(p[1].x) < b.right()
                            && p[0].x.max(p[1].x) > b.origin.x
                    })
                })
                .count(),
        };
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let horizontal = a.y == b.y;
            let (index, coordinate, from, to) = match horizontal {
                true => (&self.horizontal, a.y, a.x, b.x),
                false => (&self.vertical, a.x, a.y, b.y),
            };
            score.overlap += index.get(&coordinate).map_or(0, |c| c.overlap(from, to));
            score.length += a.x.abs_diff(b.x) as u128 + a.y.abs_diff(b.y) as u128;
            score.cost += Self::occlusion_in(soft, a, b);
            score.node_crossings += nodes
                .iter()
                .filter(|&&node| super::crosses(a, b, node))
                .count();
        }
        let mut crossings = BTreeSet::new();
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let horizontal = a.y == b.y;
            let (index, coordinate, from, to) = if horizontal {
                (&self.vertical, a.y, a.x, b.x)
            } else {
                (&self.horizontal, a.x, a.y, b.y)
            };
            if from == to {
                continue;
            }
            for (&along, line) in index.range((
                std::ops::Bound::Excluded(from.min(to)),
                std::ops::Bound::Excluded(from.max(to)),
            )) {
                for &(path, start, end) in &line.segments {
                    if start < coordinate && coordinate < end {
                        let (x, y) = if horizontal {
                            (along, coordinate)
                        } else {
                            (coordinate, along)
                        };
                        crossings.insert((path, x, y));
                    }
                }
            }
        }
        score.crossings = crossings.len();
        score.cost += score.overlap * 8
            + score.crossings as u128 * CROSSING_COST
            + score.bends as u128 * BEND_COST
            + score.length
            + border.cost();
        score
    }

    pub(in crate::layout) fn insert(&mut self, points: Vec<Point>) {
        let index = self.paths.len();
        self.paths.push(Vec::new());
        self.replace(index, points);
    }

    pub(in crate::layout) fn remove(&mut self, index: usize) {
        let points = std::mem::take(&mut self.paths[index]);
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (lines, coordinate) = if a.y == b.y {
                (&mut self.horizontal, a.y)
            } else {
                (&mut self.vertical, a.x)
            };
            if let Some(line) = lines.get_mut(&coordinate) {
                line.remove(index);
                if line.segments.is_empty() {
                    lines.remove(&coordinate);
                }
            }
        }
    }

    pub(in crate::layout) fn replace(&mut self, path_index: usize, points: Vec<Point>) {
        self.remove(path_index);
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (lines, coordinate, from, to) = if a.y == b.y {
                (&mut self.horizontal, a.y, a.x, b.x)
            } else {
                (&mut self.vertical, a.x, a.y, b.y)
            };
            if from != to {
                lines
                    .entry(coordinate)
                    .or_default()
                    .insert(path_index, from, to);
            }
        }
        self.paths[path_index] = points;
    }

    pub(super) fn occupied_segments(
        &self,
        low: Point,
        high: Point,
    ) -> impl Iterator<Item = (usize, Point, Point)> + '_ {
        self.paths
            .iter()
            .enumerate()
            .flat_map(move |(index, path)| {
                path.windows(2).filter_map(move |p| {
                    let (a, b) = (p[0], p[1]);
                    (a.x.min(b.x) <= high.x
                        && a.x.max(b.x) >= low.x
                        && a.y.min(b.y) <= high.y
                        && a.y.max(b.y) >= low.y)
                        .then_some((index, a, b))
                })
            })
    }

    pub(super) fn grid_conflicts<'a>(
        &'a self,
        coordinates: &[usize],
        horizontal: bool,
    ) -> Vec<GridLine<'a>> {
        let paths = if horizontal {
            &self.horizontal
        } else {
            &self.vertical
        };
        let mut iter = paths.iter().peekable();
        coordinates
            .iter()
            .enumerate()
            .map(|(i, &coordinate)| {
                while iter.next_if(|&(&c, _)| c < coordinate).is_some() {}
                let along = iter
                    .next_if(|&(&c, _)| c == coordinate)
                    .map_or(&[][..], |(_, line)| line.segments.as_slice());
                let mut interior = Interior::Empty;
                if let Some(&next) = coordinates.get(i + 1) {
                    if let Some((_, line)) = iter.next_if(|&(&c, _)| c < next) {
                        interior = if iter.peek().is_some_and(|&(&c, _)| c < next) {
                            Interior::Multiple
                        } else {
                            Interior::Single(&line.segments)
                        };
                    }
                }
                GridLine {
                    along,
                    interior,
                    offset: 0,
                }
            })
            .collect()
    }

    pub(super) fn grid_contacts(
        &self,
        xs: &[usize],
        ys: &[usize],
    ) -> Vec<[borders::GridContact; 2]> {
        self.borders
            .grid_contacts(xs, ys, geometry::relationship_stroke(self.kind()))
    }

    pub(super) fn visible_line(&self, horizontal: bool, coordinate: usize) -> Vec<(usize, usize)> {
        self.borders.visible(
            horizontal,
            coordinate as f64,
            0,
            usize::MAX,
            geometry::relationship_stroke(self.kind()),
            &self.soft,
        )
    }

    pub(super) fn grid_conflict_cost(
        &self,
        a: Point,
        b: Point,
        parallel: &GridLine,
        perpendicular: &GridLine,
        contact: borders::GridContact,
        visible: Option<&[(usize, usize)]>,
    ) -> u128 {
        let horizontal = a.y == b.y;
        let (coordinate, from, to) = if horizontal {
            (a.y, a.x, b.x)
        } else {
            (a.x, a.y, b.y)
        };
        let low = from.min(to);
        let high = from.max(to);
        let overlap = overlap(parallel.along, low, high);
        let crossings = match perpendicular.interior {
            Interior::Empty => 0,
            Interior::Single(line) => distinct_paths(line, coordinate),
            Interior::Multiple => {
                let paths = if horizontal {
                    &self.vertical
                } else {
                    &self.horizontal
                };
                paths
                    .range((
                        std::ops::Bound::Excluded(low),
                        std::ops::Bound::Excluded(high),
                    ))
                    .map(|(_, line)| distinct_paths(&line.segments, coordinate))
                    .sum()
            }
        };
        let border = if let Some(cost) = contact.cost(low, high, visible, self.soft.is_empty()) {
            cost
        } else if visible.is_some() {
            self.borders
                .segment_on_line(
                    a,
                    b,
                    geometry::relationship_stroke(self.kind()),
                    &self.soft,
                    visible,
                )
                .cost()
        } else {
            self.border_cost(a, b, &self.soft)
        };
        overlap * 8 + crossings as u128 * CROSSING_COST + border
    }

    #[cfg(test)]
    pub(in crate::layout) fn segment_cost(&self, a: Point, b: Point) -> u128 {
        self.conflict_cost(a, b) + Self::occlusion_in(&self.soft, a, b)
    }

    #[cfg(test)]
    pub(in crate::layout) fn conflict_cost(&self, a: Point, b: Point) -> u128 {
        let horizontal = a.y == b.y;
        let (parallel, perpendicular, coordinate, from, to) = if horizontal {
            (&self.horizontal, &self.vertical, a.y, a.x, b.x)
        } else {
            (&self.vertical, &self.horizontal, a.x, a.y, b.y)
        };
        let overlap = parallel.get(&coordinate).map_or(0, |c| c.overlap(from, to));
        let crossings = perpendicular
            .range((
                std::ops::Bound::Excluded(from.min(to)),
                std::ops::Bound::Excluded(from.max(to)),
            ))
            .map(|(_, line)| {
                line.segments
                    .iter()
                    .filter(|&&(_, from, to)| from < coordinate && coordinate < to)
                    .map(|&(path, _, _)| path)
                    .collect::<BTreeSet<_>>()
                    .len()
            })
            .sum::<usize>();
        overlap * 8 + crossings as u128 * CROSSING_COST + self.border_cost(a, b, &self.soft)
    }
}

enum Interior<'a> {
    Empty,
    Single(&'a [(usize, usize, usize)]),
    Multiple,
}

pub(super) struct GridLine<'a> {
    pub(super) offset: usize,
    along: &'a [(usize, usize, usize)],
    interior: Interior<'a>,
}

impl GridLine<'_> {
    pub(super) fn is_empty(&self) -> bool {
        self.along.is_empty()
    }
    pub(super) fn junction(&self, coordinate: usize) -> u128 {
        distinct_paths(self.along, coordinate) as u128 * CROSSING_COST
    }
}

fn distinct_paths(segments: &[(usize, usize, usize)], coordinate: usize) -> usize {
    let mut previous = None;
    let mut count = 0;
    for &(path, from, to) in segments {
        if from < coordinate && coordinate < to && previous != Some(path) {
            previous = Some(path);
            count += 1;
        }
    }
    count
}
