mod aurora;
mod azurerm;
mod efs;
mod elasticache;
mod kubernetes;
mod regions;
mod support;

#[test]
fn workload_security_groups_keep_policy_cards_and_individual_connections() {
    let input = include_bytes!("../fixtures/workload-security-groups-plan.json");
    let svg = render(input);
    assert_eq!(svg.matches("data-edge-kind=\"connection\"").count(), 4);
    assert_eq!(svg.matches("data-edge-kind=\"containment\"").count(), 2);
    assert_eq!(svg.matches("data-role=\"policy\"").count(), 2);
    for kind in [
        "aws_lambda_function",
        "aws_eks_cluster",
        "aws_opensearch_domain",
    ] {
        for group in ["a", "b"] {
            assert_eq!(
                svg.contains(&format!(
                    "module.root.aws_security_group.{group} ↔ module.root.{kind}.main (connection)"
                )),
                kind != "aws_lambda_function"
            );
        }
    }
    assert_eq!(
        svg,
        include_str!("../../examples/workload-security-groups.svg").replace("\r\n", "\n")
    );
}

#[test]
fn vpc_workloads_keep_subnet_references_and_show_derived_placement() {
    let svg = render(include_bytes!("../fixtures/vpc-workloads-plan.json"));
    assert_eq!(svg.matches("data-placement=\"inferred\"").count(), 2);
    assert_eq!(svg.matches("data-edge-kind=\"containment\"").count(), 4);
    assert_eq!(svg.matches("data-edge-kind=\"dependency\"").count(), 6);
    assert_eq!(
        svg,
        include_str!("../../examples/vpc-workloads.svg").replace("\r\n", "\n")
    );
}

#[test]
fn inferred_placement_notes_use_provenance_and_fit_below_long_addresses() {
    let input = include_bytes!("../fixtures/subnet-groups-plan.json");
    let svg = render(input);
    assert_eq!(svg.matches("data-placement=\"inferred\"").count(), 2);
    assert_eq!(
        svg,
        include_str!("../../examples/subnet-groups.svg").replace("\r\n", "\n")
    );
    let direct = render(include_bytes!("../fixtures/network-scope-plan.json"));
    assert!(!direct.contains("inferred placement"));
    let address = format!("aws_db_subnet_group.{}", "long_resource_name_".repeat(20));
    let long_input = String::from_utf8(input.to_vec())
        .unwrap()
        .replace("aws_db_subnet_group.main", &address);
    let mut long_input: serde_json::Value = serde_json::from_str(&long_input).unwrap();
    let previous = format!(
        "module.{}.aws_db_subnet_group.old[\"<&>\"]",
        "長い移動元.".repeat(14)
    );
    long_input["resource_changes"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|change| change["address"] == address)
        .unwrap()["previous_address"] = previous.clone().into();
    let svg = render(long_input.to_string().as_bytes());
    assert_eq!(svg.matches("data-placement=\"inferred\"").count(), 2);
    let doc = roxmltree::Document::parse(&svg).unwrap();
    for note in doc
        .descendants()
        .filter(|n| n.attribute("data-placement") == Some("inferred"))
    {
        let card = note.parent().unwrap();
        let rect = card
            .children()
            .find(|n| n.has_tag_name("rect") && n.attribute("data-service-badge").is_none())
            .unwrap();
        let y = |n: roxmltree::Node| n.attribute("y").unwrap().parse::<usize>().unwrap();
        let height = rect.attribute("height").unwrap().parse::<usize>().unwrap();
        assert!(y(note) >= y(rect) + 80);
        assert!(y(note) < y(rect) + height - 12);
        let heading: Vec<_> = card
            .children()
            .filter(|n| {
                n.has_tag_name("text")
                    && n.attribute("font-size") == Some("13")
                    && n.attribute("data-service-name").is_none()
            })
            .collect();
        assert!(heading.iter().all(|n| y(*n) + 10 < y(note)));
        if card.attribute("data-terraform-address") == Some(address.as_str()) {
            assert!(heading.len() > 2);
            assert_eq!(
                heading.iter().filter_map(|n| n.text()).collect::<String>(),
                card.attribute("data-qualified-address").unwrap()
            );
            let annotation = card
                .children()
                .find(|n| n.attribute("data-move-annotation").is_some())
                .unwrap();
            let lines: Vec<_> = annotation
                .children()
                .filter(|n| n.has_tag_name("tspan"))
                .collect();
            assert!(lines.len() > 2);
            assert_eq!(
                lines.iter().filter_map(|n| n.text()).collect::<String>(),
                format!("Moved from: {previous}")
            );
            assert!(y(*heading.last().unwrap()) + 10 < y(lines[0]));
            assert!(y(*lines.last().unwrap()) + 4 < y(note));
        }
    }
}

