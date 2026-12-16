use super::*;

fn p(x: usize, y: usize) -> Point {
    Point { x, y }
}

fn gap() -> Expansion {
    Expansion::between(&[60, 500, 830], &[60, 520, 850], &[160, 620, 950]).unwrap()
}

#[test]
fn reuse_requires_one_wide_gutter_and_a_rigid_suffix() {
    let g = gap();
    assert_eq!((g.left, g.right, g.growth), (184, 476, 20));
    let old = [60, 500, 830];
    for next in [
        [60, 500, 830],
        [60, 480, 810],
        [60, 520, 870],
        [80, 520, 850],
    ] {
        assert!(Expansion::between(&old, &next, &[160, 620, 950]).is_none());
    }
    assert!(Expansion::between(&[60, 260], &[60, 520], &[160, 620]).is_none());
    assert!(Expansion::between(&[60, 500], &[60, 520], &[60, 620]).is_none());
    assert!(Expansion::between(&[60, 500], &[60, 520], &[160, 520]).is_none());
}

#[test]
fn moving_interior_lanes_cannot_reduce_overlap_or_change_crossings() {
    let g = gap();
    let route = |x, right| [p(160, 100), p(x, 100), p(x, 200), p(right, 200)];
    let old = route(320, 500);
    for x in [320, 330, 340] {
        assert!(g.preserves(&old, &route(x, 520)));
    }
    for x in [184, 319, 341, 496] {
        assert!(!g.preserves(&old, &route(x, 520)));
    }
    assert!(!g.preserves(&old, &route(330, 519)));
    let mut shifted = route(330, 520);
    shifted[2].y += 1;
    assert!(!g.preserves(&old, &shifted));
    assert!(!g.preserves(&old, &old[..2]));
    let two = [p(250, 10), p(250, 50), p(350, 50), p(350, 90)];
    assert!(!g.preserves(&two, &two));
}

#[test]
fn scored_crossings_require_clear_single_pass_and_matching_endpoints() {
    let g = gap();
    let mut scorer = Scorer::default();
    let a = p(176, 100);
    let b = p(484, 200);
    let end = p(504, 200);
    let path = [a, p(184, 100), p(184, 200), b];
    assert_eq!(
        g.translate(&path, a, end, &scorer),
        Some(vec![a, p(184, 100), p(184, 200), end])
    );
    assert!(g.translate(&path, p(176, 101), end, &scorer).is_none());
    assert!(g.translate(&path, a, p(505, 200), &scorer).is_none());
    let turn_back = [a, p(484, 100), p(484, 130), p(476, 130), p(476, 200), b];
    assert!(g.translate(&turn_back, a, end, &scorer).is_none());
    let repeated = [a, p(476, 100), p(476, 130), p(184, 130), p(184, 200), b];
    assert!(g.translate(&repeated, a, end, &scorer).is_none());
    scorer.insert(vec![p(320, 200), p(480, 200)]);
    assert!(g.translate(&path, a, end, &scorer).is_none());
}

#[test]
fn widening_reuses_scored_paths_until_the_first_changed_reservation() {
    let mut cache = GutterPaths::default();
    let mut hits = 0;
    for (pass, right) in [500, 520, 540, 580].into_iter().enumerate() {
        cache.begin(&[60, right], &[160, right + 100]);
        let obstacles = [60, right].map(|x| Bounds {
            origin: p(x, 100),
            width: 100,
            height: 200,
        });
        let mut scorer = Scorer::default();
        scorer.set_borders(&obstacles);
        let middle = if pass == 2 {
            290
        } else {
            300 + (right - 500) / 2
        };
        let occupied = vec![p(160, 140), p(middle, 140), p(middle, 260), p(right, 260)];
        cache.record(0, &occupied);
        scorer.insert(occupied);
        let start = p(176, 200);
        let end = p(right - 16, 200);
        for from in [Side::Right, Side::Top, Side::Bottom, Side::Left] {
            for to in [Side::Right, Side::Top, Side::Bottom, Side::Left] {
                let sides = (from, to);
                let expected = search::search(start, end, &obstacles, Some(&scorer), Some(sides));
                let before = search::GRID_SEARCH_COUNT.get();
                let actual = crate::work::complete(
                    cache.search_step(start, end, sides, &obstacles, &scorer),
                );
                assert_eq!(actual, expected);
                if search::GRID_SEARCH_COUNT.get() == before {
                    assert_eq!(pass, 1);
                    hits += 1;
                }
            }
        }
    }
    assert!(hits > 0);
}

