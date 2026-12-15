use super::super::scoring::GridLine;
use super::{Point, Scorer, occlusion};

pub(super) struct Grid<'a> {
    scorer: &'a Scorer,
    columns: usize,
    horizontal: Vec<GridLine<'a>>,
    vertical: Vec<GridLine<'a>>,
    contacts: Option<Vec<[bool; 2]>>,
    segments: Vec<[u32; 2]>,
    junctions: Vec<[u32; 2]>,
    occlusion: occlusion::Grid,
    #[cfg(test)]
    evaluations: [usize; 2],
}

impl<'a> Grid<'a> {
    #[cfg(test)]
    pub fn new(xs: &[usize], ys: &[usize], scorer: &'a Scorer) -> Self {
        crate::work::complete(Self::new_step(xs, ys, scorer))
    }

    pub async fn new_step(xs: &[usize], ys: &[usize], scorer: &'a Scorer) -> Self {
        Self {
            scorer,
            columns: xs.len(),
            horizontal: scorer.grid_conflicts(ys, true),
            vertical: scorer.grid_conflicts(xs, false),
            contacts: (!crate::work::limited()).then(|| scorer.grid_contacts(xs, ys)),
            segments: crate::work::filled_vec([0; 2], xs.len() * ys.len()).await,
            junctions: crate::work::filled_vec([0; 2], xs.len() * ys.len()).await,
            occlusion: occlusion::Grid::new_step(xs, ys, scorer.soft()).await,
            #[cfg(test)]
            evaluations: [0; 2],
        }
    }

    pub fn segment(&mut self, from: usize, to: usize, a: Point, b: Point) -> u128 {
        let vertical = usize::from(a.y != b.y);
        let cost = &mut self.segments[from.min(to)][vertical];
        if *cost == 0 {
            let index = from.min(to);
            let row = &self.horizontal[index / self.columns];
            let column = &self.vertical[index % self.columns];
            let (parallel, perpendicular) = if vertical == 1 {
                (column, row)
            } else {
                (row, column)
            };
            let exact = self.scorer.grid_conflict_cost(
                a,
                b,
                parallel,
                perpendicular,
                self.contacts.as_ref().is_none_or(|c| c[index][vertical]),
            ) + self.occlusion.cost(from, to);
            if exact >= u32::MAX as u128 {
                return exact;
            }
            *cost = exact as u32 + 1;
            #[cfg(test)]
            {
                self.evaluations[0] += 1;
            }
        }
        (*cost - 1) as u128
    }

    pub fn junction(&mut self, node: usize, point: Point, horizontal: bool) -> u128 {
        let cost = &mut self.junctions[node][usize::from(!horizontal)];
        if *cost == 0 {
            let exact = if horizontal {
                self.vertical[node % self.columns].junction(point.y)
            } else {
                self.horizontal[node / self.columns].junction(point.x)
            };
            if exact >= u32::MAX as u128 {
                return exact;
            }
            *cost = exact as u32 + 1;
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