#[test]
fn relationship_patterns_are_distinct_and_nesting_stays_line_free() {
    for (input, kind, width, dash) in [
        (
            include_bytes!("../../examples/bundling-plan.json").as_slice(),
            "dependency",
            "1.5",
            None,
        ),
        (
            include_bytes!("../fixtures/association-plan.json").as_slice(),
            "association",
            "2",
            Some("7 4"),
        ),
        (
            include_bytes!("../fixtures/security-groups-plan.json").as_slice(),
            "connection",
            "2.5",
            Some("0 3.5"),
        ),
    ] {
        let full = support::run_with_args(input, &["--no-omit-relationship-legend"]);
        assert!(full.status.success());
        let svg = String::from_utf8(full.stdout).unwrap();
        let document = roxmltree::Document::parse(&svg).unwrap();
        let paths: Vec<_> = document
            .descendants()
            .filter(|node| {
                node.has_tag_name("path") && node.attribute("data-edge-kind") == Some(kind)
            })
            .collect();
        let sample = document
            .descendants()
            .find(|node| node.attribute("data-legend-kind") == Some(kind))
            .unwrap();
        assert!(!paths.is_empty());
        for path in paths {
            assert_eq!(path.attribute("stroke-width"), Some(width));
            assert_eq!(path.attribute("stroke-dasharray"), dash);
            if kind == "connection" {
                assert_eq!(path.attribute("stroke-linecap"), Some("round"));
            }
            for attribute in ["stroke-width", "stroke-dasharray", "stroke-linecap"] {
                assert_eq!(sample.attribute(attribute), path.attribute(attribute));
            }
        }
        assert_eq!(
            sample.attribute("data-directionality"),
            Some(if kind == "dependency" {
                "directed"
            } else {
                "undirected"
            })
        );
        assert_eq!(sample.attribute("marker-start"), None);
        if kind == "dependency" {
            assert_eq!(sample.attribute("stroke"), Some("#94a3b8"));
            let marker_id = sample
                .attribute("marker-end")
                .unwrap()
                .strip_prefix("url(#")
                .unwrap()
                .strip_suffix(')')
                .unwrap();
            let marker = document
                .descendants()
                .find(|node| node.has_tag_name("marker") && node.attribute("id") == Some(marker_id))
                .unwrap();
            assert_eq!(marker.attribute("orient"), Some("auto-start-reverse"));
            assert_eq!(
                marker
                    .children()
                    .find(|node| node.has_tag_name("path"))
                    .unwrap()
                    .attribute("fill"),
                sample.attribute("stroke")
            );
        } else {
            assert_eq!(sample.attribute("marker-end"), None);
        }
    }
    let svg = render(include_bytes!("../fixtures/containment-plan.json"));
    assert!(svg.contains("<g data-edge-kind=\"containment\""));
    assert!(
        !svg.lines()
            .any(|line| line.starts_with("<path ")
                && line.contains("data-edge-kind=\"containment\""))
    );
}

