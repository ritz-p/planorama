use super::*;

#[test]
fn repeated_grid_states_share_exact_segment_and_junction_costs() {
    use crate::layout::Bounds;
    let xs = [10, 20, 30, 40];
    let ys = [10, 20, 30, 40];
    let mut scorer = Scorer::default();
    for _ in 0..2 {
        scorer.insert(vec![Point { x: 10, y: 20 }, Point { x: 40, y: 20 }]);
    }
    scorer.insert(vec![Point { x: 25, y: 10 }, Point { x: 25, y: 40 }]);
    scorer.set_soft(vec![Bounds {
        origin: Point { x: 15, y: 15 },
        width: 20,
        height: 20,
    }]);
    let mut grid = Grid::new(&xs, &ys, &scorer);
    let point = |i: usize| Point {
        x: xs[i % xs.len()],
        y: ys[i / xs.len()],
    };
    for _ in 0..3 {
        for node in 0..xs.len() * ys.len() {
            for to in [
                (node % xs.len() + 1 < xs.len()).then_some(node + 1),
                (node / xs.len() + 1 < ys.len()).then_some(node + xs.len()),
            ]
            .into_iter()
            .flatten()
            {
                let expected = scorer.segment_cost(point(node), point(to));
                assert_eq!(grid.segment(node, to, point(node), point(to)), expected);
                assert_eq!(grid.segment(to, node, point(to), point(node)), expected);
            }
            for horizontal in [false, true] {
                assert_eq!(
                    grid.junction(node, point(node), horizontal),
                    scorer.junction_cost(point(node), horizontal)
                );
            }
        }
    }
    assert_eq!(grid.junctions.len(), xs.len());
    assert_eq!(grid.evaluations, [24, 4]);
}

#[test]
fn indexed_conflicts_match_path_sets_after_replacement_and_reversals() {
    let mut scorer = Scorer::default();
    let point = |x, y| Point { x, y };
    for x in [15, 20, 20, 15, 35, 38] {
        scorer.insert(vec![
            point(x, 0),
            point(x, 40),
            point(x, 10),
            point(40, 10),
            point(10, 10),
        ]);
    }
    scorer.replace(1, vec![point(0, 15), point(40, 15), point(0, 15)]);
    scorer.remove(0);
    scorer.set_borders(&[crate::layout::Bounds {
        origin: point(5, 5),
        width: 20,
        height: 17,
    }]);
    let xs = [0, 10, 20, 30, 40];
    let ys = [0, 10, 20, 40];
    let mut grid = Grid::new(&xs, &ys, &scorer);
    for (row, &y) in ys.iter().enumerate() {
        for (column, &x) in xs.iter().enumerate() {
            let node = row * xs.len() + column;
            let a = point(x, y);
            for horizontal in [true, false] {
                let neighbor = if horizontal {
                    xs.get(column + 1).map(|&nx| (node + 1, point(nx, y)))
                } else {
                    ys.get(row + 1).map(|&ny| (node + xs.len(), point(x, ny)))
                };
                if let Some((next, b)) = neighbor {
                    let expected = scorer.segment_cost(a, b);
                    assert_eq!(grid.segment(next, node, b, a), expected);
                    assert_eq!(grid.segment(node, next, a, b), expected);
                }
                assert_eq!(
                    grid.junction(node, a, horizontal),
                    scorer.junction_cost(a, horizontal)
                );
            }
        }
    }
}

#[test]
fn segment_costs_above_cache_range_keep_full_precision() {
    let mut scorer = Scorer::default();
    let a = Point { x: 1, y: 1 };
    let b = Point { x: 3, y: 1 };
    scorer.set_soft(vec![crate::layout::routing_shared::scoring::Occluder {
        bounds: crate::layout::Bounds {
            origin: Point { x: 0, y: 0 },
            width: 4,
            height: 2,
        },
        cost: usize::MAX as u128,
        step: 1,
    }]);
    let mut grid = Grid::new(&[1, 3], &[1], &scorer);
    let expected = 2 * usize::MAX as u128;
    assert_eq!(grid.segment(0, 1, a, b), expected);
    assert_eq!(grid.segment(1, 0, b, a), expected);
}

