use super::*;

#[test]
fn plan_status_preserves_all_boolean_combinations_and_unknowns() {
    for applyable in [None, Some(false), Some(true)] {
        for complete in [None, Some(false), Some(true)] {
            for errored in [None, Some(false), Some(true)] {
                let mut input = serde_json::json!({"format_version":"1.2","resource_changes":[]});
                for (name, value) in [
                    ("applyable", applyable),
                    ("complete", complete),
                    ("errored", errored),
                ] {
                    if let Some(value) = value {
                        input[name] = value.into();
                    }
                }
                let graph = parse(&input.to_string()).unwrap();
                assert_eq!(
                    graph.status,
                    PlanStatus {
                        applyable,
                        complete,
                        errored
                    }
                );
            }
        }
    }
    let graph = parse(r#"{"format_version":"1.2","resource_changes":[],"applyable":"false","complete":0,"errored":null}"#).unwrap();
    assert_eq!(graph.status, PlanStatus::default());
}

#[test]
fn moves_preserve_provenance_without_aliasing_previous_addresses() {
    for (current, previous) in [
        ("terraform_data.current", "terraform_data.old"),
        (
            "module.new.terraform_data.current",
            "module.old.terraform_data.old",
        ),
        (
            "module.new[\"a\"].terraform_data.current[0]",
            "module.old.terraform_data.old[\"b\"]",
        ),
    ] {
        let input = serde_json::json!({"format_version":"1.2", "resource_changes":[
            {"address":current,"previous_address":previous,"type":"terraform_data","change":{"actions":["no-op"]}},
            {"address":"terraform_data.consumer","type":"terraform_data"}
        ],"configuration":{"root_module":{"resources":[{"address":"terraform_data.consumer","expressions":{
            "current":{"references":[format!("{current}.output")]},
            "previous":{"references":[format!("{previous}.output")]}
        }}]}}});
        let raw = parse(&input.to_string()).unwrap();
        let node = raw.nodes.iter().find(|n| n.address == current).unwrap();
        assert_eq!(node.previous_address.as_deref(), Some(previous));
        assert_eq!(node.action, Action::Unchanged);
        assert_eq!(node.address, current);
        assert!(
            raw.nodes
                .iter()
                .find(|n| n.address == "terraform_data.consumer")
                .unwrap()
                .previous_address
                .is_none()
        );
        let old = raw
            .attributes
            .iter()
            .find(|r| r.attribute == "previous")
            .unwrap();
        assert!(!old.complete);
        assert!(old.sources.is_empty());
        let current_ref = raw
            .attributes
            .iter()
            .find(|r| r.attribute == "current")
            .unwrap();
        assert!(current_ref.complete);
        assert_eq!(current_ref.sources.len(), 1);
        let graph = crate::semantic::transform(&raw);
        assert_eq!(
            graph
                .nodes
                .iter()
                .find(|n| n.address == current)
                .unwrap()
                .previous_address
                .as_deref(),
            Some(previous)
        );
    }
}

#[test]
fn deposed_objects_coexist_and_current_configuration_only_targets_current_objects() {
    let mut input: Value =
        serde_json::from_str(include_str!("../fixtures/deposed-plan.json")).unwrap();
    let graph = parse(&input.to_string()).unwrap();
    assert_eq!(graph.nodes.len(), 4);
    assert_eq!(
        graph
            .nodes
            .iter()
            .filter(|n| n.address == "terraform_data.source")
            .count(),
        3
    );
    assert_eq!(
        graph
            .nodes
            .iter()
            .filter(|n| n.action == Action::Delete)
            .count(),
        2
    );
    assert_eq!(graph.edges.len(), 1);
    assert!(graph.nodes[graph.edges[0].from].deposed_key.is_none());
    assert!(graph.nodes[graph.edges[0].to].deposed_key.is_none());
    input["resource_changes"].as_array_mut().unwrap().reverse();
    assert_eq!(graph, parse(&input.to_string()).unwrap());
    input["resource_changes"]
        .as_array_mut()
        .unwrap()
        .retain(|c| c["change"]["actions"][0] != "create");
    let only_old = parse(&input.to_string()).unwrap();
    assert_eq!(only_old.nodes.len(), 3);
    assert!(only_old.edges.is_empty());
}

#[test]
fn planned_current_and_deposed_changes_keep_independent_provider_metadata() {
    let mut input = serde_json::json!({"format_version":"1.2",
    "planned_values":{"root_module":{"resources":[{"address":"aws_instance.app","type":"aws_instance","provider_name":"registry.terraform.io/hashicorp/aws"}]}},
    "resource_changes":[
        {"address":"aws_instance.app","type":"aws_instance","provider_name":"registry.terraform.io/custom/aws","change":{"actions":["create"]}},
        {"address":"aws_instance.app","type":"aws_instance","deposed":"old","change":{"actions":["delete"]}}
    ]});
    let graph = parse(&input.to_string()).unwrap();
    assert_eq!(graph.nodes.len(), 2);
    assert!(!graph.nodes[0].provider.is_aws());
    assert!(graph.nodes[1].provider.is_aws());
    input["resource_changes"].as_array_mut().unwrap().reverse();
    assert_eq!(graph, parse(&input.to_string()).unwrap());
}

#[path = "plan/locals.rs"]
mod locals;

#[path = "plan/instances.rs"]
mod instances;

#[test]
fn parsed_edges_are_ordered_dependencies() {
    let graph = parse(include_str!("../../tests/fixtures/terraform-plan.json")).unwrap();
    assert_eq!(graph.edges.len(), 28);
    assert!(graph.edges.iter().all(|edge| edge.from != edge.to));
    assert!(graph.edges.windows(2).all(|pair| pair[0] < pair[1]));
    assert_eq!(
        graph.edges,
        parse(include_str!("../../tests/fixtures/terraform-plan.json"))
            .unwrap()
            .edges
    );
}

#[test]
fn classification_uses_types_independently_of_entity_mode_and_input_source() {
    use crate::model::ResourceRole;
    let graph = parse(r#"{
        "format_version":"1.2",
        "planned_values":{"root_module":{"resources":[
            {"address":"aws_vpc.main","type":"aws_vpc","mode":"managed"},
            {"address":"data.aws_vpc.shared","type":"aws_vpc","mode":"data"},
            {"address":"custom_unknown.item","type":"custom_unknown"}
        ]}},
        "resource_changes":[{"address":"aws_instance.app","type":"aws_instance","change":{"actions":["create"]}}],
        "prior_state":{"values":{"root_module":{"resources":[
            {"address":"data.aws_security_group.shared","type":"aws_security_group","mode":"data"}
        ]}}},
        "configuration":{"root_module":{"resources":[{"address":"data.aws_security_group.shared"}]}}
    }"#).unwrap();
    let graph = crate::semantic::base_graph(&graph);
    assert_eq!(graph.nodes.len(), 5);
    for node in &graph.nodes {
        let expected = match node.address.as_str() {
            "aws_vpc.main" => (EntityMode::Managed, ResourceRole::Container),
            "data.aws_vpc.shared" => (EntityMode::Data, ResourceRole::Container),
            "aws_instance.app" => (EntityMode::Managed, ResourceRole::Node),
            "data.aws_security_group.shared" => (EntityMode::Data, ResourceRole::Policy),
            _ => (EntityMode::Managed, ResourceRole::Unknown),
        };
        assert_eq!((node.mode, node.role), expected);
    }
    assert!(
        crate::svg::render(&graph, &crate::layout::Layout::new(&graph))
            .contains("custom_unknown.item")
    );
}

#[test]
fn modes_are_preserved_from_values_changes_and_recovered_prior_state() {
    let graph = parse(r#"{
        "format_version":"1.2",
        "planned_values":{"root_module":{"resources":[
            {"address":"aws_vpc.main","type":"aws_vpc","mode":"managed"},
            {"address":"data.aws_vpc.shared","type":"aws_vpc","mode":"data"}
        ]}},
        "resource_changes":[{"address":"data.aws_ami.latest","type":"aws_ami","mode":"data","change":{"actions":["read"]}}],
        "prior_state":{"values":{"root_module":{"resources":[
            {"address":"data.custom_item.prior","type":"custom_item","mode":"data"}
        ]}}},
        "configuration":{"root_module":{"resources":[{"address":"data.custom_item.prior"}]}}
    }"#).unwrap();
    assert_eq!(graph.nodes.len(), 4);
    for node in &graph.nodes {
        let expected = match node.address.as_str() {
            "aws_vpc.main" => EntityMode::Managed,
            _ => EntityMode::Data,
        };
        assert_eq!(node.mode, expected);
    }
    let graph = crate::semantic::base_graph(&graph);
    let prior = graph
        .nodes
        .iter()
        .find(|node| node.address == "data.custom_item.prior")
        .unwrap();
    assert_eq!(prior.role, crate::model::ResourceRole::Unknown);
    let svg = crate::svg::render(&graph, &crate::layout::Layout::new(&graph));
    assert!(svg.contains("data.custom_item.prior"));
}
#[test]
fn real_terraform_plan_preserves_module_dependencies() {
    let graph = parse(include_str!("../../tests/fixtures/terraform-plan.json")).unwrap();
    assert_eq!(graph.nodes.len(), 16);
    assert_eq!(
        graph
            .nodes
            .iter()
            .filter(|node| node.action == Action::Create)
            .count(),
        14
    );
    let edges: BTreeSet<_> = graph
        .edges
        .iter()
        .map(|edge| {
            let (a, b) = edge.endpoints();
            (
                graph.nodes[a].address.as_str(),
                graph.nodes[b].address.as_str(),
            )
        })
        .collect();
    assert!(edges.contains(&("terraform_data.independent", "terraform_data.explicit")));
    for node in &graph.nodes {
        if node.address.starts_with("module.") {
            assert!(edges.contains(&("terraform_data.network", node.address.as_str())));
            assert!(edges.contains(&("terraform_data.ready", node.address.as_str())));
        }
        if node.address.starts_with("module.service[") {
            assert!(edges.contains(&(node.address.as_str(), "terraform_data.consumer")));
        }
    }
    assert!(edges.contains(&(
        "module.service[\"api\"].terraform_data.worker[0]",
        "module.service[\"api\"].module.nested.terraform_data.leaf",
    )));
    assert_eq!(edges.len(), 28);
    for scope in ["api", "web"] {
        let leaf = format!("module.service[\"{scope}\"].module.nested.terraform_data.leaf");
        let workers: Vec<_> = edges
            .iter()
            .filter(|(source, target)| *target == leaf && source.contains("terraform_data.worker"))
            .map(|(source, _)| *source)
            .collect();
        assert_eq!(
            workers,
            [format!(
                "module.service[\"{scope}\"].terraform_data.worker[0]"
            )]
        );
    }
}

#[test]
fn real_data_sources_preserve_read_status_and_both_edge_directions() {
    let json = include_str!("../../tests/fixtures/terraform-plan.json");
    let plan: Value = serde_json::from_str(json).unwrap();
    assert!(
        !plan["resource_changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|change| { change["address"] == "data.terraform_remote_state.existing" })
    );
    let graph = parse(json).unwrap();
    let index = |address: &str| {
        graph
            .nodes
            .iter()
            .position(|node| node.address == address)
            .unwrap()
    };
    let existing = index("data.terraform_remote_state.existing");
    let deferred = index("data.terraform_remote_state.after_ready");
    let ready = index("terraform_data.ready");
    let consumer = index("terraform_data.from_state");
    assert_eq!(graph.nodes[existing].action, Action::Unchanged);
    assert_eq!(graph.nodes[deferred].action, Action::Read);
    assert!(
        graph
            .edges
            .contains(&crate::model::TerraformReference::from((ready, deferred)))
    );
    assert!(
        graph
            .edges
            .contains(&crate::model::TerraformReference::from((
                existing, consumer
            )))
    );
    assert!(
        graph
            .edges
            .contains(&crate::model::TerraformReference::from((
                deferred, consumer
            )))
    );
}

#[test]
fn prior_state_recovery_keeps_only_configured_data_and_preserves_actions() {
    let graph = parse(r#"{
      "format_version":"1.2",
      "resource_changes":[{"address":"data.test.deferred","type":"test","change":{"actions":["read"]}}],
      "prior_state":{"values":{"root_module":{
        "resources":[
          {"address":"data.test.removed","type":"test","mode":"data"},
          {"address":"data.test.deferred","type":"test","mode":"data"},
          {"address":"test.managed","type":"test","mode":"managed"}
        ],
        "child_modules":[{"address":"module.child","resources":[
          {"address":"module.child.data.test.active[0]","type":"test","mode":"data"}
        ]}]
      }}},
      "configuration":{"root_module":{
        "resources":[{"address":"data.test.deferred"},{"address":"test.managed"}],
        "module_calls":{"child":{"module":{"resources":[{"address":"data.test.active"}]}}}
      }}
    }"#).unwrap();
    assert_eq!(graph.nodes.len(), 2);
    assert_eq!(graph.nodes[0].address, "data.test.deferred");
    assert_eq!(graph.nodes[0].action, Action::Read);
    assert_eq!(graph.nodes[1].address, "module.child.data.test.active[0]");
    assert_eq!(graph.nodes[1].action, Action::Unchanged);
}

#[test]
fn example_covers_changes_and_module_input_edges() {
    let graph = parse(include_str!("../../examples/plan.json")).unwrap();
    assert_eq!(graph.nodes.len(), 6);
    assert_eq!(graph.edges.len(), 5);
    let ami = graph
        .nodes
        .iter()
        .position(|node| node.address == "data.aws_ami.latest")
        .unwrap();
    assert_eq!(graph.nodes[ami].action, Action::Unchanged);
    for (index, node) in graph.nodes.iter().enumerate() {
        if node.resource_type == "aws_instance" {
            assert!(
                graph
                    .edges
                    .contains(&crate::model::TerraformReference::from((ami, index)))
            );
        }
    }
    let subnet = graph
        .nodes
        .iter()
        .position(|n| n.resource_type == "aws_subnet")
        .unwrap();
    let vpc = graph
        .nodes
        .iter()
        .position(|n| n.resource_type == "aws_vpc")
        .unwrap();
    assert!(
        graph
            .edges
            .contains(&crate::model::TerraformReference::from((vpc, subnet)))
    );
    assert_eq!(
        graph
            .nodes
            .iter()
            .filter(|n| n.action == Action::Replace)
            .count(),
        1
    );
    assert_eq!(
        graph
            .nodes
            .iter()
            .filter(|n| n.action == Action::Delete)
            .count(),
        1
    );
}
#[test]
fn rejects_invalid_input_and_future_major_versions() {
    assert!(parse("not json").is_err());
    assert!(parse(r#"{"format_version":"2.0","resource_changes":[]}"#).is_err());
    assert!(parse(r#"{"format_version":"1.0","values":{}}"#).is_err());
    assert!(
        parse(r#"{"format_version":"1.0","resource_changes":[]}"#)
            .unwrap()
            .nodes
            .is_empty()
    );
    assert!(
        parse(
            r#"{"format_version":"1.999","future_field":{"unknown":true},"resource_changes":[]}"#
        )
        .unwrap()
        .nodes
        .is_empty()
    );
    assert_eq!(
        parse(r#"{"format_version":"1.999","resource_changes":[{"address":"terraform_data.future","type":"terraform_data","change":{"actions":["future-action"]}}]}"#)
            .unwrap()
            .nodes[0]
            .action,
        Action::Other
    );
}
#[test]
fn module_output_resolves_to_resource() {
    let graph = parse(r#"{
      "format_version":"1.0",
      "resource_changes":[
        {"address":"module.network.aws_vpc.main","change":{"actions":["create"]}},
        {"address":"aws_subnet.main","change":{"actions":["create"]}}
      ],
      "configuration":{"root_module":{
        "resources":[{"address":"aws_subnet.main","expressions":{"vpc_id":{"references":["module.network.id"]}}}],
        "module_calls":{"network":{"module":{
          "resources":[{"address":"aws_vpc.main"}],
          "outputs":{"id":{"expression":{"references":["aws_vpc.main.id"]}}}
        }}}
      }}
    }"#).unwrap();
    assert_eq!(
        graph.edges,
        vec![crate::model::TerraformReference::from((1, 0))]
    );
}

#[test]
fn provider_identity_prefers_explicit_metadata_and_configuration_bindings() {
    use crate::model::ProviderIdentity;
    let raw = parse(r#"{
        "format_version":"1.2",
        "planned_values":{"root_module":{"resources":[{"address":"aws_vpc.prior","type":"aws_vpc","provider_name":"example.com/acme/custom"}]}},
        "resource_changes":[
            {"address":"aws_vpc.explicit","type":"aws_vpc","provider_name":"hashicorp/aws"},
            {"address":"aws_vpc.foreign","type":"aws_vpc","provider_name":"registry.terraform.io/acme/custom"},
            {"address":"aws_vpc.fallback","type":"aws_vpc"},
            {"address":"aws_vpc.prior","type":"aws_vpc"},
            {"address":"module.net[0].aws_vpc.bound","type":"aws_vpc"},
            {"address":"other_item.unknown","type":"other_item"}
        ],
        "configuration":{
            "provider_config":{"aws.other":{"full_name":"registry.terraform.io/hashicorp/google"}},
            "root_module":{"module_calls":{"net":{"module":{"resources":[{"address":"aws_vpc.bound","provider_config_key":"aws.other"}]}}}}
        }
    }"#).unwrap();
    let node = |address: &str| {
        raw.nodes
            .iter()
            .find(|node| node.address == address)
            .unwrap()
    };
    assert_eq!(
        node("aws_vpc.explicit").provider.source(),
        Some("registry.terraform.io/hashicorp/aws")
    );
    assert!(node("aws_vpc.explicit").provider.is_explicit());
    assert_eq!(
        node("aws_vpc.fallback").provider,
        ProviderIdentity::InferredAws
    );
    assert_eq!(
        node("other_item.unknown").provider,
        ProviderIdentity::Unknown
    );
    for address in [
        "aws_vpc.foreign",
        "aws_vpc.prior",
        "module.net[0].aws_vpc.bound",
    ] {
        assert_eq!(
            crate::classification::classify(&node(address).provider, &node(address).resource_type),
            crate::model::ResourceRole::Unknown
        );
        assert!(!node(address).provider.is_aws());
    }
    assert_eq!(
        node("module.net[0].aws_vpc.bound").provider.source(),
        Some("registry.terraform.io/hashicorp/google")
    );
}

#[test]
fn captured_aws_entities_keep_explicit_provider_identity() {
    let raw = parse(include_str!("../fixtures/aws-captured/plan.json")).unwrap();
    assert_eq!(raw.nodes.len(), 8);
    assert!(
        raw.nodes
            .iter()
            .all(|node| node.provider.is_explicit() && node.provider.is_aws())
    );
}

#[test]
fn foreign_aws_lookalikes_do_not_gain_aws_semantics_or_icons() {
    let raw = parse(r#"{"format_version":"1.2","resource_changes":[
        {"address":"data.aws_region.custom","mode":"data","type":"aws_region","provider_name":"acme/custom"},
        {"address":"aws_vpc.custom","type":"aws_vpc","provider_name":"acme/custom"},
        {"address":"aws_subnet.custom","type":"aws_subnet","provider_name":"acme/custom"}
    ],"configuration":{"root_module":{"resources":[{"address":"aws_subnet.custom","expressions":{"vpc_id":{"references":["aws_vpc.custom.id"]}}}]}}}"#).unwrap();
    let graph = crate::semantic::transform(&raw);
    assert_eq!(graph.nodes.len(), 3);
    assert!(graph.edges.iter().all(|edge| edge.from != edge.to));
    let svg = crate::svg::render(&graph, &crate::layout::Layout::new(&graph));
    assert!(!svg.contains("planorama-icon-aws"));
}

#[test]
fn module_outputs_named_count_and_each_resolve_before_metadata() {
    use serde_json::json;
    for (output, field) in [("count", "index"), ("each", "value")] {
        let input = json!({"format_version":"1.2","resource_changes":[
            {"address":"module.worker[0].aws_vpc.main","type":"aws_vpc"},
            {"address":"aws_subnet.child","type":"aws_subnet"}
        ],"configuration":{"root_module":{
            "resources":[{"address":"aws_subnet.child","expressions":{"vpc_id":{"references":[format!("module.worker[0].{output}.{field}")]}}}],
            "module_calls":{"worker":{"module":{
                "resources":[{"address":"aws_vpc.main"}],
                "outputs":{output:{"expression":{"references":["aws_vpc.main.id"]}}}
            }}}
        }}});
        let raw = parse(&input.to_string()).unwrap();
        let parent = raw
            .nodes
            .iter()
            .position(|n| n.address == "module.worker[0].aws_vpc.main")
            .unwrap();
        let child = raw
            .nodes
            .iter()
            .position(|n| n.address == "aws_subnet.child")
            .unwrap();
        assert!(
            raw.edges
                .iter()
                .any(|edge| edge.from == parent && edge.to == child)
        );
        let reference = raw
            .attributes
            .iter()
            .find(|r| r.target == child && r.attribute == "vpc_id")
            .unwrap();
        assert_eq!(reference.sources, vec![parent]);
        assert!(reference.complete);
        assert!(reference.issues.is_empty(), "{:?}", reference.issues);
        assert!(crate::semantic::diagnostics::collect(&raw).is_empty());
    }
}

#[test]
fn scoped_iteration_metadata_does_not_resolve_through_same_named_outputs() {
    use serde_json::json;
    for (name, field) in [
        ("count", "index"),
        ("each", "key"),
        ("each", "value.subnet_id"),
    ] {
        for constant in [false, true] {
            let output = if constant {
                json!({"constant_value":{"index":1,"key":"safe"}})
            } else {
                json!({"references":["test.source.id"]})
            };
            let input = json!({"format_version":"1.2","resource_changes":[
                {"address":"module.worker[0].test.source","type":"test"},
                {"address":"module.worker[0].test.child","type":"test"},
                {"address":"test.caller","type":"test"}
            ],"configuration":{"root_module":{
                "resources":[{"address":"test.caller","expressions":{"input":{"references":[format!("module.worker[0].{name}.{field}")]}}}],
                "module_calls":{"worker":{"module":{
                    "resources":[{"address":"test.source"},{"address":"test.child","expressions":{"input":{"references":[format!("{name}.{field}")]}}}],
                    "outputs":{name:{"expression":output}}
                }}}
            }}}).to_string();
            let raw = parse(&input).unwrap();
            let child = raw
                .nodes
                .iter()
                .position(|node| node.address.ends_with("test.child"))
                .unwrap();
            let caller = raw
                .nodes
                .iter()
                .position(|node| node.address == "test.caller")
                .unwrap();
            let child_ref = raw.attributes.iter().find(|r| r.target == child).unwrap();
            assert!(child_ref.sources.is_empty());
            assert!(!child_ref.complete);
            assert_eq!(
                child_ref.issues,
                std::collections::BTreeSet::from([
                    crate::model::DiagnosticReason::DynamicInstanceSelection
                ])
            );
            assert!(!raw.edges.iter().any(|edge| edge.to == child));
            let caller_ref = raw.attributes.iter().find(|r| r.target == caller).unwrap();
            assert!(
                !caller_ref
                    .issues
                    .contains(&crate::model::DiagnosticReason::DynamicInstanceSelection)
            );
            assert_eq!(caller_ref.complete, !constant);
            assert_eq!(caller_ref.sources.len(), usize::from(!constant));
        }
    }
}

#[test]
fn caller_module_outputs_override_colliding_private_resource_addresses() {
    use serde_json::json;
    for constant in [false, true] {
        let output = if constant {
            json!({"constant_value":{"main":"TOP_SECRET"}})
        } else {
            json!({"references":["aws_vpc.actual.id"]})
        };
        let input = json!({"format_version":"1.2","resource_changes":[
            {"address":"module.worker[0].aws_vpc.main","type":"aws_vpc"},
            {"address":"module.worker[0].aws_vpc.actual","type":"aws_vpc"},
            {"address":"module.worker[0].aws_subnet.internal","type":"aws_subnet"},
            {"address":"aws_subnet.caller","type":"aws_subnet"}
        ],"configuration":{"root_module":{
            "resources":[{"address":"aws_subnet.caller","expressions":{"vpc_id":{"references":["module.worker[0].aws_vpc.main"]}}}],
            "module_calls":{"worker":{"module":{
                "resources":[{"address":"aws_vpc.main"},{"address":"aws_vpc.actual"},{"address":"aws_subnet.internal","expressions":{"vpc_id":{"references":["aws_vpc.main.id"]}}}],
                "outputs":{"aws_vpc":{"expression":output}}
            }}}
        }}}).to_string();
        let raw = parse(&input).unwrap();
        let index = |address: &str| raw.nodes.iter().position(|n| n.address == address).unwrap();
        let caller = index("aws_subnet.caller");
        let private = index("module.worker[0].aws_vpc.main");
        let actual = index("module.worker[0].aws_vpc.actual");
        let internal = index("module.worker[0].aws_subnet.internal");
        assert!(
            raw.edges
                .iter()
                .any(|e| e.from == private && e.to == internal)
        );
        assert!(
            !raw.edges
                .iter()
                .any(|e| e.from == private && e.to == caller)
        );
        let reference = raw.attributes.iter().find(|r| r.target == caller).unwrap();
        assert_eq!(
            reference.sources,
            if constant { vec![] } else { vec![actual] }
        );
        assert_eq!(reference.complete, !constant);
        let diagnostics = crate::semantic::diagnostics::collect(&raw);
        if constant {
            assert_eq!(diagnostics.len(), 1);
            assert_eq!(
                diagnostics[0].reason,
                crate::model::DiagnosticReason::NoResourceReference
            );
        } else {
            assert!(diagnostics.is_empty());
        }
    }
}

#[test]
fn duplicate_resource_change_identities_are_rejected_before_overwrite() {
    for deposed in [serde_json::Value::Null, serde_json::json!("old")] {
        let change = serde_json::json!({"address":"aws_cloudwatch_event_bus.PRIVATE_BUS","type":"aws_cloudwatch_event_bus","deposed":deposed,"change":{"actions":["create"],"after":{"name":"PRIVATE_NAME"}}});
        let input = serde_json::json!({"format_version":"1.2","resource_changes":[change,change]});
        assert_eq!(
            parse(&input.to_string()).unwrap_err(),
            "duplicate resource change identity"
        );
    }
}

#[test]
fn indexed_sources_distinguish_dotted_keys_and_neighboring_module_names() {
    let addresses = [
        r#"module.app[0].test.src["a.b"]"#,
        r#"module.app[0].test.src["a"]"#,
        r#"module.app[1].test.src["a.b"]"#,
        r#"module.application[0].test.src["a.b"]"#,
    ];
    let changes:Vec<_> = addresses.iter().map(|a|serde_json::json!({"address":a, "type":"test", "mode":"managed","change":{"actions":["create"]}})).collect();
    let parsed =
        parse(&serde_json::json!({"format_version":"1.2","resource_changes":changes}).to_string())
            .unwrap();
    let index = references::instance_map(&parsed.nodes);
    let lookup = |r: &str| {
        let result =
            references::resolve_sources(&BTreeSet::from([r.to_owned()]), &index, &BTreeMap::new());
        result
            .sources
            .into_iter()
            .map(|i| parsed.nodes[i].address.as_str())
            .collect::<BTreeSet<_>>()
    };
    assert_eq!(
        lookup(&format!("{}.id", addresses[0])),
        BTreeSet::from([addresses[0]])
    );
    assert_eq!(
        lookup("module.app[0]"),
        BTreeSet::from([addresses[0], addresses[1]])
    );
    assert!(lookup("module.ap").is_empty());
}

#[test]
fn indexed_resolution_matches_full_scan_for_direct_and_aliased_ids() {
    use crate::model::DiagnosticReason::{
        DynamicInstanceSelection, MultipleMatchingInstances, UnresolvedReference,
    };

    let input = serde_json::json!({"format_version":"1.2", "resource_changes":[
        {"address":"module.app[0].aws_subnet.shared[0]", "mode":"managed", "type":"aws_subnet", "change":{"actions":["delete","create"]}},
        {"address":"module.app[0].aws_subnet.shared[0]", "mode":"managed", "type":"aws_subnet", "deposed":"old", "change":{"actions":["delete"]}},
        {"address":"module.app[0].aws_subnet.shared[1]", "mode":"managed", "type":"aws_subnet", "change":{"actions":["delete"]}},
        {"address":"module.app[0].aws_subnet.shared[2]", "mode":"managed", "type":"aws_subnet", "deposed":"orphan", "change":{"actions":["delete"]}},
        {"address":"module.app[0].data.aws_subnet.shared[0]", "mode":"data", "type":"aws_subnet", "change":{"actions":["read"]}},
        {"address":"module.app[0].aws_instance.shared[0]", "mode":"managed", "type":"aws_instance"},
        {"address":"module.app[1].aws_subnet.shared[0]", "mode":"managed", "type":"aws_subnet"},
        {"address":"module.application[0].aws_subnet.shared[0]", "mode":"managed", "type":"aws_subnet"}
    ]});
    let parsed = parse(&input.to_string()).unwrap();
    let index = references::instance_map(&parsed.nodes);
    for selection in [
        "module.app[0].aws_subnet.shared[0]",
        "module.app[0].aws_subnet.shared[1]",
        "module.app[0].aws_subnet.shared[2]",
        "module.app[0].data.aws_subnet.shared[0]",
        "module.app[0].aws_instance.shared[0]",
        "module.app[0].aws_subnet.shared",
        "module.app[0].aws_subnet.shared[var.i]",
        "module.app[1].aws_subnet.shared[var.i]",
        "module.app[var.i].aws_subnet.shared[0]",
    ] {
        let matching: Vec<_> = parsed
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| {
                node.deposed_key.is_none()
                    && static_address(&node.address) == static_address(selection)
                    && address::matches_instance(selection, &node.address)
            })
            .map(|(i, _)| i)
            .collect();
        let mut issues = BTreeSet::new();
        if selection.contains("[var.i]") {
            issues.insert(DynamicInstanceSelection);
        }
        match matching.len() {
            0 => {
                issues.insert(UnresolvedReference);
            }
            1 => {}
            _ => {
                issues.insert(MultipleMatchingInstances);
            }
        }
        let direct = format!("{selection}.id");
        let aliases = BTreeMap::from([
            ("local.choice".to_owned(), BTreeSet::from([direct.clone()])),
            (
                "local.choice.extra".to_owned(),
                BTreeSet::from(["aws_vpc.other.id".to_owned()]),
            ),
        ]);
        for reference in [direct.as_str(), "local.choice"] {
            let refs = BTreeSet::from([reference.to_owned()]);
            for exact in [false, true] {
                let result = if exact {
                    references::resolve_output_sources(&refs, &index, &aliases)
                } else {
                    references::resolve_sources(&refs, &index, &aliases)
                };
                let expected = if exact && !issues.is_empty() {
                    &[][..]
                } else {
                    &matching
                };
                assert_eq!(
                    result.sources, expected,
                    "{selection} via {reference}, exact={exact}"
                );
                assert_eq!(result.issues, issues, "{selection}");
                assert_eq!(result.complete, !matching.is_empty(), "{selection}");
                assert_eq!(result.instances_explicit, issues.is_empty(), "{selection}");
                assert!(result.ids_only, "{selection}");
            }
        }
    }
}
