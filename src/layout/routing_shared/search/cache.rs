use super::super::{borders::Frame, scoring::Occluder};
use super::{Bounds, Point, Scorer, Side};
use crate::model::EdgeKind;
use std::collections::VecDeque;

pub(super) struct Request<'a> {
    pub start: Point,
    pub end: Point,
    pub ports: Option<(Side, Side)>,
    pub obstacles: &'a [Bounds],
    pub scorer: &'a Scorer,
    pub xs: &'a [usize],
    pub ys: &'a [usize],
}

struct Entry {
    start: Point,
    end: Point,
    ports: Option<(Side, Side)>,
    kind: EdgeKind,
    low: Point,
    high: Point,
    xs: Vec<usize>,
    ys: Vec<usize>,
    obstacles: Vec<Bounds>,
    frames: Vec<Frame>,
    soft: Vec<Occluder>,
    segments: Box<[(usize, Point, Point)]>,
    path: Vec<Point>,
}

#[derive(Default)]
pub(in crate::layout::routing_shared) struct Cache {
    entries: VecDeque<Entry>,
}

impl Cache {
    const MAX_ENTRIES: usize = 64;
    const MAX_PAYLOAD: usize = 64 * 1024;

    pub(super) fn lookup(&self, r: &Request<'_>) -> Option<Vec<Point>> {
        self.entries
            .iter()
            .rev()
            .find(|e| {
                e.start == r.start
                    && e.end == r.end
                    && e.ports == r.ports
                    && e.kind == r.scorer.kind()
                    && e.xs == r.xs
                    && e.ys == r.ys
                    && e.obstacles == r.obstacles
                    && e.frames == r.scorer.border_frames()
                    && e.soft == r.scorer.soft()
                    && r.scorer
                        .occupied_segments(e.low, e.high)
                        .eq(e.segments.iter().copied())
            })
            .map(|e| e.path.clone())
    }

    pub(super) fn insert(&mut self, r: Request<'_>, path: &[Point], cost: u128) {
        let (initial, terminal) = super::directions(r.ports);
        let direct = super::remaining_cost(r.start, r.end, initial, terminal, true);
        let margin = usize::try_from(cost.saturating_sub(direct) / 2).unwrap_or(usize::MAX);
        let low = Point {
            x: r.start.x.min(r.end.x).saturating_sub(margin),
            y: r.start.y.min(r.end.y).saturating_sub(margin),
        };
        let high = Point {
            x: r.start.x.max(r.end.x).saturating_add(margin),
            y: r.start.y.max(r.end.y).saturating_add(margin),
        };
        let size = std::mem::size_of_val(r.xs)
            + std::mem::size_of_val(r.ys)
            + std::mem::size_of_val(r.obstacles)
            + std::mem::size_of_val(r.scorer.border_frames())
            + std::mem::size_of_val(r.scorer.soft())
            + std::mem::size_of_val(path);
        let capacity =
            (Self::MAX_PAYLOAD.saturating_sub(size)) / std::mem::size_of::<(usize, Point, Point)>();
        let segments: Vec<_> = r
            .scorer
            .occupied_segments(low, high)
            .take(capacity)
            .collect();
        if segments.len() == capacity {
            return;
        }
        if self.entries.len() == Self::MAX_ENTRIES {
            self.entries.pop_front();
        }
        self.entries.push_back(Entry {
            start: r.start,
            end: r.end,
            ports: r.ports,
            kind: r.scorer.kind(),
            low,
            high,
            xs: r.xs.to_vec(),
            ys: r.ys.to_vec(),
            obstacles: r.obstacles.to_vec(),
            frames: r.scorer.border_frames().to_vec(),
            soft: r.scorer.soft().to_vec(),
            segments: segments.into_boxed_slice(),
            path: path.to_vec(),
        });
    }
}
