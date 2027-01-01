use super::*;

fn points(values: &[(usize, usize)]) -> Vec<Point> {
    values.iter().map(|&(x, y)| Point { x, y }).collect()
}

#[test]
fn shortcut_batches_recheck_cost_and_clearance_for_each_baseline() {
    let mut cache = Vec::new();
    let direct = points(&[(120, 100), (124, 100)]);
    let detour = points(&[(120, 100), (120, 90), (124, 90), (124, 100)]);
    let mut scorer = Scorer::default();
    let mut scores = ShortcutScores::batch(&scorer, &mut cache);
    assert!(scores.improves(&detour, &direct, &mut None));
    assert!(!scores.improves(&direct, &direct, &mut None));
    assert_eq!(scores.candidates.as_ref().unwrap().len(), 1);

    scorer.set_borders(&[Bounds {
        origin: Point { x: 100, y: 100 },
        width: 200,
        height: 200,
    }]);
    let mut scores = ShortcutScores::batch(&scorer, &mut cache);
    assert!(!scores.improves(&direct, &direct, &mut None));
    assert_eq!(scores.candidates.as_ref().unwrap().len(), 1);
    assert_eq!(
        scores.candidates.as_ref().unwrap()[0].evaluation.metrics,
        scorer.border_metrics(&direct)
    );
    assert!(scorer.readability_cost(&direct) < scorer.readability_cost(&detour));
    assert!(!scores.improves(&detour, &direct, &mut None));
    assert_eq!(
        scores.improves(&detour, &direct, &mut None),
        scorer.safe_shortcut(&detour, &direct, &[], &mut None, None)
    );

    let mut limited = std::pin::pin!(async {
        let mut scores = ShortcutScores::batch(&scorer, &mut cache);
        assert!(scores.candidates.is_none());
        assert!(!scores.improves(&detour, &direct, &mut None));
    });
    assert!(
        crate::work::step(limited.as_mut(), usize::MAX, true)
            .unwrap()
            .is_ready()
    );
}

#[test]
fn shortcut_clearance_misses_are_scored_only_when_a_later_baseline_allows_them() {
    let mut cache = Vec::new();
    let mut scorer = Scorer::default();
    scorer.set_borders(&[Bounds {
        origin: Point { x: 100, y: 100 },
        width: 200,
        height: 200,
    }]);
    let direct = points(&[(120, 100), (124, 100)]);
    let offset = points(&[(120, 100), (120, 90), (124, 90), (124, 100)]);
    let along = points(&[(120, 100), (200, 100), (200, 60), (124, 60), (124, 100)]);
    let mut scores = ShortcutScores::batch(&scorer, &mut cache);
    let mut baseline = None;
    assert!(!scores.improves(&offset, &direct, &mut baseline));
    assert!(baseline.as_ref().unwrap().score.is_none());
    assert!(
        scores.candidates.as_ref().unwrap()[0]
            .evaluation
            .score
            .is_none()
    );
    assert!(scores.improves(&along, &direct, &mut None));
    let entries = scores.candidates.as_ref().unwrap();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].evaluation.score.is_some());
    assert!(!scores.improves(&offset, &direct, &mut baseline));
}

#[test]
fn shortcut_cache_limits_keep_uncached_comparisons_exact() {
    let mut cache = Vec::new();
    let scorer = Scorer::default();
    let mut scores = ShortcutScores::batch(&scorer, &mut cache);
    for x in 1..=MAX_SHORTCUTS + 1 {
        let direct = points(&[(0, 0), (x, 0)]);
        let detour = points(&[(0, 0), (0, 1), (x, 1), (x, 0)]);
        assert!(scores.improves(&detour, &direct, &mut None));
    }
    let first = points(&[(0, 0), (1, 0)]);
    assert!(!scores.improves(&first, &first, &mut None));
    let entries = scores.candidates.as_ref().unwrap();
    assert_eq!(entries.len(), MAX_SHORTCUTS);
    assert_eq!(entries[0].path(), first);
    let long: Vec<_> = (0..=MAX_SHORTCUT_POINTS)
        .map(|x| Point { x, y: 0 })
        .collect();
    let capacity = cache.capacity();
    let mut fresh = ShortcutScores::batch(&scorer, &mut cache);
    assert_eq!(fresh.candidates.as_ref().unwrap().capacity(), capacity);
    assert_eq!(
        fresh.improves(&long, &long, &mut None),
        scorer.safe_shortcut(&long, &long, &[], &mut None, None)
    );
    assert!(fresh.candidates.as_ref().unwrap().is_empty());
}

