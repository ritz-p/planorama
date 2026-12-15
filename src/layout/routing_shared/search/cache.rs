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

struct Unscored {
    start: Point,
    end: Point,
    ports: Option<(Side, Side)>,
    obstacles: Vec<Bounds>,
    exact: bool,
    path: Option<Vec<Point>>,
}

struct Entry {
    start: Point,
    end: Point,
    ports: Option<(Side, Side)>,
    kind: EdgeKind,
    low: Point,
    high: Point,
    extent: [Point; 2],
    xs: Vec<usize>,
    ys: Vec<usize>,
    obstacles: Vec<Bounds>,
    frames: Vec<Frame>,
    soft: Vec<Occluder>,
    segments: Box<[(usize, Point, Point)]>,
    path: Vec<Point>,
}

fn within(axis: &[usize], low: usize, high: usize) -> &[usize] {
    &axis[axis.partition_point(|&value| value < low)..axis.partition_point(|&value| value <= high)]
}

fn masks(scorer: &Scorer, [lo, hi]: [Point; 2]) -> impl Iterator<Item = Occluder> + '_ {
    scorer.soft().iter().copied().filter(move |m| {
        m.step != 1
            || m.origin.x <= hi.x
                && m.right() >= lo.x
                && m.origin.y <= hi.y
                && m.origin.y + m.height >= lo.y
    })
}

#[derive(Default)]
pub(in crate::layout::routing_shared) struct Cache {
    entries: VecDeque<Entry>,
    unscored: VecDeque<Unscored>,
}

impl Cache {
    const MAX_ENTRIES: usize = 64;
    const MAX_PAYLOAD: usize = 64 * 1024;

    const MAX_UNSCORED_PAYLOAD: usize = 16 * 1024;

    pub(super) async fn unscored_step(
        &mut self,
        start: Point,
        end: Point,
        obstacles: &[Bounds],
        ports: Option<(Side, Side)>,
        exact: bool,
    ) -> Option<Vec<Point>> {
        if let Some(entry) = self.unscored.iter().rev().find(|e| {
            e.start == start
                && e.end == end
                && e.ports == ports
                && e.exact == exact
                && e.obstacles == obstacles
        }) {
            return entry.path.clone();
        }
        let path = super::traverse_step(start, end, obstacles, None, ports, exact, None).await;
        if std::mem::size_of_val(obstacles)
            + std::mem::size_of_val(path.as_deref().unwrap_or_default())
            <= Self::MAX_UNSCORED_PAYLOAD
        {
            if self.unscored.len() == Self::MAX_ENTRIES {
                self.unscored.pop_front();
            }
            self.unscored.push_back(Unscored {
                start,
                end,
                ports,
                obstacles: obstacles.to_vec(),
                exact,
                path: path.clone(),
            });
        }
        path
    }

    pub(super) fn lookup(&self, r: &Request<'_>) -> Option<Vec<Point>> {
        self.entries
            .iter()
            .rev()
            .find(|e| {
                e.start == r.start
                    && e.end == r.end
                    && e.ports == r.ports
                    && e.kind == r.scorer.kind()
                    && e.xs == within(r.xs, e.extent[0].x, e.extent[1].x)
                    && e.ys == within(r.ys, e.extent[0].y, e.extent[1].y)
                    && e.obstacles == r.obstacles
                    && e.frames == r.scorer.border_frames()
                    && masks(r.scorer, e.extent).eq(e.soft.iter().copied())
                    && r.scorer
                        .occupied_segments(e.low, e.high)
                        .eq(e.segments.iter().copied())
            })
            .map(|e| e.path.clone())
    }

    pub(super) fn insert(
        &mut self,
        r: Request<'_>,
        path: &[Point],
        cost: u128,
        visited: [Point; 2],
    ) {
        let (initial, terminal) = super::directions(r.ports);
        let direct = super::remaining_cost(r.start, r.end, initial, terminal, true);
        let margin = usize::try_from(cost.saturating_sub(direct) / 2).unwrap_or(usize::MAX);
        let min = Point {
            x: r.start.x.min(r.end.x).saturating_sub(margin),
            y: r.start.y.min(r.end.y).saturating_sub(margin),
        };
        let max = Point {
            x: r.start.x.max(r.end.x).saturating_add(margin),
            y: r.start.y.max(r.end.y).saturating_add(margin),
        };
        let extent = [min, max];
        let low = Point {
            x: min.x.max(visited[0].x),
            y: min.y.max(visited[0].y),
        };
        let high = Point {
            x: max.x.min(visited[1].x),
            y: max.y.min(visited[1].y),
        };
        let xs = within(r.xs, min.x, max.x);
        let ys = within(r.ys, min.y, max.y);
        let size = std::mem::size_of_val(xs)
            + std::mem::size_of_val(ys)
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
            extent,
            xs: xs.to_vec(),
            ys: ys.to_vec(),
            obstacles: r.obstacles.to_vec(),
            frames: r.scorer.border_frames().to_vec(),
            soft: masks(r.scorer, extent).collect(),
            segments: segments.into_boxed_slice(),
            path: path.to_vec(),
        });
    }
}
