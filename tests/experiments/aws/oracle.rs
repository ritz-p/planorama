#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Point {
    x: usize,
    y: usize,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Bounds {
    origin: Point,
    width: usize,
    height: usize,
}
struct Entity {
    scope: usize,
}
struct Node {
    entity: Entity,
    module: usize,
}
struct Edge {
    from: usize,
    to: usize,
}
struct Graph {
    nodes: Vec<Node>,
    edges: Vec<Edge>,
}
struct Tree {
    parents: Vec<Option<usize>>,
}
struct Layout<'a> {
    containers: &'a [usize],
    containment: Tree,
    bounds: Vec<Bounds>,
    positions: Vec<Point>,
}
include!("ordering.rs");

fn main() {
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for targets in orders {
        for anneal in [false, true] {
            for separated in [false, true] {
                let graph = Graph {
                    nodes: (0..6)
                        .map(|i| Node {
                            entity: Entity { scope: 0 },
                            module: if i < 3 { 0 } else { i },
                        })
                        .collect(),
                    edges: (0..3)
                        .map(|i| Edge {
                            from: i,
                            to: targets[i] + 3,
                        })
                        .collect(),
                };
                let parents = (0..6)
                    .map(|i| Some(usize::from(separated && i == 2)))
                    .collect();
                let bounds: Vec<_> = (0..6)
                    .map(|i| Bounds {
                        origin: Point {
                            x: i / 3 * 512,
                            y: i % 3 * 128,
                        },
                        width: 320,
                        height: 96,
                    })
                    .collect();
                let mut layout = Layout {
                    containers: &[],
                    containment: Tree { parents },
                    positions: bounds.iter().map(|b| b.origin).collect(),
                    bounds,
                };
                reorder(&graph, &mut layout, anneal);
                let score = |order: [usize; 3]| {
                    let mut crossings = 0;
                    for i in 0..3 {
                        for j in 0..i {
                            if (order[i] < order[j]) != (targets[i] < targets[j]) {
                                crossings += 1;
                            }
                        }
                    }
                    (
                        crossings,
                        (0..3).map(|i| order[i].abs_diff(targets[i])).sum::<usize>(),
                    )
                };
                let valid = |o: &[usize; 3]| !separated || o[2] == 2;
                let optimum = orders.into_iter().filter(valid).map(score).min().unwrap();
                let found = [0, 1, 2].map(|i| layout.bounds[i].origin.y / 128);
                assert!(valid(&found) && orders.contains(&found));
                assert_eq!(score(found), optimum);
                for i in 0..6 {
                    assert_eq!(layout.positions[i], layout.bounds[i].origin);
                    if i >= 3 {
                        assert_eq!(layout.positions[i].y, (i - 3) * 128);
                    }
                }
            }
        }
    }
}