#[test]
fn reused_scores_match_rebuilding_after_partial_trials_and_replacements() {
    let mut paths = vec![
        points(&[(10, 30), (90, 30), (90, 80)]),
        points(&[(30, 10), (30, 90)]),
        points(&[(10, 30), (70, 30)]),
        vec![],
        points(&[(10, 70), (70, 70), (70, 10)]),
    ];
    let probes = [
        points(&[(10, 50), (90, 50)]),
        points(&[(50, 10), (50, 90)]),
        points(&[(10, 30), (90, 30)]),
    ];
    let mut reused = Scorer::default();
    for path in &paths {
        reused.insert(path.clone());
    }
    let check = |reused: &Scorer, paths: &[Vec<Point>]| {
        let mut rebuilt = Scorer::default();
        for path in paths.iter().filter(|p| !p.is_empty()) {
            rebuilt.insert(path.clone());
        }
        for probe in &probes {
            assert_eq!(reused.score(probe, &[]), rebuilt.score(probe, &[]));
            for pair in probe.windows(2) {
                assert_eq!(
                    reused.segment_cost(pair[0], pair[1]),
                    rebuilt.segment_cost(pair[0], pair[1])
                );
            }
        }
    };
    for (a, b, accept) in [(0, 1, false), (1, 4, true), (0, 2, false)] {
        let original = paths.clone();
        for index in [a, b] {
            reused.remove(index);
            paths[index].clear();
        }
        check(&reused, &paths);
        paths[a] = points(&[(10, 50), (90, 50)]);
        reused.replace(a, paths[a].clone());
        check(&reused, &paths);
        if accept {
            paths[b] = points(&[(50, 10), (50, 90)]);
        } else {
            paths = original;
        }
        for index in [a, b] {
            reused.replace(index, paths[index].clone());
        }
        check(&reused, &paths);
    }
}

#[test]
fn frame_cost_penalizes_visible_near_misses_and_keeps_detours_bounded() {
    let frame = Bounds {
        origin: Point { x: 100, y: 100 },
        width: 200,
        height: 200,
    };
    let mut scorer = Scorer::default();
    scorer.set_borders(&[frame]);
    for path in [
        points(&[(120, 100), (280, 100)]),
        points(&[(100, 120), (100, 280)]),
        points(&[(50, 100), (150, 100)]),
        points(&[(120, 100), (124, 100)]),
        points(&[(120, 99), (280, 99)]),
        points(&[(100, 100), (108, 100)]),
    ] {
        let a = path[0];
        let b = path[1];
        let m = Point {
            x: (a.x + b.x) / 2,
            y: (a.y + b.y) / 2,
        };
        let cost = scorer.border_metrics(&path).cost();
        assert!(cost > 0);
        assert_eq!(scorer.segment_cost(a, b), cost);
        assert_eq!(scorer.segment_cost(a, m) + scorer.segment_cost(m, b), cost);
        assert_eq!(scorer.segment_cost(b, a), cost);
        assert_eq!(
            scorer.readability_cost(&path),
            Scorer::default().readability_cost(&path) + cost
        );
    }
    assert_eq!(
        scorer.segment_cost(Point { x: 120, y: 90 }, Point { x: 120, y: 110 }),
        0
    );
    let along = points(&[(120, 100), (280, 100)]);
    let offset = points(&[(120, 100), (120, 90), (280, 90), (280, 100)]);
    assert_eq!(
        scorer.choose(vec![along.clone(), offset.clone()], &[]),
        Some(offset.clone())
    );
    assert!(!scorer.safe_shortcut(&offset, &along, &[], &mut None, None));
    let brief = points(&[(120, 100), (124, 100)]);
    let detour = points(&[(120, 100), (120, 90), (124, 90), (124, 100)]);
    assert_eq!(scorer.choose(vec![detour, brief.clone()], &[]), Some(brief));
    scorer.set_soft(vec![Occluder {
        bounds: frame,
        cost: 1,
        step: 2,
    }]);
    assert_eq!(scorer.segment_cost(along[0], along[1]), 0);
}

