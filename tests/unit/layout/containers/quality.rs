use super::*;
use crate::layout::metrics::measure;

fn hidden_length(path: &[Point], occluders: &[Bounds]) -> usize {
    path.windows(2)
        .map(|p| {
            let mut intervals: Vec<_> = occluders
                .iter()
                .filter(|&&b| crate::layout::routing_shared::crosses(p[0], p[1], b))
                .map(|b| {
                    if p[0].x == p[1].x {
                        (
                            p[0].y.min(p[1].y).max(b.origin.y),
                            p[0].y.max(p[1].y).min(b.origin.y + b.height),
                        )
                    } else {
                        (
                            p[0].x.min(p[1].x).max(b.origin.x),
                            p[0].x.max(p[1].x).min(b.right()),
                        )
                    }
                })
                .collect();
            intervals.sort_unstable();
            let mut end = 0;
            intervals
                .into_iter()
                .map(|(start, next)| {
                    let length = next.saturating_sub(start.max(end));
                    end = end.max(next);
                    length
                })
                .sum::<usize>()
        })
        .sum()
}

#[test]
fn external_routes_clear_intervening_subnet_cards() {
    let input = include_str!("../../../fixtures/multi-container-plan.json");
    let from = "aws_security_group.app";
    let to = "aws_ecs_service.app";
    let subnet = "aws_subnet.a";
    let graph = semantic::transform(&plan::parse(input).unwrap()).0;
    let layout = Layout::new(&graph);
    let edge = graph
        .edges
        .iter()
        .position(|e| {
            graph.nodes[e.from].address == from
                && graph.nodes[e.to].address == to
                && e.kind == EdgeKind::Connection
        })
        .unwrap();
    let bounds = layout.bounds[graph
        .nodes
        .iter()
        .position(|n| n.address == subnet)
        .unwrap()];
    let bounds = bounds.container_mask();
    let path = &layout.paths[edge];
    assert!(path.len() >= 2);
    for pair in path.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        assert!(
            a.x.max(b.x) < bounds.origin.x
                || a.x.min(b.x) > bounds.right()
                || a.y.max(b.y) < bounds.origin.y
                || a.y.min(b.y) > bounds.origin.y + bounds.height,
            "{from} -> {to} touches {subnet}: {path:?}"
        );
    }
}

#[test]
fn gateway_occlusion_is_not_diluted_by_visible_route_length() {
    let bounds = Bounds {
        origin: Point { x: 10, y: 10 },
        width: 20,
        height: 20,
    };
    let path = |points: &[(usize, usize)]| {
        points
            .iter()
            .map(|&(x, y)| Point { x, y })
            .collect::<Vec<_>>()
    };
    let short = path(&[(0, 20), (40, 20)]);
    let long = path(&[(0, 20), (400, 20)]);
    assert_eq!(hidden_length(&short, &[bounds]), 20);
    assert_eq!(hidden_length(&long, &[bounds]), 20);
    assert_eq!(hidden_length(&short, &[bounds, bounds]), 20);
    assert_eq!(hidden_length(&path(&[(20, 40), (20, 0)]), &[bounds]), 20);
    assert_eq!(hidden_length(&path(&[(20, 20), (20, 40)]), &[bounds]), 10);
    let overlapping = Bounds {
        origin: Point { x: 20, y: 10 },
        ..bounds
    };
    assert_eq!(hidden_length(&long, &[bounds, overlapping]), 30);
    assert_eq!(hidden_length(&path(&[(0, 10), (40, 10)]), &[bounds]), 0);
    let clear = path(&[(0, 0), (40, 0)]);
    assert!(hidden_length(&short, &[bounds]) > hidden_length(&clear, &[bounds]));
}

fn border_aware_shape_fits(
    path: &[Point],
    obstacle_only: &[Point],
    protected: &[Point],
    scorer: &crate::layout::routing_shared::scoring::Scorer,
) -> bool {
    use crate::layout::routing_shared::spacing::Shape;
    let shape = Shape::measure(path);
    let necessary = Shape::measure(protected);
    let border_offsets = if scorer.border_metrics(obstacle_only).minimum_deficit > 0 {
        necessary
            .bends
            .saturating_sub(Shape::measure(obstacle_only).bends)
            / 2
    } else {
        0
    };
    shape.offsets <= border_offsets
        && scorer.safe_border_change(protected, path)
        && shape.s_jogs == 0
        && shape.reversals == necessary.reversals
        && shape.backtracking == necessary.backtracking
        && shape.bends <= necessary.bends
}

