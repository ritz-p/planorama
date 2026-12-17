use super::super::{
    borders::{GridContact, GridContacts},
    scoring::GridLine,
};
use super::{Point, Scorer, occlusion};

type Intervals = Box<[(usize, usize)]>;

#[derive(Default)]
struct Visibility {
    lines: Vec<Option<Intervals>>,
    remaining: usize,
}

impl Visibility {
    const MAX_INTERVALS: usize = 65_536;
    const MIN_MASKS: usize = 8;

    fn new(rows: usize, columns: usize, scorer: &Scorer) -> Self {
        if crate::work::limited()
            || scorer.soft().len() < Self::MIN_MASKS
            || scorer.border_frames().is_empty()
        {
            return Self::default();
        }
        Self {
            lines: vec![None; rows + columns],
            remaining: Self::MAX_INTERVALS,
        }
    }

    fn get(
        &mut self,
        scorer: &Scorer,
        index: usize,
        horizontal: bool,
        coordinate: usize,
    ) -> Option<&[(usize, usize)]> {
        let entry = self.lines.get_mut(index)?;
        if entry.is_none() {
            if self.remaining == 0 {
                return None;
            }
            let line = scorer.visible_line(horizontal, coordinate);
            if line.len() > self.remaining {
                self.remaining = 0;
                return None;
            }
            self.remaining -= line.len();
            *entry = Some(line.into_boxed_slice());
        }
        entry.as_deref()
    }
}

const PAGED_CELLS: usize = 1 << 18;
const PAGE_CELLS: usize = 256;
type SegmentPage = Box<[[u16; 2]; PAGE_CELLS]>;

enum Segments {
    Dense(Vec<[u16; 2]>),
    Paged(Vec<Option<SegmentPage>>),
}

impl Segments {
    async fn new_step(size: usize) -> Self {
        if crate::work::unlimited() && size >= PAGED_CELLS {
            Self::Paged(vec![None; size.div_ceil(PAGE_CELLS)])
        } else {
            Self::Dense(crate::work::filled_vec([0; 2], size).await)
        }
    }

    #[inline]
    fn cell(&mut self, index: usize) -> &mut [u16; 2] {
        match self {
            Self::Dense(cells) => &mut cells[index],
            Self::Paged(pages) => {
                let page =
                    pages[index / PAGE_CELLS].get_or_insert_with(|| Box::new([[0; 2]; PAGE_CELLS]));
                &mut page[index % PAGE_CELLS]
            }
        }
    }
}

pub(super) struct Grid<'a> {
    scorer: &'a Scorer,
    columns: usize,
    visibility: Visibility,
    horizontal: Vec<GridLine<'a>>,
    vertical: Vec<GridLine<'a>>,
    contacts: Option<GridContacts>,
    segments: Segments,
    junctions: Vec<u16>,
    pub(super) occlusion: occlusion::Grid,
    #[cfg(test)]
    evaluations: [usize; 2],
}

impl<'a> Grid<'a> {
    #[cfg(test)]
    pub fn new(xs: &[usize], ys: &[usize], scorer: &'a Scorer) -> Self {
        crate::work::complete(Self::new_step(xs, ys, scorer))
    }

    pub async fn new_step(xs: &[usize], ys: &[usize], scorer: &'a Scorer) -> Self {
        let mut horizontal = scorer.grid_conflicts(ys, true);
        let mut vertical = scorer.grid_conflicts(xs, false);
        let mut slots = 0;
        for (lines, stride) in [(&mut horizontal, xs.len()), (&mut vertical, ys.len())] {
            for line in lines.iter_mut().filter(|line| !line.is_empty()) {
                line.offset = slots;
                slots += stride;
            }
        }
        Self {
            scorer,
            columns: xs.len(),
            visibility: Visibility::new(ys.len(), xs.len(), scorer),
            horizontal,
            vertical,
            contacts: (!crate::work::limited()).then(|| scorer.grid_contacts(xs, ys)),
            segments: Segments::new_step(xs.len() * ys.len()).await,
            junctions: crate::work::filled_vec(0, slots).await,
            occlusion: occlusion::Grid::new_step(xs, ys, scorer.soft()).await,
            #[cfg(test)]
            evaluations: [0; 2],
        }
    }

    #[inline]
    pub fn segment(&mut self, from: usize, to: usize, a: Point, b: Point) -> u128 {
        let vertical = usize::from(a.y != b.y);
        let cost = &mut self.segments.cell(from.min(to))[vertical];
        if *cost == 0 {
            let index = from.min(to);
            let row = &self.horizontal[index / self.columns];
            let column = &self.vertical[index % self.columns];
            let (parallel, perpendicular) = if vertical == 1 {
                (column, row)
            } else {
                (row, column)
            };
            let contact = self
                .contacts
                .as_ref()
                .map_or(GridContact::SCAN, |c| c.get(index, vertical));
            let visible = if contact == GridContact::default() {
                None
            } else if vertical == 1 {
                self.visibility.get(
                    self.scorer,
                    self.horizontal.len() + index % self.columns,
                    false,
                    a.x,
                )
            } else {
                self.visibility
                    .get(self.scorer, index / self.columns, true, a.y)
            };
            let exact =
                self.scorer
                    .grid_conflict_cost(a, b, parallel, perpendicular, contact, visible)
                    + self.occlusion.cost(from, to);
            if exact >= u16::MAX as u128 {
                return exact;
            }
            *cost = exact as u16 + 1;
            #[cfg(test)]
            {
                self.evaluations[0] += 1;
            }
        }
        (*cost - 1) as u128
    }

    #[inline]
    pub fn junction(&mut self, node: usize, point: Point, horizontal: bool) -> u128 {
        let (line, coord, index) = if horizontal {
            (
                &self.vertical[node % self.columns],
                point.y,
                node / self.columns,
            )
        } else {
            (
                &self.horizontal[node / self.columns],
                point.x,
                node % self.columns,
            )
        };
        if line.is_empty() {
            return 0;
        }
        let cost = &mut self.junctions[line.offset + index];
        if *cost == 0 {
            let exact = line.junction(coord);
            if exact >= u16::MAX as u128 {
                return exact;
            }
            *cost = exact as u16 + 1;
            #[cfg(test)]
            {
                self.evaluations[1] += 1;
            }
        }
        (*cost - 1) as u128
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/layout/routing_shared/search/costs.rs"]
mod tests;
