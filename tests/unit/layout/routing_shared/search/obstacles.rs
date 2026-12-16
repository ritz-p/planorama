use super::*;

#[test]
fn grid_matches_rectangle_intersections_in_both_directions() {
    use crate::layout::{Point, routing_shared::crosses};
    let xs = [0, 5, 10, 18, 30, 45, 60];
    let ys = [0, 4, 8, 16, 25, 40, 60];
    let obstacles = [
        Bounds {
            origin: Point { x: 5, y: 8 },
            width: 25,
            height: 17,
        },
        Bounds {
            origin: Point { x: 18, y: 16 },
            width: 27,
            height: 24,
        },
        Bounds {
            origin: Point { x: 1, y: 1 },
            width: 2,
            height: 2,
        },
    ];
    let grid = Grid::new(&xs, &ys, &obstacles);
    let dense = Grid::new(&xs, &ys, &obstacles.repeat(16));
    for y in 0..ys.len() {
        for x in 0..xs.len() {
            let from = y * xs.len() + x;
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                if nx >= xs.len() || ny >= ys.len() {
                    continue;
                }
                let to = ny * xs.len() + nx;
                let expected = obstacles.iter().any(|&bounds| {
                    crosses(
                        Point { x: xs[x], y: ys[y] },
                        Point {
                            x: xs[nx],
                            y: ys[ny],
                        },
                        bounds,
                    )
                });
                assert_eq!(grid.blocks(from, to), expected);
                assert_eq!(grid.blocks(to, from), expected);
                assert_eq!(dense.blocks(from, to), expected);
            }
        }
    }
}

#[test]
fn bend_bounds_include_detours_and_respect_every_open_step() {
    use crate::layout::Point;
    let axis = [0, 1, 2, 3, 4, 5, 6, 7, 8];
    let barrier = Bounds {
        origin: Point { x: 3, y: 0 },
        width: 2,
        height: 6,
    };
    let grid = Grid::new(&axis, &axis, &[barrier]);
    let end = 2 * axis.len() + 7;
    for final_direction in [1, 2] {
        let bounds = grid.bend_bounds(end, final_direction);
        let start = 2 * axis.len() + 1;
        assert_eq!(
            bounds[start],
            if final_direction == 1 { [4, 3] } else { [3, 2] }
        );
        assert_eq!(bounds[end][final_direction - 1], 0);
        for (i, pair) in bounds.iter().enumerate() {
            assert!(pair[0].abs_diff(pair[1]) <= 1);
            for (direction, stride) in [1, axis.len()].into_iter().enumerate() {
                let j = i + stride;
                if j >= bounds.len() || (direction == 0 && j % axis.len() == 0) || grid.blocks(i, j)
                {
                    continue;
                }
                assert_eq!(pair[direction], bounds[j][direction]);
            }
        }
    }
}

#[test]
fn single_column_steps_use_vertical_obstacles() {
    let grid = Grid::new(
        &[10],
        &[0, 5, 10, 15, 20],
        &[Bounds {
            origin: crate::layout::Point { x: 5, y: 5 },
            width: 10,
            height: 10,
        }],
    );
    for (i, blocked) in [false, true, true, false].into_iter().enumerate() {
        assert_eq!(grid.blocks(i, i + 1), blocked);
        assert_eq!(grid.blocks(i + 1, i), blocked);
    }
}

#[test]
fn painted_walls_match_dense_and_budgeted_counts() {
    let axis = [0, 10, 20, 30, 40];
    let rect = Bounds {
        origin: crate::layout::Point { x: 5, y: 5 },
        width: 30,
        height: 30,
    };
    let painted = Grid::new(&axis, &axis, &[rect]);
    assert!(matches!(painted.horizontal, Walls::Painted(_)));
    let dense = Grid::new(&axis, &axis, &[rect; 256]);
    assert!(matches!(dense.horizontal, Walls::Counts(_)));
    let single = [rect];
    let mut future = std::pin::pin!(Grid::new_step(&axis, &axis, &single));
    let std::task::Poll::Ready(limited) =
        crate::work::step(future.as_mut(), usize::MAX, true).unwrap()
    else {
        panic!("budgeted grid should fit")
    };
    assert!(matches!(limited.vertical, Walls::Counts(_)));
    for grid in [dense, limited] {
        assert!(grid.blocks(6, 7));
        assert!(grid.blocks(11, 6));
        assert!(!grid.blocks(0, 1));
        assert!(!grid.blocks(5, 0));
        for direction in [1, 2] {
            assert_eq!(
                grid.bend_bounds(24, direction),
                painted.bend_bounds(24, direction)
            );
        }
    }
}

#[test]
fn painted_walls_preserve_overlapping_ranges_across_word_boundaries() {
    use crate::layout::Point;
    let xs: Vec<_> = (0..199).collect();
    let ys = [0, 1, 2, 3, 4];
    let obstacles = [
        Bounds {
            origin: Point { x: 0, y: 0 },
            width: 185,
            height: 2,
        },
        Bounds {
            origin: Point { x: 50, y: 1 },
            width: 64,
            height: 3,
        },
        Bounds {
            origin: Point { x: 111, y: 1 },
            width: 87,
            height: 3,
        },
    ];
    let painted = Grid::new(&xs, &ys, &obstacles);
    let dense = Grid::new(&xs, &ys, &obstacles.repeat(16));
    assert!(matches!(painted.horizontal, Walls::Painted(_)));
    assert!(matches!(dense.horizontal, Walls::Counts(_)));
    let size = xs.len() * ys.len();
    for from in 0..size {
        for stride in [1, xs.len()] {
            if from + stride >= size || (stride == 1 && (from + 1) % xs.len() == 0) {
                continue;
            }
            let to = from + stride;
            let expected = dense.blocks(from, to);
            assert_eq!(painted.blocks(from, to), expected);
            assert_eq!(painted.blocks(to, from), expected);
        }
    }
    for direction in [1, 2] {
        assert_eq!(
            painted.bend_bounds(size - 1, direction),
            dense.bend_bounds(size - 1, direction)
        );
    }
}