#[test]
fn border_aware_shape_guard_accepts_only_required_clearance_doglegs() {
    use crate::layout::routing_shared::{ports, refinement::terminal, scoring::Scorer};
    let path: Vec<_> = [
        (2171, 1333),
        (2171, 1259),
        (2638, 1259),
        (2638, 1251),
        (2660, 1251),
    ]
    .into_iter()
    .map(|(x, y)| Point { x, y })
    .collect();
    let frame = Bounds {
        origin: Point { x: 2200, y: 1200 },
        width: 400,
        height: 50,
    };
    let mut scorer = Scorer::default();
    scorer.set_borders(&[frame]);
    let obstacle_only =
        ports::connect(terminal(&path, 0), terminal(&path, 1), &[frame], None).unwrap();
    let protected = ports::connect(
        terminal(&path, 0),
        terminal(&path, 1),
        &[frame],
        Some(&scorer),
    )
    .unwrap();
    assert!(scorer.border_metrics(&obstacle_only).minimum_deficit > 0);
    assert_eq!(scorer.border_metrics(&protected).minimum_deficit, 0);
    assert!(border_aware_shape_fits(
        &path,
        &obstacle_only,
        &protected,
        &scorer
    ));
    assert!(!border_aware_shape_fits(
        &obstacle_only,
        &obstacle_only,
        &protected,
        &scorer
    ));
    assert!(!border_aware_shape_fits(
        &path,
        &obstacle_only,
        &obstacle_only,
        &Scorer::default()
    ));
    let extra: Vec<_> = [
        (2171, 1333),
        (2171, 1280),
        (2300, 1280),
        (2300, 1270),
        (2500, 1270),
        (2500, 1259),
        (2638, 1259),
        (2638, 1251),
        (2660, 1251),
    ]
    .into_iter()
    .map(|(x, y)| Point { x, y })
    .collect();
    assert!(!border_aware_shape_fits(
        &extra,
        &obstacle_only,
        &protected,
        &scorer
    ));
}

