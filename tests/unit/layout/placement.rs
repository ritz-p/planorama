use super::*;
use crate::model::{Action, Node};

#[test]
fn numbered_cycles_reserve_both_terminal_clearances_between_flat_rows() {
    use crate::layout::{Layout, relationship_markers};
    use crate::model::{Directionality, Edge, ResourceRole};
    for direction in [Directionality::Directed, Directionality::Undirected] {
        let mut graph = crate::semantic::transform(
            &crate::plan::parse(include_str!("../../fixtures/association-plan.json")).unwrap(),
        )
        .0;
        for node in &mut graph.nodes {
            node.role = ResourceRole::Node;
        }
        graph.edges[0].change.as_mut().unwrap().directionality = direction;
        for relationship in &mut graph.relationships {
            for provenance in &mut relationship.provenance {
                if let crate::model::RelationshipProvenance::Resource { change, .. } = provenance {
                    change.directionality = direction;
                }
            }
        }
        let (from, to) = graph.edges[0].endpoints();
        graph.edges.push(Edge::from((to, from)));
        let ranks = crate::layout::rank::compute(&graph);
        assert_eq!(ranks[from], ranks[to]);
        let clearance = relationship_markers::clearance(&graph);
        let required = clearance
            + if direction == Directionality::Undirected {
                clearance
            } else {
                16
            };
        for height in [super::super::NODE_HEIGHT, 180] {
            let placed =
                place_with_heights(&graph, &mut ranks.clone(), &vec![height; graph.nodes.len()]);
            assert_eq!(placed.positions[from].x, placed.positions[to].x);
            assert!(placed.positions[from].y.abs_diff(placed.positions[to].y) >= height + required);
        }
        let layout = Layout::new(&graph);
        let path = &layout.paths[0];
        let source = layout.bounds[from];
        let target = layout.bounds[to];
        let (start_y, end_y) = if source.origin.y < target.origin.y {
            (source.origin.y + source.height, target.origin.y)
        } else {
            (source.origin.y, target.origin.y + target.height)
        };
        assert_eq!(path[0].y, start_y);
        assert_eq!(path.last().unwrap().y, end_y);
    }
}

#[test]
fn long_edges_order_through_three_ranks_deterministically() {
    let graph = Graph {
        coverage: Default::default(),
        relationships: Vec::new(),
        components: Vec::new(),
        checks: Vec::new(),
        status: Default::default(),
        nodes: (0..4)
            .map(|i| Node {
                member_owner: None,
                service_name: None,
                routes: Default::default(),
                placement: Default::default(),
                references: Vec::new(),
                entity: crate::model::ArchitectureEntity::terraform(
                    crate::model::TerraformEntityId {
                        address: format!("test.n{i}"),
                        deposed_key: None,
                    },
                ),
                deposed_key: None,
                previous_address: None,
                metadata: Default::default(),
                address: format!("test.n{i}"),
                resource_type: "test".into(),
                provider: crate::model::ProviderIdentity::inferred("test"),
                provider_configuration: None,
                module: "root".into(),
                action: Action::Create,
                mode: crate::model::EntityMode::Managed,
                role: crate::model::ResourceRole::Unknown,
            })
            .collect(),
        edges: vec![(0, 3), (1, 2)]
            .into_iter()
            .map(crate::model::Edge::from)
            .collect(),
    };
    let ranks = [0, 0, 3, 3];
    let placement = place(&graph, &ranks);
    assert_eq!(placement.positions.len(), 4);
    assert_eq!(
        placement.positions[0].y < placement.positions[1].y,
        placement.positions[3].y < placement.positions[2].y
    );
    for _ in 0..10 {
        assert_eq!(placement.positions, place(&graph, &ranks).positions);
    }
    assert_eq!(placement.positions[2].x, 60 + 3 * COLUMN_STEP);

    let mut symmetric = graph.clone();
    symmetric
        .edges
        .extend([(0, 2), (1, 3)].into_iter().map(crate::model::Edge::from));
    let placement = place(&symmetric, &ranks);
    let mut reordered = symmetric.clone();
    reordered.edges.reverse();
    assert_eq!(
        placement.positions,
        place(&reordered, &ranks).positions,
        "reversing long edges changed tied barycentric row order"
    );
    reordered.edges.rotate_left(1);
    assert_eq!(
        placement.positions,
        place(&reordered, &ranks).positions,
        "rotating long edges changed tied barycentric row order"
    );
}

