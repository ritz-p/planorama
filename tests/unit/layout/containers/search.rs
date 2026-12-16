use super::*;
use frontier::{Frontier, STANDARD_COST_BITS};

#[test]
fn initial_stub_bend_can_outweigh_a_short_overlap() {
    let start = Point { x: 116, y: 100 };
    let end = Point { x: 516, y: 220 };
    let obstacles = [Bounds {
        origin: Point { x: 207, y: 148 },
        width: 100,
        height: 60,
    }];
    let mut scorer = Scorer::default();
    scorer.insert(vec![start, Point { x: 119, y: 100 }]);

    assert_eq!(
        find_path(start, end, &obstacles, Some(&scorer)),
        vec![start, Point { x: 516, y: 100 }, end]
    );
}

#[test]
fn terminal_stub_bend_is_charged_before_selecting_the_destination() {
    let start = Point { x: 516, y: 100 };
    let end = Point { x: 116, y: 210 };
    let obstacles = [Bounds {
        origin: Point { x: 308, y: 117 },
        width: 100,
        height: 60,
    }];
    let mut scorer = Scorer::default();
    scorer.insert(vec![end, Point { x: 120, y: 210 }]);

    assert_eq!(
        find_path(start, end, &obstacles, Some(&scorer)),
        vec![start, Point { x: 516, y: 210 }, end]
    );
}

#[test]
fn horizontal_stub_crossings_do_not_add_an_avoidable_bend() {
    for (start, end, junction, source) in [
        (
            Point { x: 116, y: 100 },
            Point { x: 516, y: 220 },
            Point { x: 116, y: 100 },
            true,
        ),
        (
            Point { x: 516, y: 100 },
            Point { x: 116, y: 220 },
            Point { x: 116, y: 220 },
            false,
        ),
    ] {
        let obstacles = [Bounds {
            origin: Point { x: 207, y: 148 },
            width: 100,
            height: 60,
        }];
        let mut scorer = Scorer::default();
        scorer.insert(vec![
            Point {
                x: junction.x,
                y: junction.y - 10,
            },
            Point {
                x: junction.x,
                y: junction.y + 10,
            },
        ]);
        let path = find_path(start, end, &obstacles, Some(&scorer));
        let segment = if source {
            &path[..2]
        } else {
            &path[path.len() - 2..]
        };
        assert_eq!(
            segment[0].y, segment[1].y,
            "continue through the crossing: {path:?}"
        );
    }
}

#[test]
fn shortest_reference_includes_required_hard_obstacle_detours() {
    let start = Point { x: 100, y: 200 };
    let end = Point { x: 500, y: 200 };
    let barrier = Bounds {
        origin: Point { x: 250, y: 100 },
        width: 100,
        height: 200,
    };
    let path = shortest(start, end, &[barrier], (Side::Right, Side::Left)).unwrap();
    assert!(
        path.windows(2)
            .all(|p| !super::super::crosses(p[0], p[1], barrier))
    );
    assert_eq!(
        crate::layout::metrics::measure(&[path]).total_path_length,
        600
    );
}