#[test]
#[ignore = "deferred regression: large-fixture per-edge quality and reordered layout"]
fn deferred_regression_large_fixture_limits_each_edges_bends_and_valid_route_stretch() {
    use crate::layout::metrics::measure_edge;
    use std::collections::BTreeMap;
    let raw = plan::parse(include_str!(
        "../../../../examples/terraform-large/plan.json"
    ))
    .unwrap();
    let mut graph = semantic::transform(&raw).0;
    let snapshot = |graph: &Graph| {
        let started = std::time::Instant::now();
        let layout = Layout::new(graph);
        let mut scene = crate::layout::diagnostics::Scene::default();
        scene.add_state(graph, &layout, None, 0, serde_json::Value::Null);
        let diagnostics = scene.finish(layout.width, layout.height);
        assert_eq!(diagnostics["limits"]["pair_metrics_complete"], true);
        assert_eq!(diagnostics["limits"]["findings_complete"], true);
        let parallel = crate::layout::routing_shared::spacing::measure(graph, &layout.paths);
        eprintln!(
            "parallel: {:?}; layout_ms={}",
            crate::layout::routing_shared::spacing::measure(graph, &layout.paths),
            started.elapsed().as_millis()
        );
        let distances: Vec<_> = affinity::groups(graph, &layout.containment.parents)
            .iter()
            .map(|group| {
                let mut centers: Vec<_> = group
                    .sources
                    .iter()
                    .map(|&node| layout.bounds[node].origin.y + layout.bounds[node].height / 2)
                    .collect();
                centers.sort_unstable();
                let median = (centers[(centers.len() - 1) / 2] + centers[centers.len() / 2]) / 2;
                (
                    graph.nodes[group.target].address.as_str(),
                    (layout.bounds[group.target].origin.y + layout.bounds[group.target].height / 2)
                        .abs_diff(median),
                )
            })
            .collect();
        eprintln!(
            "large: {:?}; canvas={}x{} area={}; affinity={distances:?}",
            measure(&layout.paths),
            layout.width,
            layout.height,
            layout.width * layout.height
        );
        assert_no_retraced_stubs(graph, &layout);
        let mut failures = Vec::new();
        if parallel.close_length > 4000 {
            failures.push(format!("parallel close length exceeds 4000: {parallel:?}"));
        }
        if layout.width > 4610 || layout.height > 2407 {
            failures.push(format!(
                "canvas exceeds 4610x2407: {}x{}",
                layout.width, layout.height
            ));
        }
        let mut result = BTreeMap::new();
        let mut shapes = BTreeMap::new();
        let clearance = crate::layout::routing_shared::spacing::border_metrics(graph, &layout);
        let mut clearances = BTreeMap::new();
        let mut border_total = 0;
        for (index, edge) in graph.edges.iter().enumerate() {
            let path = &layout.paths[index];
            if path.is_empty() {
                continue;
            }
            let reference = routing::shortest_valid_route(graph, &layout, index);
            let metrics = measure_edge(path, &reference);
            eprintln!(
                "shape {} -> {}: {:?}; shortest={}",
                graph.nodes[edge.from].address,
                graph.nodes[edge.to].address,
                crate::layout::routing_shared::spacing::Shape::measure(path),
                metrics.shortest_valid_length
            );
            let from = graph.nodes[edge.from].address.clone();
            let to = graph.nodes[edge.to].address.clone();
            clearances.insert(
                (
                    from.clone(),
                    to.clone(),
                    edge.kind,
                    edge.change.as_ref().map(|c| c.address.clone()),
                ),
                clearance[index],
            );
            if clearance[index].preferred_deficit > 0 {
                eprintln!("border clearance {from} -> {to}: {:?}", clearance[index]);
            }
            let shape = crate::layout::routing_shared::spacing::Shape::measure(path);
            assert_eq!(shape.s_jogs, 0, "{from} -> {to}: {shape:?}");
            if from.contains("aws_subnet.private_")
                && (to.contains("aws_route_table.private")
                    || to.contains("aws_vpc_endpoint.logs")
                    || to.contains("aws_ecs_service.app"))
            {
                use crate::layout::routing_shared::{
                    ports, refinement::terminal, scoring::Scorer, spacing,
                };
                let barriers = spacing::barriers(graph, &layout, index);
                let terminals = crate::layout::relationship_markers::terminals(
                    graph,
                    index,
                    crate::layout::relationship_markers::numbers(graph)[index],
                    [terminal(path, 0).side, terminal(path, 1).side],
                );
                let obstacle_only = ports::connect_with_clearances(
                    terminal(path, 0),
                    terminal(path, 1),
                    &barriers,
                    None,
                    terminals,
                )
                .unwrap();
                let mut scorer = Scorer::default();
                scorer.set_layout(graph, &layout);
                scorer.set_kind(edge.kind);
                scorer.set_soft(routing::soft_obstacles(&layout, edge));
                let protected = ports::connect_with_clearances(
                    terminal(path, 0),
                    terminal(path, 1),
                    &barriers,
                    Some(&scorer),
                    terminals,
                )
                .unwrap();
                let necessary = spacing::Shape::measure(&protected);
                assert!(
                    border_aware_shape_fits(path, &obstacle_only, &protected, &scorer),
                    "{from} -> {to}: {shape:?}; necessary={necessary:?}; actual={:?}; reference={:?}; path={path:?}; protected={protected:?}",
                    scorer.border_metrics(path),
                    scorer.border_metrics(&protected)
                );
            }
            shapes.insert(
                (
                    from.clone(),
                    to.clone(),
                    edge.kind,
                    edge.change.as_ref().map(|c| c.address.clone()),
                ),
                shape,
            );
            let hidden = layout.occluders(edge);
            let frames: Vec<_> = layout
                .bounds
                .iter()
                .enumerate()
                .filter(|(node, _)| {
                    !hidden
                        .iter()
                        .any(|&parent| layout.containment.is_ancestor(parent, *node))
                })
                .map(|(_, &b)| b)
                .collect();
            let border = crate::layout::metrics::border_overlap(path, &frames);
            assert_eq!(border, 0, "{from} -> {to}: border overlap={border}");
            border_total += border;
            if border > 0 {
                eprintln!("border {from} -> {to}: {border}");
            }
            if (from.contains("aws_subnet.private_") && to.contains("aws_ecs_service"))
                || (from.contains("aws_internet_gateway") && to.contains("aws_nat_gateway"))
            {
                let own = measure(&[path.clone()]);
                let mut crossings = 0;
                let mut overlap = 0;
                for (other_index, other) in layout.paths.iter().enumerate() {
                    if other_index != index {
                        let pair = measure(&[path.clone(), other.clone()]);
                        crossings += pair.crossing_count;
                        overlap += pair.overlap_distance;
                    }
                }
                eprintln!(
                    "route {from} -> {to}: length={} bends={} crossings={crossings} overlap={overlap} points={path:?}",
                    own.total_path_length, own.bend_count
                );
                if from.contains("aws_subnet.private_") {
                    assert!(own.total_path_length <= 600 && own.bend_count <= 3);
                    let identifies_edge = |value: &serde_json::Value| {
                        let identity: serde_json::Value =
                            serde_json::from_str(value.as_str().unwrap()).unwrap();
                        identity["source"]["id"] == graph.nodes[edge.from].entity.id.as_str()
                            && identity["target"]["id"] == graph.nodes[edge.to].entity.id.as_str()
                    };
                    for finding in diagnostics["findings"].as_array().unwrap() {
                        if finding["category"] == "independent_overlap" {
                            assert!(
                                !identifies_edge(&finding["edge"])
                                    && !identifies_edge(&finding["peer"]),
                                "visible overlap: {finding}"
                            );
                        }
                    }
                    let source = layout.bounds[edge.from];
                    assert!(
                        path.windows(2)
                            .all(|p| !crate::layout::routing_shared::crosses(p[0], p[1], source)),
                        "source re-entry: {path:?}"
                    );
                } else {
                    let occluders: Vec<_> = layout
                        .occluders(edge)
                        .into_iter()
                        .map(|node| layout.bounds[node])
                        .collect();
                    let hidden = hidden_length(path, &occluders);
                    let reference_hidden = hidden_length(&reference, &occluders);
                    eprintln!("gateway hidden length={hidden}");
                    assert!(
                        own.total_path_length <= metrics.shortest_valid_length + 128
                            && own.bend_count <= 3
                    );
                    assert!(
                        hidden <= reference_hidden,
                        "gateway adds occlusion: hidden={hidden}, shortest_hidden={reference_hidden}; path={path:?}; reference={reference:?}"
                    );
                    let foreign = graph
                        .nodes
                        .iter()
                        .position(|n| n.address == "module.network.aws_subnet.public_b")
                        .unwrap();
                    assert!(layout.occludes(foreign, edge));
                }
            }
            if let Some(failure) = metrics.violation(&from, &to, 14, 2, 128) {
                failures.push(failure);
            }
            result.insert(
                (
                    from,
                    to,
                    edge.kind,
                    edge.change.as_ref().map(|c| c.address.clone()),
                ),
                metrics,
            );
        }
        eprintln!("total border overlap={border_total}");
        eprintln!(
            "visible border clearance: minimum_quarter_px={:?}; close_length={}; minimum_deficit={}; preferred_deficit={}",
            clearance.iter().filter_map(|m| m.minimum).min(),
            clearance.iter().map(|m| m.close_length).sum::<usize>(),
            clearance.iter().map(|m| m.minimum_deficit).sum::<u128>(),
            clearance.iter().map(|m| m.preferred_deficit).sum::<u128>(),
        );
        eprintln!(
            "per-edge: count={}, max_bends={}, max_excess={}, max_stretch={:.3}, extreme_routes={}",
            result.len(),
            result.values().map(|m| m.bends).max().unwrap_or(0),
            result
                .values()
                .map(|m| m.excess_distance)
                .max()
                .unwrap_or(0),
            result
                .values()
                .map(|m| m.length as f64 / m.shortest_valid_length.max(1) as f64)
                .fold(0.0, f64::max),
            failures.len()
        );
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        (result, shapes, clearances)
    };
    let original = snapshot(&graph);
    graph.edges.reverse();
    assert_eq!(original, snapshot(&graph));
}