fn isolated_buckets(count: usize) -> Graph {
    let rows: Vec<_> = (0..count)
        .map(|i| {
            serde_json::json!({
                "address": format!("aws_s3_bucket.n{i:03}"),
                "type": "aws_s3_bucket",
                "name": format!("n{i:03}"),
                "mode": "managed",
                "change": {"actions":["create"], "after":{}}
            })
        })
        .collect();
    let plan = serde_json::json!({"format_version":"1.2","resource_changes":rows});
    crate::semantic::transform(&crate::plan::parse(&plan.to_string()).unwrap()).0
}

#[test]
fn isolated_cards_wrap_in_reading_order_and_keep_positions_on_append() {
    use crate::layout::Layout;
    let six = isolated_buckets(6);
    let small = Layout::new(&six);
    assert_eq!(small.bounds[0].origin.x, small.bounds[1].origin.x);
    let ten = isolated_buckets(10);
    let medium = Layout::new(&ten);
    assert!(medium.bounds[0].right() <= medium.bounds[1].origin.x);
    assert_eq!(medium.bounds[0].origin.y, medium.bounds[1].origin.y);
    let graph = isolated_buckets(100);
    let layout = Layout::new(&graph);
    assert_eq!(layout.bounds.len(), 100);
    assert!(layout.width.max(layout.height) < 14_336);
    assert!(layout.bounds.windows(2).all(|pair| {
        let (a, b) = (pair[0], pair[1]);
        a.origin.y + a.height <= b.origin.y || (a.origin.y == b.origin.y && a.right() <= b.origin.x)
    }));
    let more = isolated_buckets(101);
    let extended = Layout::new(&more);
    assert_eq!(layout.bounds, extended.bounds[..100]);
}

#[test]
fn mixed_isolates_preserve_the_original_columns_and_module_bands() {
    use crate::layout::Layout;
    let mut graph = isolated_buckets(42);
    graph.edges.push(crate::model::Edge::from((0, 1)));
    for node in &mut graph.nodes[22..] {
        node.module = "module.other".into();
    }
    let layout = Layout::new(&graph);
    assert_eq!(layout.paths.len(), 1);
    assert!(!layout.paths[0].is_empty());
    assert_eq!(layout.bands.len(), 2);
    let first_column = layout.bounds[0].origin.x;
    assert!(layout.bounds[1].origin.x > first_column);
    assert!(
        layout.bounds[2..]
            .iter()
            .all(|b| b.origin.x == first_column)
    );
    for (band, cards) in layout
        .bands
        .iter()
        .zip([&layout.bounds[..22], &layout.bounds[22..]])
    {
        assert!(
            cards
                .iter()
                .all(|b| b.origin.y >= band.top && b.origin.y + b.height <= band.top + band.height)
        );
    }
}

#[test]
fn append_and_removal_preserve_positions_across_the_seven_to_eight_column_boundary() {
    use crate::layout::Layout;
    let small = isolated_buckets(99);
    let large = isolated_buckets(100);
    let before = Layout::new(&small);
    let after = Layout::new(&large);
    assert_eq!(before.bounds, after.bounds[..99]);
    assert_eq!(before.width, after.width);
    assert_eq!(before.height, after.height);
    assert_eq!(Layout::new(&small).bounds, after.bounds[..99]);
    let mut removed = isolated_buckets(100);
    removed.nodes.pop();
    assert_eq!(Layout::new(&removed).bounds, before.bounds);
}