#[test]
fn shortcut_guard_and_readonly_kind_scoring_use_visible_stroke_gaps() {
    let frame = Bounds {
        origin: Point { x: 100, y: 100 },
        width: 200,
        height: 200,
    };
    let mut scorer = Scorer::default();
    scorer.set_borders(&[frame]);
    let clear = points(&[(120, 94), (280, 94)]);
    let close = points(&[(120, 96), (280, 96)]);
    assert!(!scorer.safe_border_change(&clear, &close));
    assert!(scorer.safe_border_change(&close, &clear));
    assert!(
        scorer.readability_cost_for(&close, &[], EdgeKind::Connection)
            > scorer.readability_cost_for(&close, &[], EdgeKind::Dependency)
    );
    scorer.set_kind(EdgeKind::Connection);
    assert_eq!(
        scorer.readability_cost(&close),
        scorer.readability_cost_for(&close, &[], EdgeKind::Connection)
    );
    assert_eq!(scorer.border_metrics(&clear).minimum_deficit, 0);
}

#[test]
fn equal_geometry_uses_crossings_as_a_stable_tie_breaker() {
    let clear = points(&[(10, 50), (10, 90), (110, 90), (110, 50)]);
    let crossing = points(&[(10, 50), (10, 10), (110, 10), (110, 50)]);
    for reverse in [false, true] {
        let mut occupied = [points(&[(50, 0), (50, 30)]), points(&[(70, 0), (70, 30)])];
        if reverse {
            occupied.reverse();
        }
        let mut scorer = Scorer::default();
        for path in occupied {
            scorer.insert(path);
        }
        assert!(scorer.score(&clear, &[]) < scorer.score(&crossing, &[]));
        for candidates in [
            vec![clear.clone(), crossing.clone()],
            vec![crossing.clone(), clear.clone()],
        ] {
            assert_eq!(scorer.choose(candidates, &[]), Some(clear.clone()));
        }
        let score = scorer.score(&crossing, &[]);
        let conflicts: u128 = crossing
            .windows(2)
            .map(|p| scorer.segment_cost(p[0], p[1]))
            .sum();
        assert_eq!(
            score.cost,
            score.length + score.bends as u128 * BEND_COST + conflicts
        );
        assert_eq!(conflicts, 2 * CROSSING_COST);
    }
}

#[test]
fn candidate_budget_limits_stretch_even_under_heavy_congestion() {
    let short = points(&[(100, 500), (600, 500)]);
    let long = points(&[
        (100, 500),
        (140, 500),
        (140, 2500),
        (560, 2500),
        (560, 500),
        (600, 500),
    ]);
    let mut scorer = Scorer::default();
    for _ in 0..10000 {
        scorer.insert(points(&[(350, 400), (350, 600)]));
    }
    assert!(scorer.score(&long, &[]) < scorer.score(&short, &[]));
    assert_eq!(scorer.choose(vec![long, short.clone()], &[]), Some(short));
}