#[test]
fn container_port_stubs_are_not_immediately_retraced() {
    let raw = plan::parse(include_str!("../../../fixtures/spanning-dense-plan.json")).unwrap();
    let graph = semantic::transform(&raw).0;
    let layout = Layout::new(&graph);
    assert_no_retraced_stubs(&graph, &layout);
}

fn assert_no_retraced_stubs(graph: &Graph, layout: &Layout<'_>) {
    for (edge, path) in graph.edges.iter().zip(&layout.paths) {
        for points in path.windows(3) {
            let [a, b, c] = [points[0], points[1], points[2]];
            let reverses = (a.y == b.y
                && b.y == c.y
                && a.x.cmp(&b.x) != b.x.cmp(&c.x)
                && a.x != b.x
                && b.x != c.x)
                || (a.x == b.x
                    && b.x == c.x
                    && a.y.cmp(&b.y) != b.y.cmp(&c.y)
                    && a.y != b.y
                    && b.y != c.y);
            assert!(
                !reverses,
                "{} -> {} retraces {points:?}",
                graph.nodes[edge.from].address, graph.nodes[edge.to].address
            );
        }
    }
}

#[test]
fn symmetric_peers_keep_ports_and_routes_when_edges_are_reordered() {
    let mut graph = ranked_fixture();
    graph.nodes.truncate(4);
    for (node, module) in [(1, "a"), (2, "b")] {
        graph.nodes[node].address = format!("module.{module}.test.same");
        graph.nodes[node].module = format!("module.{module}");
    }
    graph.edges = (1..4)
        .map(|node| Edge {
            kind: EdgeKind::Containment,
            ..Edge::from((0, node))
        })
        .collect();
    graph.edges.extend([Edge::from((1, 3)), Edge::from((2, 3))]);
    let keys = ordering::structural_keys(&graph);
    assert_eq!(keys[1], keys[2]);
    let before = Layout::new(&graph);
    let mut reordered = graph.clone();
    reordered.edges.reverse();
    let after = Layout::new(&reordered);
    assert_eq!(before.bounds, after.bounds);
    assert_eq!(
        before.paths,
        after.paths.into_iter().rev().collect::<Vec<_>>()
    );

    for nested in [true, false] {
        let mut original = graph.clone();
        if !nested {
            original
                .edges
                .retain(|edge| edge.kind != EdgeKind::Containment);
        }
        let baseline = Layout::new(&original);
        let mut reordered = original.clone();
        reordered.nodes.swap(1, 2);
        let remap = |node| match node {
            1 => 2,
            2 => 1,
            other => other,
        };
        for edge in &mut reordered.edges {
            edge.from = remap(edge.from);
            edge.to = remap(edge.to);
        }
        reordered.edges.reverse();
        let result = Layout::new(&reordered);
        for node in 0..original.nodes.len() {
            assert_eq!(baseline.bounds[node], result.bounds[remap(node)]);
        }
        assert_eq!(
            baseline.paths,
            result.paths.into_iter().rev().collect::<Vec<_>>()
        );
    }
}