#[test]
fn grid_border_filter_preserves_rounded_and_masked_costs() {
    use crate::layout::Bounds;
    use crate::model::EdgeKind;
    let point = |x, y| Point { x, y };
    let xs = [0, 2, 32, 39, 40, 41, 46, 49, 90, 101, 174, 212, 250];
    let ys = [0, 3, 30, 32, 38, 40, 42, 47, 63, 79, 80, 81, 97, 220];
    let mut scorer = Scorer::default();
    scorer.set_borders(&[
        Bounds {
            origin: point(40, 40),
            width: 50,
            height: 40,
        },
        Bounds {
            origin: point(130, 28),
            width: 12,
            height: 15,
        },
    ]);
    scorer.set_soft(vec![Bounds {
        origin: point(58, 25),
        width: 17,
        height: 28,
    }]);
    for kind in [EdgeKind::Dependency, EdgeKind::Connection] {
        scorer.set_kind(kind);
        let mut grid = Grid::new(&xs, &ys, &scorer);
        assert_eq!(
            std::array::from_fn(|axis| grid.contacts.as_ref().unwrap().get(0, axis)),
            [GridContact::default(); 2]
        );
        let mut future = std::pin::pin!(Grid::new_step(&xs, &ys, &scorer));
        let std::task::Poll::Ready(mut limited) =
            crate::work::step(future.as_mut(), usize::MAX, true).unwrap()
        else {
            panic!()
        };
        assert!(limited.contacts.is_none());
        for (y, &py) in ys.iter().enumerate() {
            for (x, &px) in xs.iter().enumerate() {
                let node = y * xs.len() + x;
                let a = point(px, py);
                for (next, b) in [
                    xs.get(x + 1).map(|&x| (node + 1, point(x, py))),
                    ys.get(y + 1).map(|&y| (node + xs.len(), point(px, y))),
                ]
                .into_iter()
                .flatten()
                {
                    let expected = scorer.segment_cost(a, b);
                    assert_eq!(grid.segment(node, next, a, b), expected);
                    assert_eq!(grid.segment(next, node, b, a), expected);
                    assert_eq!(limited.segment(node, next, a, b), expected);
                }
            }
        }
    }
}

#[test]
fn line_visibility_matches_independent_segments_with_partial_masks() {
    use crate::layout::{Bounds, routing_shared::scoring::Occluder};
    let axis = [0, 12, 18, 20, 21, 23, 30, 40, 52, 68, 75, 80, 81, 90, 130];
    let mut scorer = Scorer::default();
    scorer.set_borders(&[Bounds {
        origin: Point { x: 20, y: 20 },
        width: 60,
        height: 60,
    }]);
    let mut masks: Vec<_> = (0..8)
        .map(|i| Occluder {
            bounds: Bounds {
                origin: Point {
                    x: 12 + i * 8,
                    y: 12 + i * 8,
                },
                width: 18,
                height: 22,
            },
            cost: 2,
            step: 1,
        })
        .collect();
    masks.push(Occluder {
        bounds: Bounds {
            origin: Point { x: 45, y: 10 },
            width: 12,
            height: 24,
        },
        cost: 1,
        step: 2,
    });
    scorer.set_soft(masks);
    let mut grid = Grid::new(&axis, &axis, &scorer);
    for (i, &y) in axis.iter().enumerate() {
        for (j, &x) in axis.iter().enumerate() {
            let node = i * axis.len() + j;
            let a = Point { x, y };
            for (next, b) in [
                axis.get(j + 1).map(|&x| (node + 1, Point { x, y })),
                axis.get(i + 1)
                    .map(|&y| (node + axis.len(), Point { x, y })),
            ]
            .into_iter()
            .flatten()
            {
                let cost = scorer.segment_cost(a, b);
                assert_eq!(grid.segment(node, next, a, b), cost);
                assert_eq!(grid.segment(next, node, b, a), cost);
            }
        }
    }
    assert!(grid.visibility.lines[3].is_some());
    assert!(grid.visibility.lines[axis.len() + 3].is_some());
    let mut small = Visibility::new(axis.len(), axis.len(), &scorer);
    small.remaining = 1;
    assert!(small.get(&scorer, 3, true, 20).is_none());
    assert_eq!(small.remaining, 0);
    assert!(small.get(&scorer, 0, true, 0).is_none());
    let mut future = std::pin::pin!(Grid::new_step(&axis, &axis, &scorer));
    let std::task::Poll::Ready(limited) =
        crate::work::step(future.as_mut(), usize::MAX, true).unwrap()
    else {
        panic!()
    };
    assert!(limited.visibility.lines.is_empty());
}

