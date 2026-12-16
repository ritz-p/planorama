use super::scoring::ShortcutScores;
use super::{Bounds, Point, Scorer, Simplification, ports, simple, simplify};
use crate::layout::{Port, Side, relationship_markers::Terminal};
use crate::model::EdgeKind;

#[cfg(test)]
pub(in crate::layout) fn simplify_routes(
    paths: &mut [Vec<Point>],
    order: impl IntoIterator<Item = usize>,
    obstacles: impl Fn(usize) -> Vec<Bounds>,
) {
    simplify_routes_with_clearances(
        paths,
        order,
        obstacles,
        |_| Vec::new(),
        |_| [Terminal::plain(16); 2],
        |_| EdgeKind::Dependency,
        Scorer::default(),
    );
}

pub(in crate::layout) fn simplify_routes_with_clearances(
    paths: &mut [Vec<Point>],
    order: impl IntoIterator<Item = usize>,
    obstacles: impl Fn(usize) -> Vec<Bounds>,
    soft: impl Fn(usize) -> Vec<super::scoring::Occluder>,
    terminals: impl Fn(usize) -> [Terminal; 2],
    kinds: impl Fn(usize) -> EdgeKind,
    mut scorer: Scorer,
) {
    scorer.truncate(0);
    for path in paths.iter() {
        scorer.insert(path.clone());
    }
    for index in order {
        if paths[index].len() < 3 {
            continue;
        }
        scorer.remove(index);
        scorer.set_kind(kinds(index));
        scorer.set_soft(soft(index));
        paths[index] = simplify_path_with_clearances(
            std::mem::take(&mut paths[index]),
            &obstacles(index),
            &scorer,
            terminals(index),
        );
        scorer.replace(index, paths[index].clone());
    }
}

pub(in crate::layout) fn simplify_path(
    path: Vec<Point>,
    obstacles: &[Bounds],
    scorer: &Scorer,
) -> Vec<Point> {
    simplify_path_with_clearances(path, obstacles, scorer, [Terminal::plain(16); 2])
}

pub(in crate::layout) fn simplify_path_with_clearances(
    path: Vec<Point>,
    obstacles: &[Bounds],
    scorer: &Scorer,
    terminals: [Terminal; 2],
) -> Vec<Point> {
    simplify_candidate(path, obstacles, &mut ShortcutScores::new(scorer), terminals)
}

pub(super) fn simplify_candidate(
    mut path: Vec<Point>,
    obstacles: &[Bounds],
    scores: &mut ShortcutScores<'_>,
    terminals: [Terminal; 2],
) -> Vec<Point> {
    path = simplify(path, Simplification::PreserveReversals);
    if path.len() < 3 {
        return path;
    }
    let port = |a: Point, b: Point| Port {
        point: a,
        side: match a.x.cmp(&b.x) {
            std::cmp::Ordering::Equal => {
                if b.y < a.y {
                    Side::Top
                } else {
                    Side::Bottom
                }
            }
            std::cmp::Ordering::Greater => Side::Left,
            std::cmp::Ordering::Less => Side::Right,
        },
    };
    let start = port(path[0], path[1]);
    let end = port(path[path.len() - 1], path[path.len() - 2]);
    let length = |path: &[Point]| {
        path.windows(2)
            .map(|p| p[0].x.abs_diff(p[1].x) as u128 + p[0].y.abs_diff(p[1].y) as u128)
            .sum::<u128>()
    };
    loop {
        let original_length = length(&path);
        let mut replacement = None;
        let mut baseline = None;
        let mut previous: Option<Vec<Point>> = None;
        'scan: for from in 0..path.len().saturating_sub(2) {
            for to in (from + 2..path.len()).rev() {
                for middle in simple::shortcuts(path[from], path[to]) {
                    let candidate = simplify(
                        path[..from]
                            .iter()
                            .copied()
                            .chain(middle)
                            .chain(path[to + 1..].iter().copied()),
                        Simplification::PreserveReversals,
                    );
                    if candidate.len() > path.len() || candidate == path {
                        continue;
                    }
                    let distance = length(&candidate);
                    if distance > original_length
                        || (distance == original_length && candidate.len() == path.len())
                    {
                        continue;
                    }
                    if previous.as_ref() == Some(&candidate) {
                        continue;
                    }
                    if candidate.windows(3).all(|p| {
                        !((p[0].x == p[1].x && p[1].x == p[2].x)
                            || (p[0].y == p[1].y && p[1].y == p[2].y))
                    }) && ports::valid_with_clearances(
                        &candidate, start, end, obstacles, terminals,
                    ) && scores.improves(&path, &candidate, &mut baseline)
                    {
                        replacement = Some(candidate);
                        break 'scan;
                    }
                    previous = Some(candidate);
                }
            }
        }
        match replacement {
            Some(next) => path = next,
            None => return path,
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/layout/routing_shared/shortcuts.rs"]
mod tests;