#[test]
fn coincident_crossings_do_not_justify_a_long_detour() {
    use crate::layout::routing_shared::scoring::Scorer;
    let start = Point { x: 100, y: 2000 };
    let end = Point { x: 500, y: 2000 };
    let obstacles = [
        Bounds {
            origin: Point { x: 200, y: 2440 },
            width: 100,
            height: 100,
        },
        Bounds {
            origin: Point { x: 600, y: 2040 },
            width: 100,
            height: 100,
        },
    ];
    let occupied = vec![Point { x: 350, y: 1600 }, Point { x: 350, y: 2400 }];
    let mut scorer = Scorer::default();
    for _ in 0..8 {
        scorer.insert(occupied.clone());
    }
    let direct = routing::path_between(start, end, &obstacles, None);
    let detour = routing::path_between(start, end, &obstacles, Some(&scorer));
    assert_eq!(measure(&[occupied.clone(), direct]).crossing_count, 1);
    assert_eq!(measure(&[occupied, detour]).crossing_count, 1);
}

#[test]
#[ignore = "deferred regression: large-fixture scored versus shortest routing"]
fn deferred_regression_congested_container_routes_improve_over_shortest_paths() {
    let raw = plan::parse(include_str!(
        "../../../../examples/terraform-large/plan.json"
    ))
    .unwrap();
    let architecture = semantic::transform(&raw).0;
    let graph = crate::view::spatial::project(&architecture).graph;
    let layout = Layout::new(&graph);
    let baseline =
        routing::route_with_quality(&graph, &layout, &ordering::structural_keys(&graph), false);
    let old = measure(&baseline);
    let scored =
        routing::route_with_quality(&graph, &layout, &ordering::structural_keys(&graph), true);
    let new = measure(&scored);
    eprintln!("shortest: {old:?}; scored: {new:?}");
    assert!(new.overlap_distance < old.overlap_distance / 3);
    let cost = |m: &crate::layout::metrics::LayoutMetrics| {
        m.overlap_distance * 8
            + m.crossing_count as u128 * crate::layout::routing_shared::scoring::CROSSING_COST
            + m.bend_count as u128 * 96
            + m.total_path_length
    };
    assert!(cost(&new) < cost(&old));
    for (edge, path) in graph.edges.iter().zip(&layout.paths) {
        let obstacles = routing::obstacles(&layout, edge);
        for pair in path.windows(2) {
            assert!(
                !obstacles
                    .iter()
                    .any(|&b| crate::layout::routing_shared::crosses(pair[0], pair[1], b))
            );
        }
    }
}