#[test]
fn cached_searches_match_fresh_grids_across_multiple_widenings() {
    for blocked in [false, true] {
        let mut cache = GutterPaths::default();
        let mut hits = 0;
        for right in [560, 580, 611, 780] {
            let columns = [60, 260, right, right + 260];
            let widths = columns.map(|x| x + 100);
            cache.begin(&columns, &widths);
            let mut obstacles = Vec::new();
            for (index, x) in columns.into_iter().enumerate() {
                for y in [50, 240, 480] {
                    let y = if index == 1 || index == 2 { y + 70 } else { y };
                    obstacles.push(Bounds {
                        origin: p(x, y),
                        width: 100,
                        height: 110,
                    });
                }
            }
            let mut scorer = Scorer::default();
            scorer.set_borders(&obstacles);
            if blocked {
                let shift = right - 560;
                for path in [
                    vec![p(176, 94), p(384, 94), p(384, 560)],
                    vec![p(200, 254), p(820 + shift, 254)],
                    vec![p(right - 24, 160), p(right - 24, 690)],
                ] {
                    cache.record(scorer.len(), &path);
                    scorer.insert(path);
                }
            }
            let start = p(176, 104);
            let end = p(right + 244, 528);
            for a in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
                for b in [Side::Top, Side::Right, Side::Bottom, Side::Left] {
                    let sides = (a, b);
                    let expected =
                        search::search(start, end, &obstacles, Some(&scorer), Some(sides));
                    let before = search::GRID_SEARCH_COUNT.get();
                    let actual = crate::work::complete(
                        cache.search_step(start, end, sides, &obstacles, &scorer),
                    );
                    assert_eq!(actual, expected);
                    hits += usize::from(search::GRID_SEARCH_COUNT.get() == before);
                }
            }
        }
        assert!(hits > 0);
    }
}

#[test]
fn pass_storage_reuses_capacity_without_reusing_stale_paths() {
    let mut cache = GutterPaths::default();
    let key = (0, Side::Right as usize, Side::Left as usize);
    let candidate = [p(176, 100), p(484, 100)];
    let chosen = [p(160, 100), p(500, 100)];
    cache.begin(&[60, 500], &[160, 600]);
    cache.current.save(key, &candidate);
    cache.record(0, &chosen);
    cache.current.save(key, &candidate);
    assert_eq!(cache.current.points.len(), candidate.len() + chosen.len());
    let capacity = cache.current.points.capacity();

    cache.begin(&[60, 520], &[160, 620]);
    assert_eq!(cache.previous.candidate(key), Some(candidate.as_slice()));
    assert_eq!(cache.previous.chosen(0), Some(chosen.as_slice()));
    assert!(cache.current.candidate(key).is_none());
    cache.record(0, &[p(160, 100), p(520, 100)]);
    assert!(cache.expansion.is_some());

    cache.begin(&[60, 540], &[160, 640]);
    assert!(cache.previous.candidate(key).is_none());
    assert!(cache.current.candidate(key).is_none());
    assert!(cache.current.chosen(0).is_none());
    assert!(cache.current.points.is_empty());
    assert_eq!(cache.current.points.capacity(), capacity);
}

#[test]
fn incomplete_reservation_history_disables_the_next_expansion() {
    for (index, length) in [(1, 2), (0, GutterPaths::MAX_POINTS + 1)] {
        let mut cache = GutterPaths::default();
        cache.begin(&[60, 500], &[160, 600]);
        cache.current.save((0, 0, 1), &[p(176, 100), p(484, 100)]);
        cache.record(index, &vec![p(160, 100); length]);
        cache.begin(&[60, 520], &[160, 620]);
        assert!(cache.expansion.is_none());
        assert!(cache.previous.points.is_empty());
        assert!(cache.previous.candidates.is_empty());
        cache.record(0, &[p(160, 100), p(520, 100)]);
        cache.begin(&[60, 540], &[160, 640]);
        assert!(cache.expansion.is_some());
    }
}
