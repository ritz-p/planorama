use serde_json::{Value, json};

const SOURCE: &str = "registry.terraform.io/hashicorp/azurerm";
const SUB: &str = "/subscriptions/00000000-0000-0000-0000-000000000001";
const OTHER: &str = "/subscriptions/00000000-0000-0000-0000-000000000002";

fn resource(address: &str, after: Value) -> Value {
    json!({"address":address,"type":address.split('.').next().unwrap(),"mode":"managed","provider_name":SOURCE,"change":{"actions":["create"],"after":after}})
}

fn render(input: &Value, format: &str) -> String {
    let output =
        super::support::run_with_args(&serde_json::to_vec(input).unwrap(), &["--format", format]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn arm_hierarchy_and_references_keep_distinct_resource_groups() {
    let group = format!("{SUB}/resourceGroups/demo");
    let other = format!("{OTHER}/resourceGroups/demo");
    let mut changes = vec![
        resource("azurerm_subscription.main", json!({"id":SUB})),
        resource(
            "azurerm_resource_group.main",
            json!({"id":group,"name":"demo","location":"eastus"}),
        ),
        resource(
            "azurerm_resource_group.other",
            json!({"id":other,"name":"demo","location":"westus"}),
        ),
        resource(
            "azurerm_virtual_network.main",
            json!({"id":format!("{group}/providers/Microsoft.Network/virtualNetworks/v"),"location":"westus"}),
        ),
        resource("azurerm_virtual_network.pending", json!({})),
        resource(
            "azurerm_virtual_network.masked",
            json!({"id":format!("{group}/providers/Microsoft.Network/virtualNetworks/hidden")}),
        ),
        resource(
            "azurerm_virtual_network.foreign",
            json!({"id":format!("{group}/providers/Microsoft.Network/virtualNetworks/foreign")}),
        ),
        resource(
            "azurerm_virtual_network.unknown_group",
            json!({"resource_group_name":"demo"}),
        ),
    ];
    changes[5]["change"]["after_sensitive"] = json!({"id":true});
    changes[6]["provider_name"] = json!("registry.terraform.io/other/azurerm");
    let mut bindings:Vec<_>=changes.iter().map(|r|json!({"address":r["address"],"type":r["type"],"mode":"managed","provider_config_key":"az"})).collect();
    bindings[4]["expressions"] = json!({"resource_group_name":{"references":["azurerm_resource_group.main.name","azurerm_resource_group.main"]}});
    let input = json!({"format_version":"1.2","resource_changes":changes,"configuration":{"provider_config":{"az":{"full_name":SOURCE}},"root_module":{"resources":bindings}}});
    let diagram: Value = serde_json::from_str(&render(&input, "json")).unwrap();
    let address = |id: &Value| {
        diagram["resources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["identity"] == *id)
            .unwrap()["address"]
            .as_str()
            .unwrap()
    };
    let mut found = diagram["relationships"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["kind"] == "containment")
        .map(|r| (address(&r["from"]), address(&r["to"])))
        .collect::<Vec<_>>();
    found.sort();
    assert_eq!(
        found,
        vec![
            (
                "azurerm_resource_group.main",
                "azurerm_virtual_network.main"
            ),
            (
                "azurerm_resource_group.main",
                "azurerm_virtual_network.pending"
            ),
            ("azurerm_subscription.main", "azurerm_resource_group.main")
        ]
    );
    for format in ["svg", "html"] {
        assert!(render(&input, format).contains("data-container="));
    }
}

#[test]
fn management_group_endpoints_require_unique_ids_in_the_selected_lifecycle() {
    let mg = "/providers/Microsoft.Management/managementGroups/team";
    let mut resources = vec![
        resource("azurerm_management_group.parent", json!({"id":mg})),
        resource(
            "azurerm_subscription.main",
            json!({"subscription_id":&SUB[15..]}),
        ),
        resource(
            "azurerm_management_group_subscription_association.member",
            json!({"management_group_id":mg,"subscription_id":SUB}),
        ),
        resource(
            "azurerm_management_group.replaced",
            json!({"parent_management_group_id":mg}),
        ),
        resource("azurerm_management_group.old", json!({})),
    ];
    resources[3]["change"]["actions"] = json!(["delete", "create"]);
    resources[3]["change"]["before"] = json!({"parent_management_group_id":"/providers/Microsoft.Management/managementGroups/former"});
    resources[4]["change"] = json!({"actions":["delete"],"before":{"id":"/providers/Microsoft.Management/managementGroups/former"},"after":null});
    let input = json!({"format_version":"1.2","resource_changes":resources});
    let diagram: Value = serde_json::from_str(&render(&input, "json")).unwrap();
    let relationships = diagram["relationships"].as_array().unwrap();
    assert_eq!(
        relationships
            .iter()
            .filter(|r| r["kind"] == "connection")
            .count(),
        2
    );
    assert_eq!(
        relationships
            .iter()
            .filter(|r| r["kind"] == "containment")
            .count(),
        1
    );
    for format in ["svg", "html"] {
        let rendered = render(&input, format);
        assert!(rendered.contains("azurerm_management_group_subscription_association.member"));
        assert!(rendered.contains("data-edge-kind=\"connection\""));
    }
}

#[test]
fn cross_alias_membership_uses_an_id_reference_while_group_names_remain_local() {
    let mut changes = vec![
        resource("azurerm_management_group.shared", json!({})),
        resource("azurerm_management_group.child", json!({})),
        resource("azurerm_resource_group.shared", json!({})),
        resource("azurerm_virtual_network.child", json!({})),
        resource("data.azurerm_management_group.read", json!({})),
    ];
    changes[4]["mode"] = json!("data");
    changes[4]["type"] = json!("azurerm_management_group");
    let mut bindings:Vec<_>=changes.iter().enumerate().map(|(i,r)|json!({"address":r["address"],"type":r["type"],"mode":r["mode"],"provider_config_key":if i%2==0 {"shared"} else {"workload"}})).collect();
    bindings[1]["expressions"] =
        json!({"parent_management_group_id":{"references":["azurerm_management_group.shared.id"]}});
    bindings[3]["expressions"] =
        json!({"resource_group_name":{"references":["azurerm_resource_group.shared.name"]}});
    let input = json!({"format_version":"1.2","resource_changes":changes,"configuration":{"provider_config":{"shared":{"full_name":SOURCE,"alias":"s"},"workload":{"full_name":SOURCE,"alias":"w"}},"root_module":{"resources":bindings}}});
    let diagram: Value = serde_json::from_str(&render(&input, "json")).unwrap();
    let edges: Vec<_> = diagram["relationships"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["kind"] == "containment")
        .collect();
    assert_eq!(edges.len(), 1);
    for (side, address) in [
        ("from", "azurerm_management_group.shared"),
        ("to", "azurerm_management_group.child"),
    ] {
        assert!(
            diagram["resources"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["identity"] == edges[0][side] && r["address"] == address)
        );
    }
}

#[test]
fn network_membership_and_nic_endpoints_follow_scoped_subnet_ids() {
    let group = format!("{SUB}/resourceGroups/demo");
    let vnet = format!("{group}/providers/Microsoft.Network/virtualNetworks/main");
    let peer =
        format!("{OTHER}/resourceGroups/demo/providers/Microsoft.Network/virtualNetworks/main");
    let subnet = format!("{vnet}/subnets/work");
    let foreign = format!("{peer}/subnets/work");
    let ip = format!("{group}/providers/Microsoft.Network/publicIPAddresses/main");
    let input = json!({"format_version":"1.2","resource_changes":[
        resource("azurerm_virtual_network.main",json!({"id":vnet})),
        resource("azurerm_virtual_network.peer",json!({"id":peer})),
        resource("azurerm_subnet.work",json!({"id":subnet})),
        resource("azurerm_subnet.foreign",json!({"id":foreign})),
        resource("azurerm_public_ip.main",json!({"id":ip})),
        resource("azurerm_network_interface.nic",json!({"ip_configuration":[{"subnet_id":subnet},{"public_ip_address_id":ip}]})),
        resource("azurerm_virtual_network_peering.link",json!({"id":format!("{vnet}/virtualNetworkPeerings/link"),"remote_virtual_network_id":peer})),
        resource("azurerm_subnet_route_table_association.partial",json!({"subnet_id":subnet})),
    ]});
    let diagram: Value = serde_json::from_str(&render(&input, "json")).unwrap();
    let addr = |id: &Value| {
        diagram["resources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["identity"] == *id)
            .unwrap()["address"]
            .as_str()
            .unwrap()
    };
    let links = diagram["relationships"].as_array().unwrap();
    let has = |from: &str, to: &str, k: &str| {
        links
            .iter()
            .any(|r| r["kind"] == k && addr(&r["from"]) == from && addr(&r["to"]) == to)
    };
    assert!(has(
        "azurerm_virtual_network.main",
        "azurerm_subnet.work",
        "containment"
    ));
    assert!(has(
        "azurerm_subnet.work",
        "azurerm_network_interface.nic",
        "connection"
    ));
    assert!(has(
        "azurerm_public_ip.main",
        "azurerm_network_interface.nic",
        "connection"
    ));
    assert!(!has(
        "azurerm_subnet.foreign",
        "azurerm_network_interface.nic",
        "connection"
    ));
    assert!(has(
        "azurerm_virtual_network_peering.link",
        "azurerm_virtual_network.peer",
        "association"
    ));
    assert!(has(
        "azurerm_subnet.work",
        "azurerm_subnet_route_table_association.partial",
        "connection"
    ));
    for format in ["svg", "html"] {
        let output = render(&input, format);
        assert!(output.contains("data-edge-kind=\"association\""));
        assert!(output.contains("azurerm_network_interface.nic"));
    }
}

#[test]
fn inline_subnets_show_only_names_without_independent_cards_or_masks() {
    let id = format!("{SUB}/resourceGroups/demo/providers/Microsoft.Network/virtualNetworks/vnet");
    let mut vnet = resource(
        "azurerm_virtual_network.v",
        json!({"id":id,"subnet":[{"name":"standalone"},{"name":"inline-demo"},{"name":"sensitive-inline"}]}),
    );
    vnet["change"]["after_sensitive"] = json!({"subnet":[{}, {}, {"name":true}]});
    let input = json!({"format_version":"1.2","resource_changes":[vnet,resource("azurerm_subnet.primary",json!({"id":format!("{id}/subnets/standalone"),"name":"standalone"}))]});
    for format in ["svg", "html"] {
        let output = render(&input, format);
        assert!(output.contains("inline-demo"));
        assert!(!output.contains("sensitive-inline"));
        assert!(!output.contains("Inline subnet: standalone"));
    }
}

fn assert_domain_cards(owner: &str) {
    let inventory = include_str!("../../src/provider/azurerm/resources.tsv");
    let rows: Vec<_> = inventory
        .lines()
        .skip(1)
        .map(|r| r.split('\t').collect::<Vec<_>>())
        .filter(|r| r[2] == owner)
        .collect();
    assert!(!rows.is_empty());
    for r in rows {
        let address = format!("{}.under_test", r[0]);
        let input =
            json!({"format_version":"1.2","resource_changes":[resource(&address,json!({}))]});
        for format in ["svg", "html"] {
            let out = render(&input, format);
            assert_eq!(
                out.matches(&format!("data-terraform-address=\"{address}\""))
                    .count(),
                1,
                "{address} {format}"
            );
            assert!(
                out.contains("data-service-badge=\"true\""),
                "{address} {format}"
            );
        }
    }
}

#[test]
fn core_network_types_have_named_cards_in_both_formats() {
    assert_domain_cards("1901");
}

#[test]
fn gateway_routes_stay_local_and_private_endpoints_use_resource_ids() {
    let gateway = |name: &str, pool: &str| {
        resource(
            name,
            json!({
                "frontend_ip_configuration":[{"name":"front"}],
                "http_listener":[{"name":"listener","frontend_ip_configuration_name":"front"}],
                "request_routing_rule":[{"name":"web","http_listener_name":"listener","backend_address_pool_name":"pool"}],
                "backend_address_pool":[{"name":pool}]
            }),
        )
    };
    let zone =
        format!("{SUB}/resourceGroups/d/providers/Microsoft.Network/privateDnsZones/private.test");
    let ip = format!("{SUB}/resourceGroups/d/providers/Microsoft.Network/publicIPAddresses/ip");
    let input = json!({"format_version":"1.2","resource_changes":[gateway("azurerm_application_gateway.active","pool"),gateway("azurerm_application_gateway.partial","different"),
        resource("azurerm_private_dns_zone.zone",json!({"id":zone})),resource("azurerm_public_ip.ip",json!({"id":ip})),
        resource("azurerm_private_endpoint.endpoint",json!({"private_service_connection":[{"private_connection_resource_id":ip}],
            "private_dns_zone_group":[{"private_dns_zone_ids":[zone]}]}))]});
    for format in ["svg", "html"] {
        let out = render(&input, format);
        assert!(out.contains("front → listener → web → pool"));
        assert!(!out.contains("front → listener → web → different"));
        assert!(out.contains("data-edge-kind=\"association\""));
        assert!(out.contains("data-edge-kind=\"connection\""));
    }
    assert_domain_cards("1902");
}

fn verify_domain_case(fixture: &str) {
    let case: Value = serde_json::from_str(fixture).unwrap();
    let changes: Vec<_> = case["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| resource(r["address"].as_str().unwrap(), r["values"].clone()))
        .collect();
    let input = json!({"format_version":"1.2","resource_changes":changes});
    let diagram: Value = serde_json::from_str(&render(&input, "json")).unwrap();
    let address = |id: &Value| {
        diagram["resources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["identity"] == *id)
            .unwrap()["address"]
            .as_str()
            .unwrap()
    };
    let relationships: std::collections::BTreeSet<_> = diagram["relationships"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["kind"] != "dependency")
        .map(|r| {
            (
                address(&r["from"]),
                address(&r["to"]),
                r["kind"].as_str().unwrap(),
            )
        })
        .collect();
    let expected: std::collections::BTreeSet<_> = case["relationships"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r[0].as_str().unwrap(),
                r[1].as_str().unwrap(),
                r[2].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(relationships, expected);
    for format in ["svg", "html"] {
        let out = render(&input, format);
        for row in &changes {
            assert!(out.contains(&format!(
                "data-terraform-address=\"{}\"",
                row["address"].as_str().unwrap()
            )));
        }
        for &(_, _, kind) in &expected {
            let kind = kind.replace('-', "");
            assert!(out.contains(&format!("data-edge-kind=\"{kind}\"")));
        }
        for value in case["private"].as_array().into_iter().flatten() {
            assert!(!out.contains(value.as_str().unwrap()));
        }
    }
}

#[test]
fn compute_attachments_preserve_independent_scopes() {
    assert_domain_cards("1903");
    verify_domain_case(include_str!("../fixtures/azurerm/compute.json"));
}

#[test]
fn application_hosts_pools_and_slots_follow_verified_parents() {
    assert_domain_cards("1904");
    verify_domain_case(include_str!("../fixtures/azurerm/apps.json"));
}

#[test]
fn storage_ownership_keeps_shared_names_and_protection_targets_separate() {
    assert_domain_cards("1905");
    verify_domain_case(include_str!("../fixtures/azurerm/storage.json"));
}

#[test]
fn databases_keep_server_scope_and_cosmos_api_identity() {
    assert_domain_cards("1906");
    verify_domain_case(include_str!("../fixtures/azurerm/databases.json"));
}

#[test]
fn messaging_distinguishes_source_forwarding_and_external_webhooks() {
    assert_domain_cards("1907");
    verify_domain_case(include_str!("../fixtures/azurerm/messaging.json"));
}

#[test]
fn analytics_preserves_factory_boundaries_and_shared_storage() {
    assert_domain_cards("1908");
    verify_domain_case(include_str!("../fixtures/azurerm/analytics.json"));
}

#[test]
fn rbac_preserves_principal_role_scope_and_secret_boundaries() {
    assert_domain_cards("1909");
    verify_domain_case(include_str!("../fixtures/azurerm/security.json"));
}

#[test]
fn monitoring_distinguishes_sources_destinations_and_alert_actions() {
    assert_domain_cards("1910");
    verify_domain_case(include_str!("../fixtures/azurerm/monitoring.json"));
}

#[test]
fn governance_targets_scopes_without_expanding_template_contents() {
    assert_domain_cards("1911");
    verify_domain_case(include_str!("../fixtures/azurerm/governance.json"));
}

#[test]
fn mixed_states_filters_and_anonymization_preserve_azure_boundaries() {
    let dir = tempfile::tempdir().unwrap();
    let group_id = format!("{SUB}/resourceGroups/hidden");
    let mut group = resource(
        "azurerm_resource_group.private_group",
        json!({"id":group_id}),
    );
    group["change"]["actions"] = json!(["no-op"]);
    let child = resource(
        "azurerm_virtual_network.private_network",
        json!({"id":format!("{group_id}/providers/Microsoft.Network/virtualNetworks/secret")}),
    );
    let mut unchanged = resource("azurerm_virtual_network.unrelated", json!({}));
    unchanged["change"]["actions"] = json!(["no-op"]);
    let mut changes = vec![group, child, unchanged];
    for (ty, provider) in [
        ("aws_s3_bucket", "hashicorp/aws"),
        ("kubernetes_namespace_v1", "hashicorp/kubernetes"),
        ("cloudflare_zone", "cloudflare/cloudflare"),
    ] {
        let mut r = resource(&format!("{ty}.mixed"), json!({}));
        r["provider_name"] = json!(format!("registry.terraform.io/{provider}"));
        changes.push(r);
    }
    let mixed = json!({"format_version":"1.2","resource_changes":changes});
    let secondary = json!({"format_version":"1.2","resource_changes":[resource("azurerm_resource_group.other_state",json!({"id":group_id}))]});
    for (file, plan) in [("main", &mixed), ("other", &secondary)] {
        std::fs::write(dir.path().join(file), serde_json::to_vec(plan).unwrap()).unwrap();
    }
    for format in ["svg", "html"] {
        let call = |extra: &[&str]| {
            let out = std::process::Command::new(env!("CARGO_BIN_EXE_planorama"))
                .args([
                    "--state",
                    &format!("one={}", dir.path().join("main").display()),
                    "--state",
                    &format!("two={}", dir.path().join("other").display()),
                    "--format",
                    format,
                    "-o",
                    "-",
                ])
                .args(extra)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap()
        };
        let full = call(&[]);
        assert!(full.contains("azurerm_resource_group.other_state"));
        for ty in [
            "aws_s3_bucket",
            "kubernetes_namespace_v1",
            "cloudflare_zone",
        ] {
            assert!(full.contains(&format!("{ty}.mixed")));
        }
        assert_eq!(full.matches("data-edge-kind=\"containment\"").count(), 1);
        let changed = call(&["--changed-only"]);
        assert!(
            changed.contains("data-terraform-address=\"azurerm_virtual_network.private_network\"")
        );
        assert!(!changed.contains("data-terraform-address=\"azurerm_virtual_network.unrelated\""));
        let anonymous = call(&["--anonymize"]);
        assert!(!anonymous.contains("private_network") && !anonymous.contains("private_group"));
    }
}

#[test]
fn explicit_azure_parents_and_endpoints_match_scoped_cases() {
    let cases: Value =
        serde_json::from_str(include_str!("../fixtures/azurerm/reference-cases.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let mut changes = Vec::new();
        let mut config = Vec::new();
        for row in case["resources"].as_array().unwrap() {
            let address = row["address"].as_str().unwrap();
            let mut change = resource(address, row["values"].clone());
            if let Some(actions) = row["actions"].as_array() {
                change["change"]["actions"] = json!(actions);
                change["change"]["before"] = row["values"].clone();
                if actions == &[json!("delete")] {
                    change["change"]["after"] = Value::Null;
                }
            }
            if let Some(fields) = row["change"].as_object() {
                for (key, value) in fields {
                    change["change"][key] = value.clone();
                }
            }
            if let Some(module) = row["module_address"].as_str() {
                change["module_address"] = json!(module);
                change["type"] = json!(address.rsplit('.').nth(1).unwrap());
            }
            config.push(json!({"address":address,"type":change["type"],"mode":"managed","provider_config_key":"azure","expressions":row["expressions"]}));
            changes.push(change);
        }
        let root = case
            .get("root_module")
            .cloned()
            .unwrap_or_else(|| json!({"resources":config}));
        let plan = json!({"format_version":"1.2","resource_changes":changes,"planned_values":case["planned_values"],"configuration":{"provider_config":{"azure":{"full_name":SOURCE}},"root_module":root}});
        let graph: Value = serde_json::from_str(&render(&plan, "json")).unwrap();
        let address = |id: &Value| {
            graph["resources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|n| &n["identity"] == id)
                .unwrap()["address"]
                .as_str()
                .unwrap()
        };
        let mut actual = graph["relationships"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] != "dependency")
            .map(|e| {
                [
                    address(&e["from"]),
                    address(&e["to"]),
                    e["kind"].as_str().unwrap(),
                ]
            })
            .collect::<Vec<_>>();
        let mut expected = case["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                [
                    e[0].as_str().unwrap(),
                    e[1].as_str().unwrap(),
                    e[2].as_str().unwrap(),
                ]
            })
            .collect::<Vec<_>>();
        actual.sort();
        expected.sort();
        assert_eq!(actual, expected, "{}", case["name"]);
        if let Some(notes) = case["notes"].as_array() {
            let svg = render(&plan, "svg");
            let document = roxmltree::Document::parse(&svg).unwrap();
            let mut actual: Vec<_> = document
                .descendants()
                .filter(|n| n.has_tag_name("text"))
                .filter_map(|n| n.text()?.strip_prefix("Load balancer frontend: "))
                .collect();
            let mut expected: Vec<_> = notes.iter().map(|v| v.as_str().unwrap()).collect();
            actual.sort_unstable();
            expected.sort_unstable();
            assert_eq!(actual, expected, "{}", case["name"]);
        }
    }
}