#[test]
fn crossings_do_not_force_clear_detours() {
    use crate::layout::routing_shared::scoring::Scorer;
    let start = Point { x: 100, y: 100 };
    let end = Point { x: 500, y: 100 };
    let obstacles = [
        Bounds {
            origin: Point { x: 200, y: 200 },
            width: 100,
            height: 100,
        },
        Bounds {
            origin: Point { x: 600, y: 140 },
            width: 100,
            height: 100,
        },
    ];
    let occupied = vec![Point { x: 350, y: 80 }, Point { x: 350, y: 150 }];
    let shortest = routing::path_between(start, end, &obstacles, None);
    let mut scorer = Scorer::default();
    scorer.insert(occupied.clone());
    let detour = routing::path_between(start, end, &obstacles, Some(&scorer));
    assert_eq!(measure(&[occupied.clone(), shortest]).crossing_count, 1);
    assert_eq!(measure(&[occupied, detour]).crossing_count, 1);
}

#[test]
fn completed_paths_compact_stubs_before_scoring_and_occupancy() {
    use crate::layout::routing_shared::scoring::Scorer;
    for (start, end, expected, split) in [
        (
            Point { x: 100, y: 100 },
            Point { x: 500, y: 220 },
            vec![
                Point { x: 100, y: 100 },
                Point { x: 516, y: 100 },
                Point { x: 516, y: 220 },
                Point { x: 500, y: 220 },
            ],
            Point { x: 116, y: 100 },
        ),
        (
            Point { x: 500, y: 100 },
            Point { x: 100, y: 220 },
            vec![
                Point { x: 500, y: 100 },
                Point { x: 516, y: 100 },
                Point { x: 516, y: 220 },
                Point { x: 100, y: 220 },
            ],
            Point { x: 116, y: 220 },
        ),
    ] {
        for quality in [false, true] {
            let mut scorer = Scorer::default();
            let path = routing::path_between(start, end, &[], quality.then_some(&scorer));
            assert_eq!(path, expected);
            assert_eq!(scorer.readability_cost(&path), 552 + 2 * 96);
            scorer.insert(path);
            let crossing = [
                Point {
                    x: split.x,
                    y: split.y - 10,
                },
                Point {
                    x: split.x,
                    y: split.y + 10,
                },
            ];
            assert_eq!(
                scorer.readability_cost(&crossing),
                20 + crate::layout::routing_shared::scoring::CROSSING_COST
            );
        }
    }
}

#[test]
fn stub_junction_crossings_preserve_short_routes() {
    use crate::layout::routing_shared::scoring::Scorer;
    for (start, end, junction) in [
        (
            Point { x: 100, y: 100 },
            Point { x: 500, y: 220 },
            Point { x: 116, y: 100 },
        ),
        (
            Point { x: 500, y: 100 },
            Point { x: 100, y: 220 },
            Point { x: 116, y: 220 },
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
        let direct = routing::path_between(start, end, &obstacles, Some(&Scorer::default()));
        let detour = routing::path_between(start, end, &obstacles, Some(&scorer));
        assert!(
            scorer.readability_cost(&detour) <= scorer.readability_cost(&direct),
            "start={start:?} direct={direct:?} detour={detour:?}"
        );
        assert!(
            scorer.readability_cost(&detour) - Scorer::default().readability_cost(&detour) < 512
        );
    }
}
