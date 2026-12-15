use super::*;
use crate::layout::Bounds;

#[test]
fn indexed_cost_matches_scanned_cost_in_both_directions() {
    use crate::layout::{Point, routing_shared::Scorer};
    let xs = [0, 5, 10, 18, 30, 45, 60];
    let ys = [0, 4, 8, 16, 25, 40, 60];
    let mut scorer = Scorer::default();
    scorer.set_soft(vec![
        Occluder {
            bounds: Bounds {
                origin: Point { x: 5, y: 8 },
                width: 25,
                height: 17,
            },
            cost: 1,
            step: 2,
        },
        Bounds {
            origin: Point { x: 18, y: 16 },
            width: 27,
            height: 24,
        }
        .into(),
        Bounds {
            origin: Point { x: 1, y: 1 },
            width: 2,
            height: 2,
        }
        .into(),
    ]);
    let grid = Grid::new(&xs, &ys, scorer.soft());
    let point = |i: usize| Point {
        x: xs[i % xs.len()],
        y: ys[i / xs.len()],
    };
    for row in 0..ys.len() {
        for column in 0..xs.len() {
            let from = row * xs.len() + column;
            for to in [
                (column + 1 < xs.len()).then_some(from + 1),
                (row + 1 < ys.len()).then_some(from + xs.len()),
            ]
            .into_iter()
            .flatten()
            {
                assert_eq!(
                    grid.cost(from, to),
                    scorer.segment_cost(point(from), point(to))
                );
                assert_eq!(
                    grid.cost(to, from),
                    scorer.segment_cost(point(to), point(from))
                );
            }
        }
    }
}

#[test]
fn weighted_scan_preserves_open_edges_partial_cells_and_overlapping_masks() {
    use crate::layout::{Point, routing_shared::Scorer};
    let axis = [0, 2, 3, 7, 13, 14, 28, 31, 42];
    let mut scorer = Scorer::default();
    scorer.set_soft(vec![
        Occluder {
            bounds: Bounds {
                origin: Point { x: 1, y: 3 },
                width: 13,
                height: 25,
            },
            cost: 3,
            step: 2,
        },
        Occluder {
            bounds: Bounds {
                origin: Point { x: 3, y: 1 },
                width: 32,
                height: 12,
            },
            cost: 2,
            step: 1,
        },
        Occluder {
            bounds: Bounds {
                origin: Point { x: 15, y: 16 },
                width: 2,
                height: 1,
            },
            cost: 1,
            step: 2,
        },
        Occluder {
            bounds: Bounds {
                origin: Point { x: 2, y: 3 },
                width: 25,
                height: 28,
            },
            cost: 5,
            step: 3,
        },
        Occluder {
            bounds: Bounds {
                origin: Point { x: 42, y: 1 },
                width: 10,
                height: 45,
            },
            cost: 2,
            step: 1,
        },
    ]);
    let grid = Grid::new(&axis, &axis, scorer.soft());
    for (i, &y) in axis.iter().enumerate() {
        for (j, &x) in axis.iter().enumerate() {
            let from = i * axis.len() + j;
            let point = Point { x, y };
            if let Some(&x) = axis.get(j + 1) {
                assert_eq!(
                    grid.cost(from, from + 1),
                    scorer.segment_cost(point, Point { x, y })
                );
            }
            if let Some(&y) = axis.get(i + 1) {
                assert_eq!(
                    grid.cost(from, from + axis.len()),
                    scorer.segment_cost(point, Point { x, y })
                );
            }
        }
    }
}

#[test]
fn empty_occlusion_costs_do_not_allocate_per_grid_point() {
    let cells = Grid::new(&[0, 1, 2], &[1, 2, 3], &[]);
    for lines in [&cells.horizontal, &cells.vertical] {
        assert!(matches!(&lines.costs, Costs::Compact(cells) if cells.capacity() == 0));
        assert_eq!(lines.offsets.capacity(), 0);
    }
    for (a, b) in [(0, 1), (1, 4), (8, 7), (6, 3)] {
        assert_eq!(cells.cost(a, b), 0);
    }
}