#[test]
fn ordinary_crossings_do_not_pay_for_extra_bends_or_detours() {
    let direct = points(&[(100, 500), (600, 500)]);
    let modest = points(&[
        (100, 500),
        (140, 500),
        (140, 550),
        (560, 550),
        (560, 500),
        (600, 500),
    ]);
    let extreme = points(&[
        (100, 500),
        (140, 500),
        (140, 2000),
        (560, 2000),
        (560, 500),
        (600, 500),
    ]);
    let mut scorer = Scorer::default();
    scorer.insert(points(&[(350, 480), (350, 520)]));
    assert!(scorer.score(&direct, &[]) < scorer.score(&extreme, &[]));
    assert!(scorer.score(&direct, &[]) < scorer.score(&modest, &[]));
    assert!(scorer.safe_shortcut(&extreme, &direct, &[], &mut None, None));
    assert!(scorer.safe_shortcut(&modest, &direct, &[], &mut None, None));
    for _ in 0..7 {
        scorer.insert(points(&[(350, 480), (350, 520)]));
    }
    assert!(scorer.score(&direct, &[]) < scorer.score(&extreme, &[]));
    let zigzag: Vec<_> = (0..24)
        .map(|i| Point {
            x: 100 + (i / 2) * 40,
            y: 550 + (i % 4 / 2) * 10,
        })
        .collect();
    let scorer = Scorer::default();
    assert!(scorer.score(&direct, &[]) < scorer.score(&zigzag, &[]));
}

#[test]
fn replacing_routes_matches_a_fresh_index() {
    let mut paths = vec![
        points(&[(10, 50), (90, 50), (10, 50)]),
        points(&[(50, 10), (50, 90), (50, 10)]),
        points(&[(20, 50), (80, 50), (80, 100)]),
    ];
    let mut scorer = Scorer::default();
    for path in &paths {
        scorer.insert(path.clone());
    }
    let queries = [
        points(&[(0, 50), (100, 50)]),
        points(&[(50, 0), (50, 100)]),
        points(&[(0, 30), (100, 30), (100, 70), (0, 70)]),
    ];
    for index in [0, 1, 2, 0] {
        scorer.remove(index);
        let mut fresh = Scorer::default();
        for (other, path) in paths.iter().enumerate() {
            if other != index {
                fresh.insert(path.clone());
            }
        }
        for query in &queries {
            assert_eq!(scorer.score(query, &[]), fresh.score(query, &[]));
            let expected: usize = fresh
                .paths
                .iter()
                .map(|path| {
                    query
                        .windows(2)
                        .flat_map(|a| path.windows(2).filter_map(move |b| crossing(a, b)))
                        .collect::<BTreeSet<_>>()
                        .len()
                })
                .sum();
            assert_eq!(scorer.score(query, &[]).crossings, expected);
            for pair in query.windows(2) {
                assert_eq!(
                    scorer.segment_cost(pair[0], pair[1]),
                    fresh.segment_cost(pair[0], pair[1])
                );
            }
        }
        paths[index] = queries[index].clone();
        scorer.replace(index, paths[index].clone());
        assert_eq!(scorer.paths.len(), paths.len());
    }
}

#[test]
fn grid_crossings_preserve_path_multiplicity_but_not_repeated_segments() {
    let mut scorer = Scorer::default();
    for _ in 0..3 {
        scorer.insert(points(&[(50, 10), (50, 90), (50, 10)]));
    }
    let a = Point { x: 10, y: 50 };
    let b = Point { x: 90, y: 50 };
    assert_eq!(scorer.score(&[a, b], &[]).crossings, 3);
    assert_eq!(scorer.segment_cost(a, b), 3 * CROSSING_COST);
    assert_eq!(
        scorer.segment_cost(Point { x: 10, y: 10 }, Point { x: 90, y: 10 }),
        0
    );
}

#[test]
fn grid_cost_counts_crossings_at_subdivision_vertices_and_occupied_segments() {
    let mut scorer = Scorer::default();
    scorer.insert(points(&[(50, 10), (50, 90)]));
    let full = scorer.segment_cost(Point { x: 10, y: 50 }, Point { x: 90, y: 50 });
    let split = scorer.segment_cost(Point { x: 10, y: 50 }, Point { x: 50, y: 50 })
        + scorer.segment_cost(Point { x: 50, y: 50 }, Point { x: 90, y: 50 })
        + scorer.junction_cost(Point { x: 50, y: 50 }, true);
    assert!(full > 0);
    assert_eq!(full, split);
    assert_eq!(
        full,
        scorer.segment_cost(Point { x: 90, y: 50 }, Point { x: 10, y: 50 })
    );
    assert!(scorer.segment_cost(Point { x: 50, y: 20 }, Point { x: 50, y: 80 }) > 0);
    assert_eq!(
        scorer.segment_cost(Point { x: 10, y: 100 }, Point { x: 90, y: 100 }),
        0
    );
}

