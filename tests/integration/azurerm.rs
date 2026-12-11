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
            config.push(json!({"address":address,"type":change["type"],"mode":"managed","provider_config_key":"azure","expressions":row["expressions"]}));
            changes.push(change);
        }
        let plan = json!({"format_version":"1.2","resource_changes":changes,"configuration":{"provider_config":{"azure":{"full_name":SOURCE}},"root_module":{"resources":config}}});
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
            for note in notes {
                assert!(
                    svg.contains(&format!(
                        "Load balancer frontend: {}",
                        note.as_str().unwrap()
                    )),
                    "{}",
                    case["name"]
                );
            }
        }
    }
}