#[test]
fn unchanged_lines_share_costs_across_mask_transitions() {
    use crate::layout::{Point, routing_shared::Scorer};
    let axis = [0, 1, 2, 3, 5, 6, 7, 8, 10];
    let inner = [3];
    let mask = Bounds {
        origin: Point { x: 1, y: 1 },
        width: 6,
        height: 6,
    };
    let mut scorer = Scorer::default();
    scorer.set_soft(vec![mask, mask]);
    for (xs, ys) in [
        (&axis[..], &inner[..]),
        (&inner[..], &axis[..]),
        (&axis[..], &axis[..]),
    ] {
        let grid = Grid::new(xs, ys, scorer.soft());
        for (lines, width) in [(&grid.horizontal, xs.len()), (&grid.vertical, ys.len())] {
            let expected_lines = if lines.offsets.len() == axis.len() {
                3
            } else {
                1
            };
            assert!(
                matches!(&lines.costs, Costs::Compact(cells) if cells.len() == width * expected_lines)
            );
            if lines.offsets.len() == axis.len() {
                assert_eq!(
                    lines.offsets,
                    [
                        0,
                        0,
                        width,
                        width,
                        width,
                        width,
                        2 * width,
                        2 * width,
                        2 * width
                    ]
                );
            }
        }
        for (y, &py) in ys.iter().enumerate() {
            for (x, &px) in xs.iter().enumerate() {
                let node = y * xs.len() + x;
                let a = Point { x: px, y: py };
                for (next, b) in [
                    xs.get(x + 1).map(|&x| (node + 1, Point { x, y: py })),
                    ys.get(y + 1)
                        .map(|&y| (node + xs.len(), Point { x: px, y })),
                ]
                .into_iter()
                .flatten()
                {
                    let expected = scorer.segment_cost(a, b);
                    assert_eq!(grid.cost(node, next), expected);
                    assert_eq!(grid.cost(next, node), expected);
                }
            }
        }
    }
}

#[test]
fn mask_cost_width_is_checked_per_axis_and_across_all_masks() {
    use crate::layout::Point;
    let axis = [0, 1, 2, 3];
    let mask = Occluder {
        bounds: Bounds {
            origin: Point { x: 0, y: 0 },
            width: 2,
            height: 3,
        },
        step: 1,
        cost: u32::MAX as u128 / 4,
    };
    let bounds = [mask; 2];
    let grid = Grid::new(&axis, &axis, &bounds);
    assert!(matches!(grid.horizontal.costs, Costs::Compact(_)));
    assert!(matches!(grid.vertical.costs, Costs::Wide(_)));
    let mut future = std::pin::pin!(Grid::new_step(&axis, &axis, &bounds));
    let std::task::Poll::Ready(limited) =
        crate::work::step(future.as_mut(), usize::MAX, true).unwrap()
    else {
        panic!()
    };
    assert!(matches!(limited.horizontal.costs, Costs::Wide(_)));
    for (a, b, expected) in [
        (4, 5, 2 * mask.cost),
        (1, 5, 2 * mask.cost),
        (12, 13, 0),
        (2, 6, 0),
    ] {
        assert_eq!(grid.cost(a, b), expected);
        assert_eq!(limited.cost(b, a), expected);
    }
    let heavy = Occluder {
        cost: u32::MAX as u128,
        ..mask
    };
    let wide = Grid::new(&axis, &axis, &[heavy; 2]);
    assert_eq!(wide.cost(4, 5), 2 * heavy.cost);
    assert_eq!(wide.cost(5, 1), 2 * heavy.cost);
    assert!(!Costs::fits(
        &[Occluder {
            cost: u128::MAX,
            ..mask
        }],
        true
    ));
}