#[test]
fn longer_clear_route_beats_shorter_overlapping_route() {
    let mut scorer = Scorer::default();
    scorer.insert(points(&[(20, 50), (80, 50)]));
    let short = points(&[(0, 50), (100, 50)]);
    let clear = points(&[(0, 50), (0, 100), (100, 100), (100, 50)]);
    assert!(scorer.score(&clear, &[]) < scorer.score(&short, &[]));
}

#[test]
fn crossings_are_less_expensive_than_bends_and_length() {
    let mut scorer = Scorer::default();
    scorer.insert(points(&[(50, 20), (50, 80)]));
    let crossing = points(&[(0, 50), (100, 50)]);
    let clear = points(&[(0, 50), (0, 100), (100, 100), (100, 50)]);
    assert_eq!(scorer.score(&crossing, &[]).crossings, 1);
    assert!(scorer.score(&crossing, &[]) < scorer.score(&clear, &[]));
}

#[test]
fn card_interiors_take_priority_over_edge_overlap() {
    let mut scorer = Scorer::default();
    let around = points(&[(0, 150), (0, 250), (500, 250), (500, 150)]);
    scorer.insert(around.clone());
    let through = points(&[(0, 150), (500, 150)]);
    let nodes = [Bounds::card(Point { x: 100, y: 100 })];
    assert!(scorer.score(&around, &nodes) < scorer.score(&through, &nodes));
}

#[test]
fn overlap_is_direction_independent_and_contacts_do_not_cross() {
    let mut scorer = Scorer::default();
    scorer.insert(points(&[(10, 20), (100, 20)]));
    assert_eq!(
        scorer.score(&points(&[(80, 20), (30, 20)]), &[]).overlap,
        50
    );
    assert_eq!(
        scorer.score(&points(&[(50, 20), (50, 80)]), &[]).crossings,
        0
    );
    assert_eq!(
        scorer.score(&points(&[(50, 20), (50, 80)]), &[]),
        scorer.score(&points(&[(50, 20), (50, 80)]), &[])
    );
}

#[test]
fn equal_overlap_and_crossings_prefer_fewer_bends_then_shorter_paths() {
    let scorer = Scorer::default();
    let direct = points(&[(0, 10), (100, 10)]);
    let detour = points(&[(0, 10), (0, 30), (100, 30), (100, 10)]);
    assert!(scorer.score(&direct, &[]) < scorer.score(&detour, &[]));
    assert!(scorer.score(&direct, &[]) < scorer.score(&points(&[(0, 10), (200, 10)]), &[]));
}

#[test]
fn branch_soft_cost_uses_its_own_endpoint_exclusions() {
    let mut scorer = Scorer::default();
    let path = points(&[(0, 50), (100, 50)]);
    let card = Bounds {
        origin: Point { x: 20, y: 20 },
        width: 40,
        height: 60,
    };
    let clear = scorer.readability_cost(&path);
    assert_eq!(
        scorer.readability_cost_with_soft(&path, &[card.into()]),
        clear + 80
    );
    scorer.set_soft(vec![card]);
    assert_eq!(scorer.readability_cost_with_soft(&path, &[]), clear);
    assert_eq!(
        scorer.readability_cost_with_soft(&path, &[card.into()]),
        clear + 80
    );
}