#[test]
fn resource_ids_survive_reordering_insertions_and_label_changes() {
    let addresses = [
        "module.app[0].test_item.x[\"a/b & 日本語\"]",
        "test_item.x[0]",
        "test_item.x[1]",
    ];
    let mut resources: Vec<_> = addresses
        .iter()
        .map(|address| {
            serde_json::json!({
                "address": address, "type": "test_item", "mode": "managed",
                "change": {"actions": ["no-op"]}
            })
        })
        .collect();
    let mut deposed = resources[0].clone();
    deposed["deposed"] = "old/key".into();
    resources.push(deposed);
    let make = |resources: &Vec<serde_json::Value>| {
        serde_json::json!({"format_version":"1.2","resource_changes":resources}).to_string()
    };
    let ids = |svg: &str| {
        svg.lines()
            .filter_map(|line| line.strip_prefix("<g id=\"resource-"))
            .map(|line| line.split('"').next().unwrap().to_owned())
            .collect::<std::collections::BTreeSet<_>>()
    };
    let original = ids(&render(make(&resources).as_bytes()));
    assert_eq!(original.len(), 4);
    assert!(
        original
            .iter()
            .all(|id| id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    );
    resources.reverse();
    assert_eq!(original, ids(&render(make(&resources).as_bytes())));
    resources.push(
        serde_json::json!({"address":"aaa.extra","type":"aaa","change":{"actions":["create"]}}),
    );
    let changed = support::run_with_args(
        make(&resources).as_bytes(),
        &["--address-format", "terraform"],
    );
    assert!(changed.status.success());
    let inserted = ids(&String::from_utf8(changed.stdout).unwrap());
    assert!(original.is_subset(&inserted));
    assert_eq!(inserted.len(), 5);
}

#[test]
fn synthetic_components_are_distinct_and_link_to_original_changes() {
    let input = include_bytes!("../fixtures/components-plan.json");
    let svg = render(input);
    assert_eq!(
        svg,
        include_str!("../../examples/components.svg").replace("\r\n", "\n")
    );
    assert_eq!(svg.matches("data-entity-kind=\"synthetic\"").count(), 1);
    assert_eq!(
        svg.matches("data-component-id=\"logical:load_balancer:aws_lb.app\"")
            .count(),
        4
    );
    assert!(svg.contains(">Load balancer: module.root.aws_lb.app</text>"));
    assert!(!svg.contains("Logical component:"));
    assert!(!svg.contains(">Members</text>"));
    assert!(svg.contains("Action: import / update"));
    assert!(svg.contains("aws_lb_listener.https</tspan>"));
    assert!(svg.contains("Action: replace"));
    assert!(svg.contains("aws_lb_listener_rule.api</tspan>"));
    assert!(svg.contains("data-previous-address=\"aws_lb_listener_rule.old\""));
    assert_eq!(svg.matches("data-source-address=").count(), 3);
    assert!(!svg.contains("data-container="));
    assert!(svg.contains("unchanged (1)"));
    assert!(svg.contains("create (2)"));
    assert!(svg.contains("id=\"plan-checks\""));
    assert!(svg.contains("id=\"plan-status\""));
    assert!(!svg.contains("TOP_SECRET"));
}

#[test]
fn referenced_ids_with_different_planned_values_keep_route_cards() {
    let mut input: serde_json::Value =
        serde_json::from_slice(include_bytes!("../fixtures/routes-plan.json")).unwrap();
    input["resource_changes"][2]["change"]["after"]["gateway_id"] =
        "TOP_SECRET_OTHER_GATEWAY".into();
    let bytes = input.to_string();
    let output = support::run_with_args(bytes.as_bytes(), &["--diagnostics"]);
    assert!(output.status.success());
    let svg = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(!svg.contains("association; replace: module.root.aws_route.default"));
    assert!(svg.contains("data-terraform-address=\"aws_route.default\""));
    assert!(svg.contains("data-terraform-address=\"aws_route.second\""));
    assert!(stderr.contains("planned endpoint value is not proven"));
    assert!(!format!("{svg}{stderr}").contains("TOP_SECRET"));
}

#[test]
fn route_fallback_diagnostics_explain_rejections_without_exposing_values() {
    for (case, reason) in [
        (0, "attribute has no resolvable resource reference"),
        (1, "planned endpoint value is not proven"),
        (2, "missing expected attribute"),
        (4, "multiple route target attributes"),
    ] {
        let mut input: serde_json::Value =
            serde_json::from_slice(include_bytes!("../fixtures/routes-plan.json")).unwrap();
        let expressions = &mut input["configuration"]["root_module"]["resources"][0]["expressions"];
        match case {
            0 => expressions["gateway_id"] = serde_json::json!({"constant_value":"TOP_SECRET"}),
            1 => {
                expressions.as_object_mut().unwrap().remove("gateway_id");
                expressions["vpc_endpoint_id"] = serde_json::json!({"constant_value":"TOP_SECRET"});
            }
            2 => {
                expressions
                    .as_object_mut()
                    .unwrap()
                    .remove("route_table_id");
            }
            3 => {
                input["configuration"]["root_module"]["resources"][1]["expressions"]["extra"] =
                    serde_json::json!({"references":["aws_route.default.id"]})
            }
            _ => expressions["nat_gateway_id"] = serde_json::json!({"constant_value":"TOP_SECRET"}),
        }
        let bytes = input.to_string();
        let output = support::run_with_args(bytes.as_bytes(), &["--diagnostics"]);
        assert!(output.status.success());
        assert_eq!(output.stdout, render(bytes.as_bytes()).as_bytes());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr
                .lines()
                .any(|line| line.contains("aws_route.default") && line.contains(reason)),
            "{stderr}"
        );
        assert!(!stderr.contains("TOP_SECRET"));
    }
    let output = support::run_with_args(
        include_bytes!("../fixtures/routes-plan.json"),
        &["--diagnostics"],
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        !stderr
            .lines()
            .any(|line| line.contains("aws_route.default") || line.contains("aws_route.second"))
    );
}

#[test]
fn routes_render_as_individually_inspectable_child_cards() {
    let input = include_bytes!("../fixtures/routes-plan.json");
    let svg = render(input);
    assert_eq!(
        svg,
        include_str!("../../examples/routes.svg").replace("\r\n", "\n")
    );
    assert!(svg.contains("data-terraform-address=\"aws_route.default\""));
    assert!(svg.contains("data-terraform-address=\"aws_route.second\""));
    assert!(svg.contains("aws_route.literal"));
    assert_eq!(svg.matches("data-embedded-route=\"true\"").count(), 2);
    assert!(svg.contains("data-action-reason=\"replace_because_cannot_update\""));
    assert!(!svg.contains("TOP_SECRET"));
}

#[test]
fn drift_relevance_exposes_safe_paths_and_unresolved_diagnostics() {
    let mut input: serde_json::Value =
        serde_json::from_slice(include_bytes!("../fixtures/drift-plan.json")).unwrap();
    input["relevant_attributes"] = serde_json::json!([
        {"resource":"terraform_data.planned","attribute":["network",0,"id"]},
        {"resource":"terraform_data.missing","attribute":["TOP_SECRET"]}
    ]);
    let bytes = input.to_string();
    let output = support::run_with_args(bytes.as_bytes(), &["--diagnostics"]);
    assert!(output.status.success());
    let svg = String::from_utf8(output.stdout).unwrap();
    let diagnostics = String::from_utf8(output.stderr).unwrap();
    assert_eq!(svg.matches("data-plan-relevant=\"true\"").count(), 1);
    assert!(svg.contains("data-relevant-attributes=\"[[&quot;network&quot;,0,&quot;id&quot;]]\""));
    assert!(svg.contains("data-drift=\"delete\""));
    assert!(diagnostics.contains("matched=false"));
    assert!(!format!("{svg}{diagnostics}").contains("TOP_SECRET"));
}