#[test]
fn remaining_bound_is_consistent_for_every_axis_and_terminal_turn() {
    let end = Point { x: 1, y: 1 };
    for x in 0..3 {
        for y in 0..3 {
            let a = Point { x, y };
            for b in [Point { x: (x + 1) % 3, y }, Point { x, y: (y + 1) % 3 }] {
                let next = if a.x == b.x { 2 } else { 1 };
                for initial in [1, 2] {
                    for last in [1, 2] {
                        for scored in [true, false] {
                            let turns =
                                u128::from(initial != next) + u128::from(b == end && next != last);
                            let step = (a.x.abs_diff(b.x) + a.y.abs_diff(b.y)) as u128
                                + if scored {
                                    turns * super::super::scoring::BEND_COST
                                } else {
                                    0
                                };
                            assert!(
                                remaining_cost(a, end, initial, last, scored)
                                    <= step + remaining_cost(b, end, next, last, scored)
                            );
                            assert_eq!(remaining_cost(end, end, initial, last, scored), 0);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn local_routes_and_forced_detours_match_the_full_grid() {
    let start = Point { x: 1400, y: 1500 };
    let end = Point { x: 1600, y: 1500 };
    let mut scorer = Scorer::default();
    for coordinate in (0..=3000).step_by(20) {
        scorer
            .routing_axes
            .extend([(true, coordinate), (false, coordinate)]);
    }
    scorer.insert(vec![Point { x: 1420, y: 1500 }, Point { x: 1580, y: 1500 }]);
    let ports = Some((Side::Right, Side::Left));
    for height in [40, 1400] {
        let barrier = Bounds {
            origin: Point {
                x: 1480,
                y: 1500 - height / 2,
            },
            width: 40,
            height,
        };
        let obstacles = [barrier];
        scorer.set_borders(&obstacles);
        scorer.set_soft(vec![Bounds {
            origin: Point { x: 1150, y: 1510 },
            width: 650,
            height: 35,
        }]);
        let path = search(start, end, &obstacles, Some(&scorer), ports).unwrap();
        let mut full = std::pin::pin!(search_step(start, end, &obstacles, Some(&scorer), ports));
        let expected = crate::work::step(full.as_mut(), usize::MAX, true).unwrap();
        assert_eq!(expected, std::task::Poll::Ready(Some(path.clone())));
        assert_eq!(
            path.iter().any(|p| p.y.abs_diff(1500) > 512),
            height == 1400
        );
    }
}

#[test]
fn repeated_search_reuses_only_unchanged_reachable_conflicts() {
    let start = Point { x: 20, y: 50 };
    let end = Point { x: 200, y: 50 };
    let mut cache = Cache::default();
    let mut scorer = Scorer::default();
    scorer.routing_axes = vec![(true, 30), (true, 70)];
    let mut run = |scorer: &Scorer, barriers: &[Bounds], expected_searches| {
        let ports = Some((Side::Right, Side::Left));
        let before = GRID_SEARCH_COUNT.get();
        let path = crate::work::complete(search_grid_step(
            start,
            end,
            barriers,
            Some(scorer),
            ports,
            false,
            Some(&mut cache),
        ));
        assert_eq!(GRID_SEARCH_COUNT.get() - before, expected_searches);
        assert_eq!(path, search(start, end, barriers, Some(scorer), ports));
        path.unwrap()
    };
    assert_eq!(run(&scorer, &[], 1), vec![start, end]);
    scorer.routing_axes.extend([(true, 900), (false, 800)]);
    let remote = Bounds {
        origin: Point { x: 810, y: 860 },
        width: 20,
        height: 10,
    };
    scorer.set_soft(vec![remote]);
    run(&scorer, &[], 0);
    scorer.routing_axes.push((false, 100));
    run(&scorer, &[], 1);
    scorer.insert(vec![Point { x: 0, y: 51 }, Point { x: 220, y: 51 }]);
    run(&scorer, &[], 0);
    scorer.replace(0, vec![Point { x: 0, y: 50 }, Point { x: 220, y: 50 }]);
    assert_ne!(run(&scorer, &[], 1), vec![start, end]);
    run(&scorer, &[], 0);
    scorer.routing_axes.push((true, 40));
    run(&scorer, &[], 1);
    let wall = Bounds {
        origin: Point { x: 60, y: 35 },
        width: 30,
        height: 30,
    };
    scorer.set_borders(&[wall]);
    run(&scorer, &[], 1);
    scorer.set_soft(vec![wall]);
    run(&scorer, &[], 1);
    run(&scorer, &[wall], 1);
}

#[test]
fn budgeted_search_does_not_reuse_or_store_spacing_routes() {
    let start = Point { x: 20, y: 50 };
    let end = Point { x: 200, y: 50 };
    let mut cache = Cache::default();
    let scorer = Scorer::default();
    for (limited, searches) in [(true, 1), (false, 1), (true, 1), (false, 0)] {
        let before = GRID_SEARCH_COUNT.get();
        let mut future = std::pin::pin!(search_grid_step(
            start,
            end,
            &[],
            Some(&scorer),
            None,
            false,
            Some(&mut cache),
        ));
        assert_eq!(
            crate::work::step(future.as_mut(), usize::MAX, limited).unwrap(),
            std::task::Poll::Ready(Some(vec![start, end]))
        );
        assert_eq!(GRID_SEARCH_COUNT.get() - before, searches);
    }
}

#[test]
fn frontier_matches_tuple_heap_across_refills_and_priority_drops() {
    use std::{cmp::Reverse, collections::BinaryHeap};

    let mut queue = Frontier::<STANDARD_COST_BITS>::new(9);
    let mut reference = BinaryHeap::from([Reverse((0u128, 0u128, 9usize))]);
    let mut advance = |entries: &[(u128, u128, usize)]| {
        for &(estimate, distance, state) in entries {
            queue.push(estimate, distance, state);
            reference.push(Reverse((estimate, distance, state)));
        }
        let expected = reference
            .pop()
            .map(|Reverse((_, distance, state))| (distance, state));
        let actual = queue.pop();
        assert_eq!(actual, expected);
        actual
    };

    advance(&[(127, 1, 2), (64, 2, 7), (65, 3, 5), (128, 0, 4), (64, 4, 1)]);
    advance(&[(64, 2, 3), (64, 2, 1 << 22), (66, 1, 2)]);
    advance(&[(63, 9, 5), (64, 1, 8), (64, 2, 7)]);
    advance(&[(62, 8, usize::MAX), (65, 0, 1), (1 << 21, 0, 0)]);
    while advance(&[]).is_some() {}
    for bit in 0..21 {
        let base = 1u128 << bit;
        advance(&[(base + 1, 1, bit), (2 * base - 1, 0, 3), (base, 0, 4)]);
        advance(&[(base - 1, 0, 1), (base, 0, usize::MAX)]);
    }
    while advance(&[]).is_some() {}
}
#[test]
fn frontier_orders_compact_and_wide_priorities_without_truncation() {
    let limit = u32::MAX as u128;
    let mut queue = Frontier::<STANDARD_COST_BITS>::new(3);
    let mut entries = [
        ((1 << 21) - 1, (1 << 21) - 1, (1 << 22) - 1),
        ((1 << 21) - 1, 7, 1 << 22),
        ((1 << 21) - 1, 7, 0),
        ((1 << 21) - 1, 8, 0),
        (1 << 21, 0, 1),
        (4, 4, usize::MAX),
        (5, 0, 0),
        (limit + 1, 3, 1),
        (limit, limit, 5),
        (limit, 7, usize::MAX),
        (limit, 7, 2),
        (limit + 1, limit + 1, 0),
        (u128::MAX, u128::MAX - 1, 8),
        (limit - 1, 9, 2),
    ];
    for (estimate, distance, state) in entries {
        queue.push(estimate, distance, state);
    }
    assert_eq!(queue.pop(), Some((0, 3)));
    entries.sort_unstable();
    for (_, distance, state) in entries {
        assert_eq!(queue.pop(), Some((distance, state)));
    }
    assert_eq!(queue.pop(), None);
}

#[test]
fn competing_arrivals_preserve_crossings_and_tie_order() {
    use crate::layout::routing_shared::scoring::Occluder;

    let start = Point { x: 10, y: 10 };
    let end = Point { x: 20, y: 30 };
    let wall = [Bounds {
        origin: Point { x: 9, y: 21 },
        width: 2,
        height: 8,
    }];
    for crossings in [2 * BEND_COST - 1, 2 * BEND_COST, 2 * BEND_COST + 1] {
        let mut scorer = Scorer::default();
        for _ in 0..crossings {
            scorer.insert(vec![Point { x: 19, y: 20 }, Point { x: 21, y: 20 }]);
        }
        scorer.set_soft(vec![Occluder {
            bounds: Bounds {
                origin: Point { x: 19, y: 11 },
                width: 2,
                height: 8,
            },
            cost: crossings,
            step: 1,
        }]);
        let solve = || {
            route_step(
                SearchGrid {
                    xs: &[10, 20],
                    ys: &[10, 20, 30],
                    clipped: [false; 4],
                },
                start,
                end,
                &wall,
                Some(&scorer),
                Some((Side::Right, Side::Top)),
                None,
            )
        };
        let result = crate::work::complete(solve()).unwrap();
        let expected = if crossings <= 2 * BEND_COST {
            vec![start, Point { x: 20, y: 10 }, end]
        } else {
            vec![start, Point { x: 10, y: 20 }, Point { x: 20, y: 20 }, end]
        };
        assert_eq!(result.0, expected);
        let mut full = std::pin::pin!(solve());
        assert_eq!(
            crate::work::step(full.as_mut(), usize::MAX, true).unwrap(),
            std::task::Poll::Ready(Some(result))
        );
    }
}

#[test]
fn unscored_spacing_reuses_only_matching_requests() {
    let mut cache = Cache::default();
    let start = Point { x: 20, y: 50 };
    let end = Point { x: 200, y: 50 };
    let ports = Some((Side::Right, Side::Left));
    let wall = [Bounds {
        origin: Point { x: 80, y: 40 },
        width: 20,
        height: 20,
    }];
    let blocked = [Bounds {
        origin: Point { x: 10, y: 40 },
        width: 20,
        height: 20,
    }];
    let mut run = |to, obstacles: &[Bounds], sides, exact, expected| {
        let before = GRID_SEARCH_COUNT.get();
        let path = crate::work::complete(search_grid_step(
            start,
            to,
            obstacles,
            None,
            sides,
            exact,
            Some(&mut cache),
        ));
        assert_eq!(GRID_SEARCH_COUNT.get() - before, expected);
        assert_eq!(path, search_grid(start, to, obstacles, None, sides, exact));
        path
    };
    assert_eq!(run(end, &[], ports, false, 1), Some(vec![start, end]));
    run(end, &[], ports, false, 0);
    run(Point { x: 180, y: 50 }, &[], ports, false, 1);
    run(end, &[], None, false, 1);
    run(end, &wall, ports, false, 1);
    run(end, &wall, ports, true, 1);
    run(end, &wall, ports, true, 0);
    assert_eq!(run(end, &blocked, ports, false, 1), None);
    assert_eq!(run(end, &blocked, ports, false, 0), None);
    run(end, &wall, ports, false, 0);
}

#[test]
fn spacing_reuse_respects_budget_and_payload_limits() {
    let scorer = Scorer::default();
    for (scoring, limit) in [(None, 128), (Some(&scorer), 512)] {
        let mut cache = Cache::default();
        let start = Point { x: 20, y: 50 };
        let end = Point { x: 200, y: 50 };
        let large = vec![
            Bounds {
                origin: Point { x: 300, y: 10 },
                width: 20,
                height: 20
            };
            limit * 1024 / size_of::<Bounds>()
        ];
        for (limited, obstacles, count) in [
            (true, &[][..], 1),
            (false, &[], 1),
            (true, &[], 1),
            (false, &[], 0),
            (false, large.as_slice(), 1),
            (false, &large, 1),
            (false, &[], 0),
        ] {
            let before = GRID_SEARCH_COUNT.get();
            let mut future = std::pin::pin!(search_grid_step(
                start,
                end,
                obstacles,
                scoring,
                None,
                false,
                Some(&mut cache)
            ));
            assert_eq!(
                crate::work::step(future.as_mut(), usize::MAX, limited).unwrap(),
                std::task::Poll::Ready(Some(vec![start, end]))
            );
            assert_eq!(GRID_SEARCH_COUNT.get() - before, count);
        }
    }
}

#[test]
fn scored_spacing_ignores_peers_beyond_explored_neighbors() {
    let mut cache = Cache::default();
    let start = Point { x: 120, y: 200 };
    let end = Point { x: 400, y: 200 };
    let walls = [170, 220].map(|y| Bounds {
        origin: Point { x: 0, y },
        width: 600,
        height: 10,
    });
    let mut scorer = Scorer::default();
    scorer.routing_axes = (0..=400).step_by(10).map(|y| (true, y)).collect();
    scorer.set_soft(vec![Bounds {
        origin: Point { x: 0, y: 0 },
        width: 600,
        height: 400,
    }]);
    let mut run = |scorer: &Scorer, count| {
        let before = GRID_SEARCH_COUNT.get();
        let path = crate::work::complete(search_grid_step(
            start,
            end,
            &walls,
            Some(scorer),
            None,
            false,
            Some(&mut cache),
        ));
        assert_eq!(GRID_SEARCH_COUNT.get() - before, count);
        assert_eq!(path, search(start, end, &walls, Some(scorer), None));
        path.unwrap()
    };
    let line = |y| vec![Point { x: 120, y }, Point { x: 400, y }];
    assert_eq!(run(&scorer, 1), vec![start, end]);
    scorer.insert(line(60));
    run(&scorer, 0);
    scorer.replace(0, line(200));
    assert_ne!(run(&scorer, 1), vec![start, end]);
    scorer.replace(0, line(210));
    run(&scorer, 1);
}

#[test]
fn compact_labels_preserve_predecessors_and_promote_without_truncation() {
    use labels::Labels;
    let mut labels = crate::work::complete(Labels::new_step(4));
    let limit = u32::MAX as u128;
    labels.set(0, 0, usize::MAX);
    labels.set(1, limit - 1, 0);
    assert!(matches!(labels, Labels::Compact(_)));
    assert_eq!(labels.distance(1), limit - 1);
    assert_eq!(labels.previous(1), 0);
    labels.set(2, limit, 1);
    assert!(matches!(labels, Labels::Wide { .. }));
    for (state, (distance, parent)) in [
        (0, usize::MAX),
        (limit - 1, 0),
        (limit, 1),
        (u128::MAX, usize::MAX),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(labels.distance(state), distance);
        assert_eq!(labels.previous(state), parent);
    }
    labels.set(3, u128::MAX - 1, 2);
    assert_eq!(labels.distance(3), u128::MAX - 1);
    assert_eq!(labels.previous(3), 2);
    let mut limited = std::pin::pin!(Labels::new_step(4));
    assert!(matches!(
        crate::work::step(limited.as_mut(), usize::MAX, true).unwrap(),
        std::task::Poll::Ready(Labels::Wide { .. })
    ));
}

#[test]
fn costly_grid_segments_keep_the_full_route_and_distance() {
    use crate::layout::routing_shared::scoring::Occluder;
    let start = Point { x: 0, y: 5 };
    let end = Point { x: 3, y: 5 };
    let mut scorer = Scorer::default();
    let cost = u32::MAX as u128;
    scorer.set_soft(vec![Occluder {
        bounds: Bounds {
            origin: Point { x: 1, y: 0 },
            width: 1,
            height: 10,
        },
        cost,
        step: 1,
    }]);
    let solve = || {
        route_step(
            SearchGrid {
                xs: &[0, 1, 2, 3],
                ys: &[5],
                clipped: [false; 4],
            },
            start,
            end,
            &[],
            Some(&scorer),
            None,
            None,
        )
    };
    let result = crate::work::complete(solve()).unwrap();
    assert_eq!(result, (vec![start, end], cost + 3));
    let mut full = std::pin::pin!(solve());
    assert_eq!(
        crate::work::step(full.as_mut(), usize::MAX, true).unwrap(),
        std::task::Poll::Ready(Some(result))
    );
}

#[test]
fn local_window_skips_large_regions_and_keeps_boundary_neighbors() {
    let start = Point { x: 1500, y: 1500 };
    let end = Point { x: 1700, y: 1500 };
    for size in [2000, 4000] {
        let low = if size == 2000 { 1000 } else { 0 };
        let axis: Vec<_> = (low..=size).step_by(10).collect();
        let grid = SearchGrid {
            xs: &axis,
            ys: &axis,
            clipped: [false; 4],
        };
        let region = grid.local(start, end, false);
        if size == 2000 {
            assert!(region.is_none());
        } else {
            let region = region.unwrap();
            assert_eq!(region.clipped, [true; 4]);
            assert_eq!(
                (region.xs.first(), region.xs.last()),
                (Some(&1110), Some(&2090))
            );
            assert_eq!(
                (region.ys.first(), region.ys.last()),
                (Some(&1110), Some(&1890))
            );
            assert!(region.xs.len() * region.ys.len() <= axis.len() * axis.len() / 2);
        }
    }
}

#[test]
fn coarse_estimates_are_consistent_across_every_open_step() {
    use crate::layout::routing_shared::scoring::Occluder;
    let axis = [10, 11, 12, 13, 14, 15, 50, 51, 52, 53, 54, 55, 90];
    let width = axis.len();
    let grid = SearchGrid {
        xs: &axis,
        ys: &axis,
        clipped: [false; 4],
    };
    let blocked = obstacles::Grid::new(
        &axis,
        &axis,
        &[Bounds {
            origin: Point { x: 20, y: 0 },
            width: 20,
            height: 45,
        }],
    );
    let soft = occlusion::Grid::new(
        &axis,
        &axis,
        &[Occluder {
            bounds: Bounds {
                origin: Point { x: 20, y: 46 },
                width: 20,
                height: 8,
            },
            cost: 2,
            step: 1,
        }],
    );
    for (first, last) in [(0, 12), (12, 0)] {
        for direction in [1, 2] {
            let table =
                estimate::Estimate::new(&grid, first, last, direction, None, &blocked, &soft);
            assert_eq!(table.get(last, 0, direction), 0);
            assert!(table.get(first, 0, 1) >= 2 * BEND_COST + 70);
            for node in 0..width * width {
                let (x, y) = (node % width, node / width);
                let h = |i: usize, dir| {
                    table.get(i % width, i / width, dir)
                        + axis[i % width].abs_diff(axis[last]) as u128
                        + axis[i / width].abs_diff(axis[0]) as u128
                };
                assert!(h(node, 1).abs_diff(h(node, 2)) <= BEND_COST);
                for (to, dir, span) in [
                    (node + 1, 1, axis.get(x + 1).map(|p| p - axis[x])),
                    (node + width, 2, axis.get(y + 1).map(|p| p - axis[y])),
                ] {
                    let Some(length) = span else {
                        continue;
                    };
                    if !blocked.blocks(node, to) {
                        assert!(
                            h(node, dir).abs_diff(h(to, dir))
                                <= length as u128 + soft.cost(node, to)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn coarse_grid_routes_match_budgeted_full_search() {
    let axis: Vec<_> = (0..67).map(|i| i * 5 + i / 7).collect();
    let middle = axis[33];
    let wall = [Bounds {
        origin: Point {
            x: middle - 14,
            y: middle - 28,
        },
        width: 28,
        height: 56,
    }];
    let mut scorer = Scorer::default();
    let left = Point {
        x: axis[3],
        y: middle,
    };
    let right = Point {
        x: axis[63],
        y: middle,
    };
    for masked in [false, true] {
        if masked {
            scorer.set_borders(&wall);
            scorer.set_soft(vec![Bounds {
                origin: Point {
                    x: middle - 48,
                    y: middle - 56,
                },
                width: 96,
                height: 40,
            }]);
            for _ in 0..2 {
                scorer.insert(vec![
                    Point { x: axis[15], y: 0 },
                    Point {
                        x: axis[15],
                        y: axis[62],
                    },
                ]);
            }
        }
        let grid = SearchGrid {
            xs: &axis,
            ys: &axis,
            clipped: [false; 4],
        };
        assert_eq!(grid.use_coarse_bounds(&scorer), masked);
        for (start, end) in [(left, right), (right, left)] {
            for ports in [
                None,
                Some((Side::Top, Side::Bottom)),
                Some((Side::Bottom, Side::Left)),
            ] {
                let solve = || {
                    route_step(
                        SearchGrid {
                            xs: &axis,
                            ys: &axis,
                            clipped: [false; 4],
                        },
                        start,
                        end,
                        &wall,
                        Some(&scorer),
                        ports,
                        None,
                    )
                };
                let result = crate::work::complete(solve()).unwrap();
                let mut full = std::pin::pin!(solve());
                assert_eq!(
                    crate::work::step(full.as_mut(), usize::MAX, true).unwrap(),
                    std::task::Poll::Ready(Some(result))
                );
            }
        }
    }
}

#[test]
fn masked_estimates_remove_only_round_trips_outside_the_endpoint_span() {
    use crate::layout::routing_shared::scoring::Occluder;
    let axis: Vec<_> = (1..=17).map(|i| 100 * i).collect();
    let grid = SearchGrid {
        xs: &axis,
        ys: &axis,
        clipped: [false; 4],
    };
    let blocked = obstacles::Grid::new(&axis, &axis, &[]);
    let node = |x: usize, y: usize| y * axis.len() + x;
    for reversed in [false, true] {
        let (source, target, left) = if reversed { (13, 12, 0) } else { (3, 4, 500) };
        let soft = occlusion::Grid::new(
            &axis,
            &axis,
            &[Occluder {
                bounds: Bounds {
                    origin: Point { x: left, y: 0 },
                    width: 1300,
                    height: 1800,
                },
                cost: 10,
                step: 1,
            }],
        );
        let table = estimate::Estimate::new(
            &grid,
            node(source, 4),
            node(target, 4),
            1,
            None,
            &blocked,
            &soft,
        );
        assert_eq!(table.get(target, 4, 1), 0);
        assert_eq!(table.get(source, 4, 1), 0);
        let (outside, far) = if reversed { (11, 0) } else { (5, 16) };
        let cap = 8 * BEND_COST;
        assert_eq!(table.get(outside, 4, 1), cap - 200);
        assert_eq!(table.get(outside, 5, 1), cap - 400);
        assert_eq!(table.get(far, 8, 1), 0);
    }
}

#[test]
fn coarse_estimates_cap_wide_and_unsettled_costs() {
    use crate::layout::routing_shared::scoring::Occluder;
    let xs = [20];
    let ys = [10, 20, 30, 40, 50, 60, 150];
    let grid = SearchGrid {
        xs: &xs,
        ys: &ys,
        clipped: [false; 4],
    };
    let blocked = obstacles::Grid::new(&xs, &ys, &[]);
    let soft = occlusion::Grid::new(
        &xs,
        &ys,
        &[Occluder {
            bounds: Bounds {
                origin: Point { x: 10, y: 70 },
                width: 20,
                height: 30,
            },
            cost: u32::MAX as u128,
            step: 1,
        }],
    );
    let wide = estimate::Estimate::new(&grid, 6, 0, 2, None, &blocked, &soft);
    assert_eq!(wide.get(0, 6, 2), u32::MAX as u128);
    let capped = estimate::Estimate::new(&grid, 1, 0, 2, None, &blocked, &soft);
    assert_eq!(capped.get(0, 6, 2), 2 * BEND_COST);
    assert_eq!(capped.get(0, 0, 2), 0);
}

#[test]
fn finite_slices_resume_grid_search_with_the_same_cost_and_path() {
    let xs = [0, 10, 20, 30, 40, 50, 60];
    let ys = [0, 10, 20, 30, 40];
    let wall = [Bounds {
        origin: Point { x: 20, y: 10 },
        width: 20,
        height: 20,
    }];
    let mut scorer = Scorer::default();
    scorer.set_soft(vec![Bounds {
        origin: Point { x: 10, y: 0 },
        width: 40,
        height: 15,
    }]);
    let solve = || {
        route_step(
            SearchGrid {
                xs: &xs,
                ys: &ys,
                clipped: [false; 4],
            },
            Point { x: 0, y: 20 },
            Point { x: 60, y: 20 },
            &wall,
            Some(&scorer),
            None,
            None,
        )
    };
    let expected = crate::work::complete(solve()).unwrap();
    for limited in [false, true] {
        let mut future = std::pin::pin!(solve());
        let mut count = 0;
        loop {
            count += 1;
            assert!(count < 10000);
            match crate::work::step(future.as_mut(), 1, limited).unwrap() {
                std::task::Poll::Pending => continue,
                std::task::Poll::Ready(result) => {
                    assert!(count > xs.len() + ys.len() * 3 + wall.len() + 10);
                    assert_eq!(result.as_ref(), Some(&expected));
                    break;
                }
            }
        }
    }
}

#[test]
fn free_runs_preserve_turns_crossings_and_the_origin_limit() {
    use crate::layout::routing_shared::scoring::Occluder;
    let axis: Vec<_> = (0..=40).map(|i| i * 10).collect();
    let line = [10];
    for vertical in [false, true] {
        let (xs, ys, direction) = if vertical {
            (&line[..], &axis[..], 2)
        } else {
            (&axis[..], &line[..], 1)
        };
        let grid = SearchGrid {
            xs,
            ys,
            clipped: [false; 4],
        };
        let blocked = obstacles::Grid::new(xs, ys, &[]);
        let mask = |start, cost| Occluder {
            bounds: Bounds {
                origin: if vertical {
                    Point { x: 0, y: start }
                } else {
                    Point { x: start, y: 0 }
                },
                width: if vertical { 20 } else { 10 },
                height: if vertical { 10 } else { 20 },
            },
            cost,
            step: 1,
        };
        let soft = occlusion::Grid::new(xs, ys, &[mask(110, 1), mask(270, u128::from(u32::MAX))]);
        for first in [13, 26] {
            let table =
                estimate::Estimate::new(&grid, first, 20, direction, Some([0; 4]), &blocked, &soft);
            for i in 0..axis.len() {
                let (x, y) = (i % xs.len(), i / xs.len());
                let cost = match i {
                    0..12 => 10,
                    12..28 => 0,
                    _ => 2 * BEND_COST,
                };
                assert_eq!(table.get(x, y, direction), cost);
                assert_eq!(
                    table.get(x, y, 3 - direction),
                    (cost + BEND_COST).min(2 * BEND_COST)
                );
            }
        }
    }
}

#[test]
fn coarse_bounds_charge_both_approaches_to_an_interior_target() {
    let xs = [0, 5, 10, 15, 20, 25, 100];
    let ys = [10];
    let grid = SearchGrid {
        xs: &xs,
        ys: &ys,
        clipped: [false; 4],
    };
    let blocked = obstacles::Grid::new(&xs, &ys, &[]);
    let soft = occlusion::Grid::new(
        &xs,
        &ys,
        &[Bounds {
            origin: Point { x: 11, y: 0 },
            width: 8,
            height: 20,
        }
        .into()],
    );
    for first in [2, 4] {
        let estimate = estimate::Estimate::new(&grid, first, 3, 1, None, &blocked, &soft);
        assert_eq!(estimate.get(3, 0, 1), 0);
        assert_eq!(estimate.get(first, 0, 1), 8);
        assert_eq!(estimate.get(first, 0, 1), soft.cost(first, 3));
    }
}

#[test]
fn terminal_estimate_preserves_direction_blocks_and_junction_charges() {
    let axis = [0, 10, 20, 30, 40];
    let grid = SearchGrid {
        xs: &axis,
        ys: &axis,
        clipped: [false; 4],
    };
    let open = obstacles::Grid::new(&axis, &axis, &[]);
    let mut scorer = Scorer::default();
    scorer.insert(vec![Point { x: 20, y: 0 }, Point { x: 20, y: 40 }]);
    scorer.insert(vec![Point { x: 10, y: 20 }, Point { x: 20, y: 20 }]);
    let mut costs = costs::Grid::new(&axis, &axis, &scorer);
    let blocked = u32::MAX;
    for (side, dir, expected) in [
        (Side::Left, 1, [81, blocked, 80, 80]),
        (Side::Right, 1, [blocked, 1, 80, 80]),
        (Side::Top, 2, [80, 0, 80, blocked]),
        (Side::Bottom, 2, [80, 0, blocked, 80]),
    ] {
        let approaches = approach_costs(&grid, 12, Some(side), dir, &open, &mut costs);
        assert_eq!(approaches, expected);
        let estimate = estimate::Estimate::new(
            &grid,
            11,
            12,
            dir,
            Some(approaches),
            &open,
            &costs.occlusion,
        );
        assert_eq!(estimate.get(2, 2, dir), 0);
        if side == Side::Left {
            assert_eq!(estimate.get(1, 2, 1), 81);
        }
        if side == Side::Right {
            assert!(estimate.get(1, 2, 1) > 81);
        }
    }
    let wall = obstacles::Grid::new(
        &axis,
        &axis,
        &[Bounds {
            origin: Point { x: 24, y: 15 },
            width: 2,
            height: 10,
        }],
    );
    assert_eq!(
        approach_costs(&grid, 12, None, 1, &wall, &mut costs),
        [81, blocked, 80, 80]
    );
    assert_eq!(
        approach_costs(&grid, 0, None, 1, &open, &mut costs),
        [blocked, 0, blocked, 0]
    );
}

#[test]
fn clipped_and_slender_grids_match_unrestricted_routes() {
    let long: Vec<_> = (0..=200).map(|i| i * 10).collect();
    let short: Vec<_> = (0..=30).map(|i| i * 10).collect();
    for transpose in [false, true] {
        let point = |x, y| {
            if transpose {
                Point { x: y, y: x }
            } else {
                Point { x, y }
            }
        };
        let (xs, ys) = if transpose {
            (&short, &long)
        } else {
            (&long, &short)
        };
        let start = point(800, 150);
        let end = point(1200, 150);
        let grid = SearchGrid {
            xs,
            ys,
            clipped: [false; 4],
        };
        let wall = [Bounds {
            origin: point(980, 40),
            width: if transpose { 220 } else { 40 },
            height: if transpose { 40 } else { 220 },
        }];
        let scorer = Scorer::default();
        assert!(grid.use_coarse_bounds(&scorer));
        let solve = || {
            route_step(
                SearchGrid {
                    xs,
                    ys,
                    clipped: [false; 4],
                },
                start,
                end,
                &wall,
                Some(&scorer),
                None,
                None,
            )
        };
        let result = crate::work::complete(solve()).unwrap();
        let mut full = std::pin::pin!(solve());
        assert_eq!(
            crate::work::step(full.as_mut(), usize::MAX, true).unwrap(),
            std::task::Poll::Ready(Some(result))
        );
    }
    let start = Point { x: 800, y: 1000 };
    let end = Point { x: 1200, y: 1000 };
    let grid = SearchGrid {
        xs: &long,
        ys: &long,
        clipped: [false; 4],
    };
    let mut scorer = Scorer::default();
    scorer.set_soft(vec![super::super::scoring::Occluder {
        bounds: Bounds {
            origin: Point { x: 920, y: 500 },
            width: 160,
            height: 1000,
        },
        cost: 20,
        step: 1,
    }]);
    let local = grid.local(start, end, true).unwrap();
    assert!(local.use_coarse_bounds(&scorer));
    assert!(
        crate::work::complete(route_step(
            local,
            start,
            end,
            &[],
            Some(&scorer),
            None,
            None
        ))
        .is_none()
    );
    for &coordinate in &long {
        scorer
            .routing_axes
            .extend([(true, coordinate), (false, coordinate)]);
    }
    let path = search(start, end, &[], Some(&scorer), None).unwrap();
    assert!(path.iter().any(|p| p.y.abs_diff(1000) >= 500));
    let mut full = std::pin::pin!(search_step(start, end, &[], Some(&scorer), None));
    assert_eq!(
        crate::work::step(full.as_mut(), usize::MAX, true).unwrap(),
        std::task::Poll::Ready(Some(path))
    );
}

#[test]
fn open_grid_edges_allow_exterior_detours_in_both_directions() {
    let axis: Vec<_> = (1..=25).map(|v| v * 10).collect();
    let n = axis.len();
    let soft = occlusion::Grid::new(&axis, &axis, &[]);
    for edge in 0..4 {
        let horizontal = edge >= 2;
        let wall = if horizontal {
            Bounds {
                origin: Point { x: 70, y: 0 },
                width: 120,
                height: 260,
            }
        } else {
            Bounds {
                origin: Point { x: 0, y: 70 },
                width: 260,
                height: 120,
            }
        };
        let blocked = obstacles::Grid::new(&axis, &axis, &[wall]);
        let index = |i| if horizontal { 12 * n + i } else { i * n + 12 };
        let direction = if horizontal { 1 } else { 2 };
        for (first, last) in [(index(1), index(23)), (index(23), index(1))] {
            let mut grid = SearchGrid {
                xs: &axis,
                ys: &axis,
                clipped: [false; 4],
            };
            let bound =
                |grid: &SearchGrid| {
                    estimate::Estimate::new(grid, first, last, direction, None, &blocked, &soft)
                        .get(first % n, first / n, direction)
                };
            assert_eq!(bound(&grid), u32::MAX as u128);
            grid.clipped[edge] = true;
            assert!((2 * BEND_COST..=4 * BEND_COST + 240).contains(&bound(&grid)));
        }
    }
}

#[test]
fn masked_windows_follow_the_denser_axis_only_on_large_grids() {
    use estimate::Estimate;
    for (short, long, expected) in [
        (511, 1024, [4, 4]),
        (512, 1024, [12, 3]),
        (513, 1024, [6, 6]),
        (512, 2048, [12, 3]),
        (11, 50000, [6, 6]),
        (12, 50000, [12, 3]),
    ] {
        let [x, y] = expected;
        assert_eq!(Estimate::windows(short, long, true), [x, y]);
        assert_eq!(Estimate::windows(long, short, true), [y, x]);
        assert_eq!(Estimate::windows(short, long, false), [6, 6]);
        assert_eq!(Estimate::windows(long, short, false), [6, 6]);
    }
}

#[test]
fn refined_estimates_respect_internal_starts_and_mask_transitions() {
    use crate::layout::routing_shared::scoring::Occluder;
    let sparse: Vec<_> = [0, 32, 34]
        .into_iter()
        .chain((0..253).map(|i| 90 + 2 * i))
        .collect();
    let dense: Vec<_> = (0..512).map(|i| 2 * i).collect();
    for transpose in [false, true] {
        let point = |x, y| {
            if transpose {
                Point { x: y, y: x }
            } else {
                Point { x, y }
            }
        };
        let bounds = Bounds {
            origin: point(0, 1),
            width: if transpose { 2 } else { 32 },
            height: if transpose { 32 } else { 2 },
        };
        let (along, across) = if transpose { (2, 1) } else { (1, 2) };
        for rows in [511, 512] {
            let (xs, ys) = if transpose {
                (&dense[..rows], &sparse[..])
            } else {
                (&sparse[..], &dense[..rows])
            };
            let blocked = obstacles::Grid::new(xs, ys, &[]);
            let soft = occlusion::Grid::new(
                xs,
                ys,
                &[Occluder {
                    bounds,
                    cost: 2,
                    step: 2,
                }],
            );
            let index = |p: Point| p.y * xs.len() + p.x;
            let start = point(0, 1);
            let end = point(4, 3);
            for clipped in [[false; 4], [true; 4]] {
                let grid = SearchGrid { xs, ys, clipped };
                let table = estimate::Estimate::new(
                    &grid,
                    index(start),
                    index(end),
                    across,
                    None,
                    &blocked,
                    &soft,
                );
                let charge = if rows == 512 { 32 } else { 0 };
                assert_eq!(table.get(start.x, start.y, along), BEND_COST + charge);
                for p in [point(1, 1), point(0, 0), point(0, 2)] {
                    assert_eq!(table.get(p.x, p.y, along), BEND_COST);
                }
                assert_eq!(table.get(end.x, end.y, across), 0);
            }
        }
    }
}

#[test]
fn asymmetric_estimates_match_full_search_with_occupied_detours() {
    let axis: Vec<_> = (0..1024).map(|i| i * 2 + i / 7).collect();
    for vertical in [false, true] {
        let point = |x, y| {
            if vertical {
                Point { x: y, y: x }
            } else {
                Point { x, y }
            }
        };
        let (xs, ys) = if vertical {
            (&axis[..], &axis[..512])
        } else {
            (&axis[..512], &axis[..])
        };
        let wall = Bounds {
            origin: point(460, 480),
            width: 40,
            height: 40,
        };
        let mut scorer = Scorer::default();
        scorer.set_soft(vec![Bounds {
            origin: point(452, 472),
            width: 56,
            height: 56,
        }]);
        scorer.insert(vec![point(410, axis[219]), point(550, axis[219])]);
        let a = point(axis[193], axis[233]);
        let b = point(axis[255], axis[233]);
        let (from, to) = if vertical {
            (Side::Bottom, Side::Top)
        } else {
            (Side::Right, Side::Left)
        };
        let obstacles = [wall];
        for (start, end, sides) in [(a, b, (from, to)), (b, a, (to, from))] {
            let solve = || {
                route_step(
                    SearchGrid {
                        xs,
                        ys,
                        clipped: [false; 4],
                    },
                    start,
                    end,
                    &obstacles,
                    Some(&scorer),
                    Some(sides),
                    None,
                )
            };
            let result = crate::work::complete(solve()).unwrap();
            let mut full = std::pin::pin!(solve());
            assert_eq!(
                crate::work::step(full.as_mut(), usize::MAX, true).unwrap(),
                std::task::Poll::Ready(Some(result))
            );
        }
    }
}

#[test]
fn large_masked_grid_preserves_tied_detours_at_the_window_threshold() {
    let axis: Vec<_> = (0..1024).collect();
    let start = Point { x: 480, y: 240 };
    let end = Point { x: 544, y: 240 };
    let mut scorer = Scorer::default();
    scorer.set_soft(vec![Bounds {
        origin: Point { x: 500, y: 232 },
        width: 24,
        height: 16,
    }]);
    let wall = [Bounds {
        origin: Point { x: 508, y: 236 },
        width: 8,
        height: 8,
    }];
    let solve = |rows| {
        route_step(
            SearchGrid {
                xs: &axis,
                ys: &axis[..rows],
                clipped: [false; 4],
            },
            start,
            end,
            &wall,
            Some(&scorer),
            None,
            None,
        )
    };
    let expected = crate::work::complete(solve(511)).unwrap();
    assert_eq!(crate::work::complete(solve(512)), Some(expected.clone()));
    let mut full = std::pin::pin!(solve(512));
    assert_eq!(
        crate::work::step(full.as_mut(), usize::MAX, true).unwrap(),
        std::task::Poll::Ready(Some(expected))
    );
}

#[test]
fn large_windows_scale_with_span_in_both_orientations() {
    let axis: Vec<_> = (0..1024).map(|n| n * 10).collect();
    for vertical in [false, true] {
        let point = |n| {
            if vertical {
                Point { x: 2000, y: n }
            } else {
                Point { x: n, y: 2000 }
            }
        };
        for (length, masked, low, high) in [
            (511, false, 1610, 4390),
            (511, true, 1490, 4510),
            (512, false, 1490, 4510),
            (512, true, 1490, 4510),
        ] {
            let short = &axis[..length];
            let (xs, ys) = if vertical {
                (short, axis.as_slice())
            } else {
                (axis.as_slice(), short)
            };
            let grid = SearchGrid {
                xs,
                ys,
                clipped: [false; 4],
            };
            for (a, b) in [(2000, 4000), (4000, 2000)] {
                let region = grid.local(point(a), point(b), masked).unwrap();
                let along = if vertical { region.ys } else { region.xs };
                assert_eq!((along.first(), along.last()), (Some(&low), Some(&high)));
            }
        }
    }
}

#[test]
fn slender_grids_skip_wide_local_retries() {
    let short: Vec<_> = (0..64).map(|n| n * 10).collect();
    let long: Vec<_> = (0..256).map(|n| n * 50).collect();
    for vertical in [false, true] {
        let point = |n| {
            if vertical {
                Point { x: 300, y: n }
            } else {
                Point { x: n, y: 300 }
            }
        };
        for length in [255, 256] {
            let long = &long[..length];
            let (xs, ys) = if vertical {
                (short.as_slice(), long)
            } else {
                (long, short.as_slice())
            };
            let grid = SearchGrid {
                xs,
                ys,
                clipped: [false; 4],
            };
            assert!(grid.local(point(5000), point(6000), true).is_some());
            assert!(grid.local(point(5000), point(5100), false).is_some());
            assert_eq!(
                grid.local(point(5000), point(6000), false).is_none(),
                length == 256
            );
        }
    }
}

#[test]
fn paged_labels_allocate_on_write_and_preserve_gaps_on_promotion() {
    use labels::Labels;
    let threshold = 2 * 131_072;
    assert!(matches!(
        crate::work::complete(Labels::new_step(threshold - 1)),
        Labels::Compact(_)
    ));
    let mut labels = crate::work::complete(Labels::new_step(threshold + 1));
    let allocated = |labels: &Labels| {
        let Labels::Paged { pages, .. } = labels else {
            panic!("expected paged labels")
        };
        pages.iter().flatten().count()
    };
    assert_eq!(labels.distance(0), u128::MAX);
    assert_eq!(labels.previous(threshold), usize::MAX);
    assert_eq!(allocated(&labels), 0);
    let limit = u32::MAX as u128;
    labels.set(0, 0, usize::MAX);
    labels.set(127, 1, 0);
    assert_eq!(allocated(&labels), 1);
    labels.set(128, 2, 127);
    labels.set(threshold, limit - 1, 128);
    assert_eq!(allocated(&labels), 3);
    for wide in [false, true] {
        if wide {
            labels.set(512, limit, threshold);
            assert!(matches!(labels, Labels::Wide { .. }));
            assert_eq!(
                (labels.distance(512), labels.previous(512)),
                (limit, threshold)
            );
        }
        for (state, distance, parent) in [
            (0, 0, usize::MAX),
            (127, 1, 0),
            (128, 2, 127),
            (129, u128::MAX, usize::MAX),
            (300, u128::MAX, usize::MAX),
            (threshold, limit - 1, 128),
        ] {
            assert_eq!(
                (labels.distance(state), labels.previous(state)),
                (distance, parent)
            );
        }
    }
}

#[test]
fn spacing_reuses_large_requests_until_its_byte_budget_is_full() {
    use crate::layout::routing_shared::borders::Frame;
    let wall = Bounds {
        origin: Point { x: 2000, y: 2000 },
        width: 30,
        height: 30,
    };
    let walls = vec![wall; 96 * 1024 / size_of::<Bounds>()];
    let mut scorer = Scorer::default();
    scorer.set_borders(&vec![wall; 288 * 1024 / size_of::<Frame>()]);
    let mut cache = Cache::default();
    let mut run = |y, scorer: Option<&Scorer>, expected| {
        let start = Point { x: 10, y };
        let end = Point { x: 100, y };
        let before = GRID_SEARCH_COUNT.get();
        let result = crate::work::complete(search_grid_step(
            start,
            end,
            &walls,
            scorer,
            None,
            false,
            Some(&mut cache),
        ));
        assert_eq!(GRID_SEARCH_COUNT.get() - before, expected);
        assert_eq!(result, search(start, end, &walls, scorer, None));
    };
    for y in 1..=12 {
        run(y, None, 1);
        run(y, Some(&scorer), 1);
        run(y, None, 0);
        run(y, Some(&scorer), 0);
    }
    run(1, None, 1);
    run(1, Some(&scorer), 1);
    run(12, None, 0);
    run(12, Some(&scorer), 0);
    scorer.insert(vec![Point { x: 50, y: 0 }, Point { x: 50, y: 100 }]);
    run(12, Some(&scorer), 1);
    scorer.set_borders(&[]);
    run(12, Some(&scorer), 1);
}

#[test]
fn distant_masks_do_not_exhaust_the_scored_spacing_cache() {
    let start = Point { x: 20, y: 50 };
    let end = Point { x: 120, y: 50 };
    let remote = Bounds {
        origin: Point { x: 400, y: 500 },
        width: 10,
        height: 10,
    };
    let mut cache = Cache::default();
    let mut scorer = Scorer::default();
    let mut masks = vec![remote; 9000];
    let mut run = |scorer: &Scorer, expected| {
        let before = GRID_SEARCH_COUNT.get();
        let result = crate::work::complete(search_grid_step(
            start,
            end,
            &[],
            Some(scorer),
            None,
            false,
            Some(&mut cache),
        ));
        assert_eq!(GRID_SEARCH_COUNT.get() - before, expected);
        assert_eq!(result, search(start, end, &[], Some(scorer), None));
    };
    scorer.set_soft(masks.clone());
    run(&scorer, 1);
    run(&scorer, 0);
    masks.push(Bounds {
        origin: Point { x: 60, y: 40 },
        width: 30,
        height: 20,
    });
    scorer.set_soft(masks);
    run(&scorer, 1);
    run(&scorer, 0);
}