#[test]
fn bend_contacts_have_no_crossing_cost_in_either_direction_or_axis() {
    for horizontal in [true, false] {
        let point = |x, y| {
            if horizontal {
                Point { x, y }
            } else {
                Point { x: y, y: x }
            }
        };
        let mut scorer = Scorer::default();
        scorer.insert(vec![point(50, 10), point(50, 90)]);
        for x in [10, 90] {
            let approach = scorer.segment_cost(point(x, 50), point(50, 50));
            let departure = scorer.segment_cost(point(50, 50), point(50, 100));
            let path = [point(x, 50), point(50, 50), point(50, 100)];
            let score = scorer.score(&path, &[]);
            assert_eq!(score.crossings, 0);
            assert_eq!(approach + departure, score.overlap * 8);
            assert_eq!(
                scorer.junction_cost(point(50, 50), horizontal),
                CROSSING_COST
            );
        }
    }
}

fn crossing(first: &[Point], second: &[Point]) -> Option<(usize, usize)> {
    let (h, v) = match (first[0].y == first[1].y, second[0].y == second[1].y) {
        (true, false) => (first, second),
        (false, true) => (second, first),
        _ => return None,
    };
    let (x, y) = (v[0].x, h[0].y);
    match x > h[0].x.min(h[1].x)
        && x < h[0].x.max(h[1].x)
        && y > v[0].y.min(v[1].y)
        && y < v[0].y.max(v[1].y)
    {
        true => Some((x, y)),
        false => None,
    }
}
#[test]
fn changing_masks_filter_visible_contacts_without_discarding_frames() {
    let outer = Bounds {
        origin: Point { x: 100, y: 100 },
        width: 10000,
        height: 10000,
    };
    let partial = Bounds {
        origin: Point { x: 80, y: 80 },
        width: 100,
        height: 100,
    };
    let mut frames = vec![outer, partial];
    frames.extend((0..1000).map(|i| Bounds {
        origin: Point {
            x: 120 + i * 8,
            y: 120 + i * 8,
        },
        width: 40,
        height: 40,
    }));
    let mut scorer = Scorer::default();
    scorer.set_borders(&frames);
    let boundary = points(&[(220, 100), (300, 100)]);
    let inside = points(&[(128, 120), (140, 120)]);
    let outside = points(&[(220, 96), (300, 96)]);
    let visible_partial = points(&[(100, 80), (160, 80)]);
    assert_eq!(scorer.border_frames().len(), frames.len());
    assert!(scorer.border_metrics(&boundary).cost() > 0);
    assert!(scorer.border_metrics(&inside).cost() > 0);
    scorer.set_soft(vec![Occluder {
        bounds: outer,
        cost: 1,
        step: 2,
    }]);
    assert_eq!(scorer.border_frames().len(), frames.len());
    assert_eq!(scorer.border_metrics(&boundary).cost(), 0);
    assert_eq!(scorer.border_metrics(&inside).cost(), 0);
    assert!(scorer.border_contacts(&boundary).is_empty());
    assert!(scorer.border_contacts(&inside).is_empty());
    assert!(scorer.border_metrics(&outside).cost() > 0);
    assert!(
        scorer
            .border_contacts(&visible_partial)
            .iter()
            .any(|contact| contact.frame.bounds == partial)
    );
    scorer.set_soft(vec![outer]);
    assert_eq!(scorer.border_frames().len(), frames.len());
    assert!(scorer.border_metrics(&boundary).cost() > 0);
    assert_eq!(scorer.border_metrics(&inside).cost(), 0);
    scorer.set_soft(Vec::<Occluder>::new());
    assert_eq!(scorer.border_frames().len(), frames.len());
    assert!(scorer.border_metrics(&boundary).cost() > 0);
    assert!(scorer.border_metrics(&inside).cost() > 0);
}