#[test]
fn check_summary_preserves_actions_and_redacts_evaluated_messages() {
    let input = include_bytes!("../fixtures/checks-plan.json");
    let svg = render(input);
    assert_eq!(
        svg,
        include_str!("../../examples/checks.svg").replace("\r\n", "\n")
    );
    assert!(svg.contains(
        "Checks (objects): 1 pass / 1 fail / 1 error / 1 unknown / 1 other / 0 unavailable"
    ));
    assert!(svg.contains("terraform_data.app[0]: fail"));
    assert!(svg.contains("terraform_data.app[1]: pass"));
    assert!(svg.contains("future&lt;&amp;status"));
    assert!(svg.contains("update (1)"));
    assert!(svg.contains("unchanged (1)"));
    assert!(svg.contains("id=\"plan-status\""));
    assert!(svg.contains("transform=\"translate(0 24)\""));
    let output = support::run_with_args(input, &["--diagnostics"]);
    assert!(output.status.success());
    assert_eq!(svg.as_bytes(), output.stdout);
    assert!(!svg.contains("TOP_SECRET"));
    assert!(
        !String::from_utf8(output.stderr)
            .unwrap()
            .contains("TOP_SECRET")
    );
    let mut plan: serde_json::Value = serde_json::from_slice(input).unwrap();
    plan["checks"].as_array_mut().unwrap().reverse();
    plan["checks"][4]["instances"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(render(plan.to_string().as_bytes()), svg);
    let empty =
        render(br#"{"format_version":"1.2","resource_changes":[],"checks":[{"status":"error"}]}"#);
    assert!(empty.contains("0 pass / 0 fail / 1 error"));
    assert!(empty.contains("No resources to display"));
}

#[test]
fn sensitive_replacement_keys_do_not_reach_cards_edges_or_diagnostics() {
    for fixture in [
        include_bytes!("../fixtures/replacement-reasons-plan.json").as_slice(),
        include_bytes!("../fixtures/association-plan.json").as_slice(),
    ] {
        for field in ["before_sensitive", "after_sensitive"] {
            let mut input: serde_json::Value = serde_json::from_slice(fixture).unwrap();
            for resource in input["resource_changes"].as_array_mut().unwrap() {
                resource["change"]["replace_paths"] =
                    serde_json::json!([["tokens", "TOP_SECRET_PATH_KEY"], ["public_attribute"]]);
                resource["change"][field] = serde_json::json!({"tokens":true});
            }
            let result = support::run_with_args(input.to_string().as_bytes(), &["--diagnostics"]);
            assert!(result.status.success());
            let svg = String::from_utf8(result.stdout).unwrap();
            assert!(!svg.contains("TOP_SECRET"));
            assert!(
                !String::from_utf8(result.stderr)
                    .unwrap()
                    .contains("TOP_SECRET")
            );
            assert!(svg.contains("data-replace-paths=\"[[&quot;public_attribute&quot;]]\""));
        }
    }
}

#[test]
fn replacement_reasons_are_escaped_and_visible_on_cards_and_lowered_edges() {
    let input = include_bytes!("../fixtures/replacement-reasons-plan.json");
    let svg = render(input);
    assert!(svg.contains("reason: replace_because_tainted"));
    assert!(svg.contains("replacement paths: [[&quot;subnet_id&quot;]"));
    assert!(svg.contains("future&lt;&amp;reason"));
    assert!(!svg.contains("future<&reason"));
    assert!(!svg.contains("TOP_SECRET"));
    assert!(svg.contains("replace (4)"));

    let mut input: serde_json::Value =
        serde_json::from_slice(include_bytes!("../fixtures/association-plan.json")).unwrap();
    input["resource_changes"][2]["action_reason"] =
        serde_json::json!("replace_because_cannot_update");
    input["resource_changes"][2]["change"]["actions"] = serde_json::json!(["delete", "create"]);
    input["resource_changes"][2]["change"]["replace_paths"] = serde_json::json!([["subnet_id"]]);
    let svg = render(input.to_string().as_bytes());
    assert!(svg.contains("data-action-reason=\"replace_because_cannot_update\""));
    assert!(svg.contains("data-replace-paths=\"[[&quot;subnet_id&quot;]]\""));
    assert!(svg.contains("association; replace: module.root.aws_route_table_association.private"));
    assert!(svg.contains("replacement paths:"));
}

#[test]
fn plan_status_survives_lowering_without_changing_resource_rendering() {
    let mut input: serde_json::Value =
        serde_json::from_slice(include_bytes!("../fixtures/association-plan.json")).unwrap();
    for key in ["applyable", "complete", "errored"] {
        input.as_object_mut().unwrap().remove(key);
    }
    let baseline = render(input.to_string().as_bytes());
    assert!(!baseline.contains("id=\"plan-status\""));
    for (applyable, complete, errored) in [
        (true, true, false),
        (true, false, false),
        (false, false, true),
        (false, true, false),
    ] {
        input["applyable"] = applyable.into();
        input["complete"] = complete.into();
        input["errored"] = errored.into();
        let bytes = input.to_string();
        let svg = render(bytes.as_bytes());

        for (key, value) in [
            ("applyable", applyable),
            ("complete", complete),
            ("errored", errored),
        ] {
            assert!(svg.contains(&format!("data-plan-{key}=\"{value}\"")));
            assert!(svg.contains(&format!("{key}: {value}")));
        }
        let start = svg.find("<g id=\"plan-status\"").unwrap();
        let end = start + svg[start..].find("</g>\n").unwrap() + "</g>\n".len();
        let normalized = format!("{}{}", &svg[..start], &svg[end..]);
        assert_eq!(normalized, baseline);
    }
    let svg = render(br#"{"format_version":"1.2","resource_changes":[],"complete":false}"#);
    assert!(svg.contains("applyable: unknown complete: false errored: unknown"));
    assert!(!svg.contains("data-plan-applyable"));
    assert!(!svg.contains("data-plan-errored"));
}

#[test]
fn mixed_literal_security_group_ids_keep_dependency_edges_and_redacted_diagnostics() {
    let mut input: serde_json::Value =
        serde_json::from_slice(include_bytes!("../fixtures/security-groups-plan.json")).unwrap();
    let change = &mut input["resource_changes"][4]["change"];
    change["after"] = serde_json::json!({"vpc_security_group_ids":[null,"TOP_SECRET_LITERAL"]});
    change["after_unknown"] = serde_json::json!({"vpc_security_group_ids":[true,false]});
    let bytes = input.to_string();
    let svg = render(bytes.as_bytes());
    assert_eq!(svg.matches("data-edge-kind=\"connection\"").count(), 2);
    assert!(svg.contains(
        "module.root.aws_security_group.web → module.root.aws_instance.app (dependency)"
    ));
    let result = support::run_with_args(bytes.as_bytes(), &["--diagnostics"]);
    assert!(result.status.success());
    assert_eq!(svg.as_bytes(), result.stdout);
    let diagnostics = String::from_utf8(result.stderr).unwrap();
    assert!(diagnostics.contains("only part of the attribute resolves to resource references"));
    assert!(!diagnostics.contains("TOP_SECRET"));
    assert!(!svg.contains("TOP_SECRET"));
}

#[test]
fn security_groups_fixture_preserves_policy_cards_and_inspectable_connections() {
    let input = include_bytes!("../fixtures/security-groups-plan.json");
    let svg = render(input);
    assert!(svg.contains("7 resources (7 cards), 10 relationships"));
    assert_eq!(svg.matches("data-edge-kind=\"connection\"").count(), 4);
    assert_eq!(svg.matches("data-edge-kind=\"containment\"").count(), 6);
    for (group, target) in [
        ("web", "aws_instance.app"),
        ("shared", "aws_instance.app"),
        ("web", "aws_lb.app"),
        ("shared", "aws_ecs_service.app"),
    ] {
        assert!(svg.contains(&format!(
            "module.root.aws_security_group.{group} ↔ module.root.{target} (connection)"
        )));
        assert!(svg.contains(&format!(
            "data-terraform-address=\"aws_security_group.{group}\""
        )));
    }
}

#[test]
fn drift_fixture_keeps_apply_actions_and_reports_drift_without_values() {
    let input = include_bytes!("../fixtures/drift-plan.json");
    let svg = render(input);
    assert!(svg.contains("data-drift=\"delete\""));
    assert!(svg.contains("data-drift=\"update\""));
    assert!(svg.contains("create (1)"));
    assert!(svg.contains("delete (0)"));
    assert!(!svg.contains("TOP_SECRET"));
    let output = support::run_with_args(input, &["--diagnostics"]);
    assert!(output.status.success());
    assert_eq!(svg.as_bytes(), output.stdout);
    let diagnostics = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        diagnostics
            .matches("Terraform-reported resource drift")
            .count(),
        2
    );
    assert!(!diagnostics.contains("TOP_SECRET"));
}

#[test]
fn lifecycle_fixture_distinguishes_import_forget_and_destroy_without_values() {
    let input = include_bytes!("../fixtures/lifecycle-plan.json");
    let svg = render(input);
    assert_eq!(svg.matches("data-import=\"true\"").count(), 2);
    assert_eq!(svg.matches("data-import-badge=\"true\"").count(), 2);
    assert!(svg.contains("data-state-removal=\"forget\""));
    assert!(svg.contains("data-state-removal=\"create then forget\""));
    assert!(svg.contains("import / update"));
    assert!(svg.contains("delete (1)"));
    assert!(!svg.contains("TOP_SECRET"));
    let doc = roxmltree::Document::parse(&svg).unwrap();
    for (address, operation, imported) in [
        ("terraform_data.imported", "update", true),
        ("terraform_data.identity", "unchanged", true),
        ("terraform_data.forgotten", "forget", false),
        ("terraform_data.replaced", "create then forget", false),
        ("terraform_data.destroyed", "delete", false),
    ] {
        let card = doc
            .descendants()
            .find(|n| n.attribute("data-terraform-address") == Some(address))
            .unwrap();
        assert_eq!(
            card.children()
                .any(|n| n.attribute("data-import-badge").is_some()),
            imported
        );
        let label = card
            .children()
            .find(|n| n.has_tag_name("text") && n.attribute("font-size") == Some("11"))
            .unwrap();
        assert!(label.text().unwrap().ends_with(&format!(" · {operation}")));
        assert!(!label.text().unwrap().contains("import /"));
        if imported {
            assert!(
                card.children()
                    .find(|n| n.has_tag_name("title"))
                    .unwrap()
                    .text()
                    .unwrap()
                    .contains(&format!("import / {operation}"))
            );
        }
    }
    let diagnostic = support::run_with_args(input, &["--diagnostics"]);
    assert!(diagnostic.status.success());
    assert!(!String::from_utf8_lossy(&diagnostic.stderr).contains("TOP_SECRET"));
    assert_eq!(svg.as_bytes(), diagnostic.stdout);
}

#[test]
fn moved_metadata_survives_cards_and_lowered_relationships_and_is_escaped() {
    let mut input: serde_json::Value =
        serde_json::from_slice(include_bytes!("../fixtures/association-plan.json")).unwrap();
    input["resource_changes"][0]["previous_address"] =
        serde_json::json!("aws_subnet.old[\"<a>&\"]");
    input["resource_changes"][2]["previous_address"] =
        serde_json::json!("module.old.aws_route_table_association.private");
    let svg = render(input.to_string().as_bytes());
    assert!(svg.contains("data-previous-address=\"aws_subnet.old[&quot;&lt;a&gt;&amp;&quot;]\""));
    assert!(
        svg.contains("data-previous-address=\"module.old.aws_route_table_association.private\"")
    );
    assert_eq!(svg.matches("data-previous-address=").count(), 2);
    assert!(svg.contains("data-terraform-address=\"aws_subnet.private\""));
    assert!(!svg.contains("<a>"));
    let document = roxmltree::Document::parse(&svg).unwrap();
    let annotations: Vec<_> = document
        .descendants()
        .filter(|n| n.attribute("data-move-annotation") == Some("true"))
        .collect();
    assert_eq!(annotations.len(), 2);
    for (address, previous, spatial) in [
        ("aws_subnet.private", "aws_subnet.old[\"<a>&\"]", true),
        (
            "aws_route_table_association.private",
            "module.old.aws_route_table_association.private",
            false,
        ),
    ] {
        let annotation = annotations
            .iter()
            .find(|n| {
                n.children()
                    .find(|c| c.has_tag_name("title"))
                    .and_then(|c| c.text())
                    == Some(format!("Moved from: {previous}").as_str())
            })
            .unwrap();
        let visible = annotation
            .children()
            .filter(|n| n.has_tag_name("tspan"))
            .filter_map(|n| n.text())
            .collect::<String>();
        assert_eq!(visible, format!("Moved from: {previous}"));
        if spatial {
            let card = annotation.parent().unwrap();
            assert_eq!(card.attribute("data-terraform-address"), Some(address));
            assert!(
                card.children()
                    .find(|n| n.has_tag_name("title"))
                    .unwrap()
                    .text()
                    .unwrap()
                    .contains(previous)
            );
            let rect = card
                .children()
                .find(|n| n.has_tag_name("rect") && n.attribute("data-service-badge").is_none())
                .or_else(|| {
                    document
                        .descendants()
                        .find(|n| n.attribute("data-container") == card.attribute("id"))
                        .and_then(|container| {
                            container.children().find(|n| {
                                n.has_tag_name("rect")
                                    && n.attribute("data-service-badge").is_none()
                            })
                        })
                })
                .unwrap();
            let bottom = rect.attribute("y").unwrap().parse::<usize>().unwrap()
                + rect.attribute("height").unwrap().parse::<usize>().unwrap();
            assert!(
                annotation
                    .children()
                    .filter(|n| n.has_tag_name("tspan"))
                    .all(|n| n.attribute("y").unwrap().parse::<usize>().unwrap() + 4 < bottom)
            );
        } else {
            assert!(
                annotation
                    .parent()
                    .unwrap()
                    .children()
                    .any(|n| n.attribute("data-source-address") == Some(address))
            );
        }
    }
}

#[test]
fn deposed_fixture_preserves_every_change_card_and_action() {
    let mut input: serde_json::Value =
        serde_json::from_slice(include_bytes!("../fixtures/deposed-plan.json")).unwrap();
    let previous = "module.old.terraform_data.source[\"primary\"]";
    input["resource_changes"][0]["previous_address"] = previous.into();
    input["resource_changes"][1]["previous_address"] = "terraform_data.previous".into();
    let svg = render(input.to_string().as_bytes());
    assert_eq!(svg.matches("<g id=\"resource-").count(), 4);
    assert_eq!(svg.matches("data-deposed-key=").count(), 2);
    assert!(svg.contains("delete (2)"));
    assert!(svg.contains("create (1)"));
    let document = roxmltree::Document::parse(&svg).unwrap();
    for card in document
        .descendants()
        .filter(|n| n.attribute("data-terraform-address") == Some("terraform_data.source"))
    {
        let expected = match card.attribute("data-deposed-key") {
            None => Some(previous),
            Some("old-b") => Some("terraform_data.previous"),
            Some("old-a") => None,
            _ => panic!("unexpected deposed key"),
        };
        assert_eq!(card.attribute("data-previous-address"), expected);
        assert_eq!(
            card.children()
                .any(|n| n.attribute("data-move-annotation").is_some()),
            expected.is_some()
        );
    }
}

#[test]
fn additional_dense_and_provider_snapshots_match_the_renderer() {
    for (input, expected) in [
        (
            include_bytes!("../fixtures/spanning-dense-plan.json").as_slice(),
            include_str!("../../examples/spanning-dense.svg"),
        ),
        (
            include_bytes!("../fixtures/dense-architecture-plan.json").as_slice(),
            include_str!("../../examples/dense-architecture.svg"),
        ),
        (
            include_bytes!("../fixtures/terraform-plan.json").as_slice(),
            include_str!("../../examples/terraform.svg"),
        ),
        (
            include_bytes!("../../examples/data-plan.json").as_slice(),
            include_str!("../../examples/data.svg"),
        ),
    ] {
        assert_eq!(render(input), expected.replace("\r\n", "\n"));
    }
}

#[test]
fn relationship_index_examples_use_available_width_for_complete_entry_cards() {
    for (input, name, count) in [
        (
            include_bytes!("../fixtures/relationship-index-plan.json").as_slice(),
            "relationship-index",
            21usize,
        ),
        (
            include_bytes!("../fixtures/relationship-index-wide-plan.json").as_slice(),
            "relationship-index-wide",
            40,
        ),
    ] {
        let svg = render(input);
        let snapshot =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("examples/{name}.svg"));
        assert_eq!(
            svg,
            std::fs::read_to_string(snapshot)
                .unwrap()
                .replace("\r\n", "\n")
        );
        let document = roxmltree::Document::parse(&svg).unwrap();
        let cards: Vec<_> = document
            .descendants()
            .filter(|n| n.attribute("data-relationship-index").is_some())
            .collect();
        assert_eq!(cards.len(), count.div_ceil(5));
        let number = |node: roxmltree::Node, attribute| {
            node.attribute(attribute).unwrap().parse::<usize>().unwrap()
        };
        let card_width = number(
            cards[0]
                .parent()
                .unwrap()
                .children()
                .find(|n| n.has_tag_name("rect") && n.attribute("data-service-badge").is_none())
                .unwrap(),
            "width",
        );
        let content_width = number(document.root_element(), "width") - 112;
        let columns = (content_width + 20) / (card_width + 20);
        assert!(columns > 0);
        let mut rows = Vec::new();
        for (i, card) in cards.iter().enumerate() {
            let numbers: Vec<_> = card
                .descendants()
                .filter_map(|n| n.attribute("data-relationship-entry"))
                .map(|number| number.parse::<usize>().unwrap())
                .collect();
            assert_eq!(
                numbers,
                (i * 5 + 1..=count.min((i + 1) * 5)).collect::<Vec<_>>()
            );
            assert!(card.ancestors().any(|n| {
                n.attribute("data-annotation-section") == Some("Relationship Resources")
            }));
            let position: Vec<usize> = card
                .parent()
                .unwrap()
                .attribute("transform")
                .unwrap()
                .trim_start_matches("translate(")
                .trim_end_matches(')')
                .split_whitespace()
                .map(|value| value.parse().unwrap())
                .collect();
            assert_eq!(position[0], 16 + (i % columns) * (card_width + 20));
            assert!(position[0] + card_width <= content_width + 16);
            if i % columns == 0 {
                assert_eq!(position[0], 16);
                if let Some(previous) = rows.last() {
                    assert!(position[1] > *previous);
                }
                rows.push(position[1]);
            } else {
                assert_eq!(Some(&position[1]), rows.last());
            }
        }
        assert_eq!(rows.len(), count.div_ceil(5 * columns));
        assert_eq!(
            document
                .descendants()
                .filter(|n| n.attribute("data-relationship-marker").is_some())
                .count(),
            count * 2
        );
    }
}

#[test]
fn cli_emits_containment_metadata_without_dropping_resources_or_dependencies() {
    let svg = render(include_bytes!(
        "../../examples/aws-emulator/containment/create.json"
    ));
    assert_eq!(
        svg,
        include_str!("../../examples/containment.svg").replace("\r\n", "\n")
    );
    assert!(svg.contains("3 resources (3 cards), 3 relationships"));
    assert_eq!(svg.matches("data-edge-kind=\"containment\"").count(), 2);
    assert!(
        svg.lines()
            .filter(|line| line.contains("data-edge-kind="))
            .all(|line| !line.contains("marker-end="))
    );
    assert_eq!(svg.matches("data-container=").count(), 2);
}

#[test]
fn association_resources_are_lowered_by_the_cli() {
    let svg = render(include_bytes!("../fixtures/association-plan.json"));
    assert_eq!(
        svg,
        include_str!("../../examples/association.svg").replace("\r\n", "\n")
    );
    assert!(svg.contains("3 resources (2 cards), 1 relationships"));
    assert!(svg.contains("module.root.aws_subnet.private ↔ module.root.aws_route_table.private"));
    assert!(!svg.contains("data-terraform-address=\"aws_route_table_association.private\""));
    assert!(svg.contains("data-source-address=\"aws_route_table_association.private\""));
    assert!(svg.contains("association; create: module.root.aws_route_table_association.private"));
    assert!(svg.contains("create (3)"));
    assert!(!svg.contains("reference edges"));
    assert!(!svg.contains("dependency → dependent"));
    assert!(!svg.contains("Arrows point from dependencies"));
    assert!(svg.contains("data-edge-kind=\"association\""));
}

fn render(input: &[u8]) -> String {
    let output = support::run(input);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn output_is_deterministic_and_empty_plans_render() {
    let input = include_bytes!("../../examples/plan.json");
    let svg = render(input);
    assert_eq!(svg, render(input));
    assert_eq!(
        svg,
        include_str!("../../examples/diagram.svg").replace("\r\n", "\n")
    );
    assert!(render(br#"{"format_version":"1.0","resource_changes":[]}"#).contains("No resources"));
}

#[test]
fn escapes_untrusted_labels_and_omits_values() {
    let input = br#"{"format_version":"1.0","resource_changes":[{"address":"test.<script>&\"","type":"test","change":{"actions":["create"],"after":{"password":"TOP_SECRET"}}}]}"#;
    let svg = render(input);
    assert!(!svg.contains("<script>"));
    assert!(svg.contains("&lt;script&gt;&amp;&quot;"));
    assert!(!svg.contains("TOP_SECRET"));
}

#[test]
fn bundled_fixture_preserves_individual_dependency_arrows() {
    let svg = render(include_bytes!("../../examples/bundling-plan.json"));
    assert_eq!(
        svg,
        include_str!("../../examples/bundling.svg").replace("\r\n", "\n")
    );
    assert!(svg.contains("5 resources, 6 reference edges"));
    assert_eq!(
        svg.lines()
            .filter(|line| line.contains("data-edge-kind=") && line.contains("marker-end="))
            .count(),
        6
    );
    assert!(svg.contains("<circle "));
    for name in ["a", "b", "c"] {
        assert!(svg.contains(&format!(
            "<title>module.root.terraform_data.seed → module.root.terraform_data.{name}</title>"
        )));
        assert!(svg.contains(&format!(
            "<title>module.root.terraform_data.{name} → module.root.terraform_data.aggregate</title>"
        )));
    }
}
#[test]
fn multi_container_fixture_renders_one_card_per_resource_and_subnet_connections() {
    let output = support::run(include_bytes!("../fixtures/multi-container-plan.json"));
    assert!(output.status.success());
    let svg = String::from_utf8(output.stdout).unwrap();
    assert_eq!(svg.matches("<g id=\"resource-").count(), 6);
    assert_eq!(svg.matches("data-edge-kind=\"connection\"").count(), 5);
    assert_eq!(svg.matches("data-edge-kind=\"containment\"").count(), 4);
    assert_eq!(
        svg,
        include_str!("../../examples/multi-container.svg").replace("\r\n", "\n")
    );
}

#[test]
fn explicit_network_scopes_render_as_nested_architecture() {
    let input = include_bytes!("../fixtures/network-scope-plan.json");
    let result = support::run(input);
    assert!(result.status.success());
    let svg = String::from_utf8(result.stdout).unwrap();
    assert!(svg.contains("8 resources (8 cards), 7 relationships"));
    assert_eq!(svg.matches("data-edge-kind=\"containment\"").count(), 7);
    assert_eq!(svg.matches("marker-end=").count(), 0);
}

#[test]
fn rds_subnet_group_fixture_preserves_cards_and_infers_common_scope() {
    let input = include_bytes!("../fixtures/rds-subnet-group-plan.json");
    let svg = render(input);
    assert!(svg.contains("6 resources (6 cards), 9 relationships"));
    assert_eq!(svg.matches("data-edge-kind=\"containment\"").count(), 5);
    assert_eq!(svg.matches("<g id=\"resource-").count(), 6);
}

#[test]
fn mixed_aws_relationships_preserve_unproven_helper_cards_and_actions() {
    let input = include_bytes!("../fixtures/aws-relationships-plan.json");
    let svg = render(input);
    assert!(svg.contains("9 resources (8 cards), 9 relationships"));
    assert_eq!(svg.matches("data-edge-kind=\"association\"").count(), 1);
    assert_eq!(svg.matches("data-edge-kind=\"containment\"").count(), 4);
    assert!(!svg.contains("data-terraform-address=\"aws_lb_target_group_attachment.main\""));
    assert!(svg.contains("data-source-address=\"aws_lb_target_group_attachment.main\""));
    assert!(svg.contains("association; replace: module.root.aws_lb_target_group_attachment.main"));
    assert!(svg.contains("replace (1)"));
    assert!(svg.contains("data-terraform-address=\"aws_route_table_association.main\""));
    assert!(
        svg.contains("data-terraform-address=\"aws_vpc_endpoint_route_table_association.main\"")
    );
    assert!(svg.contains("delete (1)"));
    assert!(svg.contains("create (1)"));
}
