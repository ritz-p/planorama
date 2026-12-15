use super::{Point, Simplification, simplify};

fn routes(start: Point, end: Point) -> [[Point; 4]; 5] {
    let x = start.x.min(end.x) + start.x.abs_diff(end.x) / 2;
    let y = start.y.min(end.y) + start.y.abs_diff(end.y) / 2;
    [
        [start, end, end, end],
        [
            start,
            Point {
                x: end.x,
                y: start.y,
            },
            end,
            end,
        ],
        [
            start,
            Point {
                x: start.x,
                y: end.y,
            },
            end,
            end,
        ],
        [start, Point { x, y: start.y }, Point { x, y: end.y }, end],
        [start, Point { x: start.x, y }, Point { x: end.x, y }, end],
    ]
}

pub(super) fn candidates(start: Point, end: Point) -> Vec<Vec<Point>> {
    routes(start, end)
        .into_iter()
        .map(|path| simplify(path, Simplification::PreserveReversals))
        .collect()
}

pub(super) fn shortcuts(start: Point, end: Point) -> impl Iterator<Item = [Point; 4]> {
    let aligned = start.x == end.x || start.y == end.y;
    routes(start, end)
        .into_iter()
        .skip(usize::from(!aligned))
        .take(if aligned { 1 } else { 4 })
}

#[cfg(test)]
#[path = "../../../tests/unit/layout/routing_shared/simple.rs"]
mod tests;