#[test]
fn saved_port_scores_recheck_eligibility_and_preserve_ties() {
    let mut scorer = Scorer::default();
    let straight = points(&[(0, 0), (100, 0)]);
    scorer.insert(straight.clone());
    scorer.insert(straight.clone());
    let detour = points(&[(0, 0), (0, 350), (100, 350), (100, 0)]);
    let high = points(&[(0, 0), (0, 40), (100, 40), (100, 0)]);
    let low = points(&[(0, 0), (0, 60), (100, 60), (100, 0)]);
    let mut scores = vec![(3, scorer.score(&detour, &[]))];
    let choose = |scores: &[(usize, Score)]| {
        let i = Scorer::best_score_index(scores.iter().map(|(_, score)| score))?;
        Some(scores[i].0)
    };
    assert_eq!(choose(&[]), None);
    assert_eq!(choose(&scores), Some(3));
    scores.push((2, scorer.score(&straight, &[])));
    assert!(scores[0].1.cost < scores[1].1.cost);
    assert_eq!(choose(&scores), Some(2));
    scores.push((1, scorer.score(&high, &[])));
    scores.push((0, scorer.score(&low, &[])));
    assert_eq!(choose(&scores), Some(1));
    scores.push((4, scorer.score(&high, &[])));
    scores.swap(2, 4);
    assert_eq!(choose(&scores), Some(4));
    scores.sort_by_key(|(rank, _)| *rank);
    assert_eq!(choose(&scores), Some(1));
}

#[test]
fn line_coverage_preserves_repeated_segments_across_promotion() {
    for vertical in [false, true] {
        let point = |x| {
            if vertical {
                Point { x: 40, y: x }
            } else {
                Point { x, y: 40 }
            }
        };
        let mut scorer = Scorer::default();
        let check = |s: &Scorer, indexed: bool| {
            let lines = if vertical { &s.vertical } else { &s.horizontal };
            assert_eq!(lines[&40].coverage.is_some(), indexed);
            for (from, to) in [(10, 45), (55, 0), (0, 10), (35, 35)] {
                let probe = [point(from), point(to)];
                let expected: u128 = s
                    .paths
                    .iter()
                    .map(|p| super::super::refinement::overlap(&probe, p) as u128)
                    .sum();
                assert_eq!(s.score(&probe, &[]).overlap, expected);
                assert_eq!(s.overlap_length(&probe), expected);
                assert_eq!(s.overlaps(&probe), expected > 0);
            }
        };
        for _ in 0..Line::DIRECT_LIMIT {
            scorer.insert(vec![point(50), point(10)]);
        }
        check(&scorer, false);
        scorer.replace(
            0,
            vec![point(10), point(45), point(20), point(20), point(40)],
        );
        check(&scorer, true);
        scorer.remove(0);
        check(&scorer, true);
        scorer.truncate(0);
        assert!(scorer.horizontal.is_empty() && scorer.vertical.is_empty());
    }
}

#[test]
fn geometric_bound_keeps_full_scoring_for_ties() {
    let path = points(&[(10, 10), (30, 10), (30, 40), (50, 40)]);
    let mut scorer = Scorer::default();
    let bound = 70 + 2 * BEND_COST;
    assert_eq!(Scorer::base_cost(&path), bound);
    assert!(scorer.attains_bound(&path, bound));
    assert!(!scorer.attains_bound(&path, bound - 1));
    scorer.insert(points(&[(30, 20), (30, 30)]));
    assert!(!scorer.attains_bound(&path, bound));
    scorer.set_soft(vec![Bounds {
        origin: Point { x: 20, y: 15 },
        width: 20,
        height: 15,
    }]);
    assert!(scorer.readability_cost(&path) > bound + 80);
    assert!(!scorer.attains_bound(&path, bound));
}

#[test]
fn lane_score_bound_respects_crossing_priority_and_equal_costs() {
    let wall = [Bounds {
        origin: Point { x: 30, y: 10 },
        width: 20,
        height: 20,
    }];
    let direct = points(&[(0, 20), (100, 20)]);
    let clear = points(&[(0, 20), (0, 40), (100, 40), (100, 20)]);
    let tie = points(&[(0, 20), (0, 0), (100, 0), (100, 20)]);
    let long = points(&[(0, 20), (0, 80), (100, 80), (100, 20)]);
    let mut scorer = Scorer::default();
    for _ in 0..2 {
        for a in [&direct, &clear, &tie, &long] {
            let best = scorer.score(a, &wall);
            for b in [&direct, &clear, &tie, &long] {
                let candidate = scorer.score(b, &wall);
                assert_eq!(
                    scorer.improving_score(b, &wall, &best),
                    (candidate < best).then_some(candidate)
                );
            }
        }
        scorer.insert(clear.clone());
    }
}