#[test]
fn straight_grid_weights_accumulate_and_fall_back_on_saturation() {
    use crate::layout::Bounds;
    let axis = [20, 30, 70];
    let frame = Bounds {
        origin: Point { x: 20, y: 20 },
        width: 60,
        height: 60,
    };
    let mut scorer = Scorer::default();
    scorer.set_borders(&[frame]);
    let a = Point { x: 30, y: 20 };
    let b = Point { x: 70, y: 20 };
    let single = scorer.segment_cost(a, b);
    assert!(single > 0);
    for count in [2, 32] {
        scorer.set_borders(&vec![frame; count]);
        let mut grid = Grid::new(&axis, &axis, &scorer);
        let contacts = grid.contacts.as_ref().unwrap();
        assert_eq!(
            std::array::from_fn(|axis| contacts.get(0, axis)),
            [GridContact::SCAN; 2]
        );
        let weight = contacts.get(1, 0);
        assert_eq!(weight, contacts.get(3, 1));
        let expected = single * count as u128;
        if count == 2 {
            assert_eq!(weight.cost(30, 70, None, true), Some(expected));
            assert_eq!(weight.cost(30, 70, None, false), None);
            assert_eq!(
                weight.cost(30, 70, Some(&[(0, 40), (60, 80)]), false),
                Some(expected / 2)
            );
        } else {
            assert_eq!(weight, GridContact::SCAN);
        }
        assert_eq!(scorer.segment_cost(a, b), expected);
        assert_eq!(grid.segment(1, 2, a, b), expected);
        assert_eq!(grid.segment(2, 1, b, a), expected);
        assert_eq!(
            grid.segment(3, 6, Point { x: 20, y: 30 }, Point { x: 20, y: 70 }),
            expected
        );
    }
}

#[test]
fn grid_weights_preserve_rounded_large_coordinates() {
    use crate::layout::Bounds;
    let Ok(origin) = usize::try_from(1u64 << 54) else {
        return;
    };
    let mut scorer = Scorer::default();
    scorer.set_borders(&[Bounds {
        origin: Point { x: origin, y: 20 },
        width: 80,
        height: 60,
    }]);
    let a = Point {
        x: origin + 17,
        y: 20,
    };
    let b = Point {
        x: origin + 31,
        y: 20,
    };
    let mut grid = Grid::new(&[a.x, b.x], &[20], &scorer);
    assert_eq!(grid.contacts.as_ref().unwrap().get(0, 0), GridContact::SCAN);
    assert_eq!(grid.segment(0, 1, a, b), scorer.segment_cost(a, b));
}

#[test]
fn segment_cache_reserves_zero_without_truncating_large_costs() {
    let a = Point { x: 1, y: 1 };
    let b = Point { x: 2, y: 1 };
    let limit = u16::MAX as u128;
    for cost in [0, limit - 1, limit, limit + 1] {
        let mut scorer = Scorer::default();
        scorer.set_soft(vec![crate::layout::routing_shared::scoring::Occluder {
            bounds: crate::layout::Bounds {
                origin: Point { x: 0, y: 0 },
                width: 3,
                height: 2,
            },
            cost,
            step: 1,
        }]);
        for size in [2, PAGED_CELLS] {
            let mut grid = Grid::new(&[1, 2], &[1], &scorer);
            grid.segments = crate::work::complete(Segments::new_step(size));
            assert_eq!(grid.segment(0, 1, a, b), cost);
            assert_eq!(grid.segment(1, 0, b, a), cost);
            assert_eq!(grid.evaluations[0], usize::from(cost < limit));
            assert_eq!(
                grid.segments.cell(0)[0],
                if cost < limit { cost as u16 + 1 } else { 0 }
            );
        }
    }
}

#[test]
fn segment_pages_only_allocate_for_touched_cells_in_unlimited_searches() {
    let threshold = 262_144;
    let size = threshold + 1;
    let mut segments = crate::work::complete(Segments::new_step(size));
    let allocated = |cache: &Segments| {
        let Segments::Paged(pages) = cache else {
            panic!("expected paged segment costs")
        };
        pages.iter().flatten().count()
    };
    assert_eq!(
        allocated(&crate::work::complete(Segments::new_step(threshold))),
        0
    );
    assert_eq!(allocated(&segments), 0);
    *segments.cell(PAGE_CELLS - 1) = [1, 2];
    segments.cell(PAGE_CELLS)[1] = 3;
    segments.cell(size - 1)[0] = 4;
    assert_eq!(*segments.cell(0), [0, 0]);
    assert_eq!(*segments.cell(PAGE_CELLS - 1), [1, 2]);
    assert_eq!(*segments.cell(PAGE_CELLS), [0, 3]);
    assert_eq!(*segments.cell(size - 1), [4, 0]);
    assert_eq!(allocated(&segments), 3);
    assert!(matches!(
        crate::work::complete(Segments::new_step(threshold - 1)),
        Segments::Dense(_)
    ));
    for (budget, limited) in [(usize::MAX, true), (1, false)] {
        let mut setup = std::pin::pin!(Segments::new_step(size));
        let result = crate::work::step(setup.as_mut(), budget, limited).unwrap();
        assert!(
            matches!(result, std::task::Poll::Ready(Segments::Dense(cells)) if cells.len() == size)
        );
    }
}
