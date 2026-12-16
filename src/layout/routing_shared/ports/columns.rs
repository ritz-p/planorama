use super::{Bounds, Point, Side, search};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Position {
    column: usize,
    offset: usize,
    y: usize,
}

#[derive(Default)]
pub(in crate::layout) struct ColumnPaths {
    pub(in crate::layout) gutters: super::gutters::GutterPaths,
    origins: Vec<usize>,
    routes: HashMap<[(Position, usize); 2], Box<[Position]>>,
}

impl ColumnPaths {
    pub(super) const CLEARANCE: usize = 16;
    const MAX_ROUTES: usize = 8192;
    const MAX_POINTS: usize = 12;

    pub(in crate::layout) fn set_columns(&mut self, columns: &[usize]) {
        self.origins.clear();
        self.origins
            .extend(columns.iter().map(|x| x - Self::CLEARANCE));
    }

    fn relative(&self, p: Point) -> Position {
        let column = self.origins.partition_point(|&x| x <= p.x) - 1;
        Position {
            column,
            offset: p.x - self.origins[column],
            y: p.y,
        }
    }

    fn absolute(&self, p: Position) -> Point {
        Point {
            x: self.origins[p.column] + p.offset,
            y: p.y,
        }
    }

    fn monotone(route: &[Point], start: Point, end: Point) -> bool {
        let distance = |a: Point, b: Point| a.x.abs_diff(b.x) as u128 + a.y.abs_diff(b.y) as u128;
        route.windows(2).map(|p| distance(p[0], p[1])).sum::<u128>() == distance(start, end)
    }

    pub(super) async fn search_step(
        &mut self,
        start: Point,
        end: Point,
        sides: (Side, Side),
        obstacles: &[Bounds],
    ) -> Option<Vec<Point>> {
        let key = [
            (self.relative(start), sides.0 as usize),
            (self.relative(end), sides.1 as usize),
        ];
        if let Some(route) = self.routes.get(&key) {
            return Some(route.iter().map(|&p| self.absolute(p)).collect());
        }
        let route = search::search_step(start, end, obstacles, None, Some(sides)).await?;
        if self.routes.len() < Self::MAX_ROUTES
            && route.len() <= Self::MAX_POINTS
            && Self::monotone(&route, start, end)
        {
            self.routes
                .insert(key, route.iter().map(|&p| self.relative(p)).collect());
        }
        Some(route)
    }
}