#[test]
fn crossing_bound_uses_the_cheaper_of_scaled_passage_and_detour() {
    let mask = Occluder {
        bounds: Bounds {
            origin: Point { x: 11, y: 11 },
            width: 30,
            height: 30,
        },
        step: 2,
        cost: 1,
    };
    for rotate in [false, true] {
        let p = |x, y| {
            if rotate {
                Point { x: y, y: x }
            } else {
                Point { x, y }
            }
        };
        let a = p(5, 26);
        let b = p(47, 26);
        assert_eq!(mask.crossing_bound(a, b), 15);
        assert_eq!(mask.crossing_bound(b, a), 15);
        assert_eq!(mask.crossing_bound(p(5, 12), b), 2);
        assert_eq!(mask.crossing_bound(p(5, 11), b), 0);
        assert_eq!(mask.crossing_bound(p(21, 21), p(26, 26)), 6);
        for y in 0..=50 {
            let path = [a, p(5, y), p(47, y), b];
            let cost = path
                .windows(2)
                .map(|pair| {
                    let [u, v] = [pair[0], pair[1]];
                    (u.x.abs_diff(v.x) + u.y.abs_diff(v.y)) as u128
                        + Scorer::occlusion_in(&[mask], u, v)
                })
                .sum::<u128>();
            assert!(cost >= 42 + mask.crossing_bound(a, b));
        }
    }
}

#[test]
fn port_score_keeps_routes_that_a_later_baseline_can_admit() {
    let mut scorer = Scorer::default();
    scorer.set_soft(vec![Bounds {
        origin: Point { x: 0, y: 90 },
        width: 800,
        height: 20,
    }]);
    let original = points(&[(0, 100), (700, 100)]);
    let later = points(&[(0, 100), (200, 100), (200, 101), (499, 101)]);
    let zigzag = points(&[
        (0, 0),
        (100, 0),
        (100, 2),
        (200, 2),
        (200, 0),
        (300, 0),
        (300, 2),
        (400, 2),
        (400, 0),
        (500, 0),
    ]);
    let first = scorer.score(&original, &[]);
    let revised = scorer.score(&later, &[]);
    let tied = Scorer::base_cost(&later);
    let retained = scorer.port_score(&zigzag, 500, tied, first.cost).unwrap();
    assert_eq!(retained, scorer.score(&zigzag, &[]));
    assert!(
        scorer
            .port_score(&zigzag, 500, tied - 1, first.cost)
            .is_none()
    );
    let scores = [first, retained, revised];
    assert_eq!(Scorer::best_score_index(scores[..2].iter()), Some(0));
    assert_eq!(Scorer::best_score_index(scores.iter()), Some(1));
}

#[test]
fn port_score_protects_geometric_baselines_and_cost_ties() {
    let mut scorer = Scorer::default();
    scorer.set_soft(vec![Occluder {
        bounds: Bounds {
            origin: Point { x: 11, y: 10 },
            width: 40,
            height: 40,
        },
        step: 2,
        cost: 3,
    }]);
    let path = points(&[(0, 20), (25, 20), (25, 48), (100, 48)]);
    let base = Scorer::base_cost(&path);
    let full = scorer.score(&path, &[]);
    assert_eq!(full.cost, base + (7 + 14 + 13) * 3);
    for baseline in [base, base + 1] {
        assert_eq!(
            scorer.port_score(&path, 100, baseline, base + 1).unwrap(),
            full
        );
    }
    assert_eq!(
        scorer.port_score(&path, 100, base - 1, full.cost).unwrap(),
        full
    );
    for limit in [base - 1, base, full.cost - 1] {
        assert!(scorer.port_score(&path, 100, base - 1, limit).is_none());
    }
}
