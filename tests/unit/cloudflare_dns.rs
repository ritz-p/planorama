use crate::{plan, semantic};
use serde_json::{Value, json};
const FIXTURE: &str = include_str!("../fixtures/cloudflare-dns-plan.json");
fn fixture() -> Value {
    serde_json::from_str(FIXTURE).unwrap()
}
fn graph(v: &Value) -> crate::model::ArchitectureGraph {
    semantic::transform(&plan::parse(&v.to_string()).unwrap())
}
fn linked(v: &Value, address: &str) -> bool {
    linked_in(&graph(v), address)
}
fn linked_in(graph: &crate::model::ArchitectureGraph, address: &str) -> bool {
    graph
        .nodes
        .iter()
        .find(|n| n.address == address)
        .unwrap()
        .references
        .iter()
        .any(|r| r.kind == crate::model::ReferenceKind::Membership && r.complete)
}
#[test]
fn zones_are_administrative_references_without_physical_containment() {
    let v = fixture();
    let g = graph(&v);
    for i in [1, 2, 3, 5] {
        assert!(linked_in(
            &g,
            v["resource_changes"][i]["address"].as_str().unwrap()
        ));
    }
    assert_eq!(g.nodes.len(), 6);
    assert!(
        g.edges
            .iter()
            .all(|e| e.kind == crate::model::EdgeKind::Dependency)
    );
    let record = g
        .nodes
        .iter()
        .find(|n| n.address == "cloudflare_dns_record.www")
        .unwrap();
    assert_eq!(
        record
            .entity
            .cloudflare_scope
            .as_ref()
            .unwrap()
            .account
            .as_deref(),
        Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(record.placement, crate::model::Placement::Logical);
    assert!(record.member_owner.is_none());
    assert!(!format!("{g:?}").contains("PRIVATE_"));
}
#[test]
fn dns_membership_requires_exact_current_unmasked_identity_and_provenance() {
    let address = "cloudflare_dns_record.www";
    for (path, value) in [
        (
            "/resource_changes/1/provider_name",
            json!("example/cloudflare"),
        ),
        (
            "/resource_changes/1/change/after/id",
            json!("BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB"),
        ),
        (
            "/resource_changes/1/change/after/id",
            json!("ffffffffffffffffffffffffffffffff"),
        ),
        ("/resource_changes/1/change/after_unknown/id", json!(true)),
        (
            "/resource_changes/2/change/after_sensitive/zone_id",
            json!(true),
        ),
        ("/resource_changes/1/change/actions", json!(["delete"])),
        (
            "/configuration/root_module/resources/2/expressions/zone_id/references",
            json!(["cloudflare_zone.example.name"]),
        ),
        (
            "/configuration/root_module/resources/2/expressions/zone_id/references",
            json!(["cloudflare_zone.example.id", "cloudflare_zone.other.id"]),
        ),
        (
            "/configuration/root_module/resources/2/expressions/zone_id/references",
            json!([]),
        ),
    ] {
        let mut v = fixture();
        let (parent, field) = path.rsplit_once('/').unwrap();
        v.pointer_mut(parent).unwrap()[field] = value;
        assert!(!linked(&v, address), "{path}");
    }
}
#[test]
fn duplicate_current_ids_fail_but_deposed_instances_do_not_claim_membership() {
    let mut v = fixture();
    let mut duplicate = v["resource_changes"][1].clone();
    duplicate["address"] = json!("cloudflare_zone.duplicate");
    v["resource_changes"]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    assert!(!linked(&v, "cloudflare_dns_record.www"));
    v["resource_changes"][6]["deposed"] = json!("old");
    v["resource_changes"][6]["change"]["actions"] = json!(["delete"]);
    assert!(linked(&v, "cloudflare_dns_record.www"));
    let g = graph(&v);
    assert_eq!(g.nodes.len(), 7);
}
#[test]
fn singleton_zone_data_uses_id_but_list_data_is_not_an_owner() {
    let mut v = fixture();
    for collection in ["resource_changes", "configuration/root_module/resources"] {
        let row = v.pointer_mut(&format!("/{collection}/1")).unwrap();
        row["address"] = json!("data.cloudflare_zone.example");
        row["mode"] = json!("data");
    }
    v["configuration"]["root_module"]["resources"][1]["expressions"] =
        json!({"zone_id": {"constant_value": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}});
    v["resource_changes"][1]["change"]["actions"] = json!(["read"]);
    v["resource_changes"][1]["change"]["after"]["zone_id"] =
        json!("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    v["configuration"]["root_module"]["resources"][2]["expressions"]["zone_id"]["references"] =
        json!(["data.cloudflare_zone.example.id"]);
    assert!(linked(&v, "cloudflare_dns_record.www"));
    v["configuration"]["root_module"]["resources"][2]["expressions"]["zone_id"]["references"] =
        json!(["data.cloudflare_zone.example.zone_id"]);
    assert!(linked(&v, "cloudflare_dns_record.www"));
    v["resource_changes"][1]["type"] = json!("cloudflare_zones");
    assert!(!linked(&v, "cloudflare_dns_record.www"));
}

#[test]
fn record_changes_moves_deposed_and_named_states_remain_independent() {
    let mut v = fixture();
    v["resource_changes"][2]["change"]["actions"] = json!(["delete", "create"]);
    v["resource_changes"][2]["previous_address"] = json!("cloudflare_dns_record.old");
    let mut old = v["resource_changes"][2].clone();
    old["deposed"] = json!("old");
    old["change"]["actions"] = json!(["delete"]);
    old["change"]["after"] = Value::Null;
    v["resource_changes"].as_array_mut().unwrap().push(old);
    let inputs = ["first", "second"].map(|state| crate::model::PlanInput {
        state_id: crate::model::StateId::new(state).unwrap(),
        plan_json: v.to_string(),
    });
    let plans = plan::parse_inputs(inputs.into()).unwrap();
    assert_eq!(plans.states.len(), 2);
    for plan in plans.states.values() {
        let g = semantic::transform(plan);
        let records: Vec<_> = g
            .nodes
            .iter()
            .filter(|n| n.address == "cloudflare_dns_record.www")
            .collect();
        assert_eq!(records.len(), 2);
        let current = records.iter().find(|n| n.deposed_key.is_none()).unwrap();
        assert_eq!(current.action, crate::model::Action::Replace);
        assert_eq!(
            current.previous_address.as_deref(),
            Some("cloudflare_dns_record.old")
        );
        assert!(
            current
                .references
                .iter()
                .any(|r| r.kind == crate::model::ReferenceKind::Membership && r.complete)
        );
        assert!(
            records
                .iter()
                .find(|n| n.deposed_key.is_some())
                .unwrap()
                .references
                .is_empty()
        );
    }
}

#[test]
fn singleton_zone_data_checks_both_identity_fields_for_each_output() {
    for output in ["id", "zone_id"] {
        let mut base = fixture();
        for collection in ["resource_changes", "configuration/root_module/resources"] {
            let row = base.pointer_mut(&format!("/{collection}/1")).unwrap();
            row["address"] = json!("data.cloudflare_zone.example");
            row["mode"] = json!("data");
        }
        base["resource_changes"][1]["change"]["after"]["zone_id"] =
            json!("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        base["configuration"]["root_module"]["resources"][1]["expressions"] = json!({});
        base["configuration"]["root_module"]["resources"][2]["expressions"]["zone_id"]["references"] =
            json!([format!("data.cloudflare_zone.example.{output}")]);
        assert!(linked(&base, "cloudflare_dns_record.www"));
        for field in ["id", "zone_id"] {
            for (section, value) in [
                ("after", json!("ffffffffffffffffffffffffffffffff")),
                ("after", Value::Null),
                ("after_unknown", json!(true)),
                ("after_sensitive", json!(true)),
            ] {
                let mut v = base.clone();
                v["resource_changes"][1]["change"][section][field] = value;
                assert!(
                    !linked(&v, "cloudflare_dns_record.www"),
                    "{output}/{section}/{field}"
                );
                let g = graph(&v);
                let record = g
                    .nodes
                    .iter()
                    .find(|n| n.address == "cloudflare_dns_record.www")
                    .unwrap();
                assert!(
                    record
                        .entity
                        .cloudflare_scope
                        .as_ref()
                        .unwrap()
                        .account
                        .is_none()
                );
            }
        }
    }
}

fn domain_fixture() -> Value {
    serde_json::from_str(include_str!(
        "../fixtures/cloudflare-applications-plan.json"
    ))
    .unwrap()
}
fn domain_zone(v: &Value) -> bool {
    graph(v)
        .nodes
        .iter()
        .find(|n| n.address == "cloudflare_workers_custom_domain.legacy")
        .unwrap()
        .references
        .iter()
        .any(|r| r.attribute == "zone_id" && r.complete)
}
#[test]
fn custom_domain_zone_and_worker_are_independent() {
    let v = domain_fixture();
    let g = graph(&v);
    let domain = g
        .nodes
        .iter()
        .find(|n| n.address == "cloudflare_workers_custom_domain.legacy")
        .unwrap();
    assert_eq!(
        domain
            .references
            .iter()
            .filter(|r| r.attribute == "zone_id" && r.complete)
            .count(),
        1
    );
    assert!(
        domain
            .references
            .iter()
            .any(|r| r.attribute == "service" && r.complete)
    );
    assert_eq!(domain.placement, crate::model::Placement::Logical);
    assert!(domain.member_owner.is_none());
    for (path, value) in [
        (
            "/resource_changes/10/change/after/account_id",
            json!("ffffffffffffffffffffffffffffffff"),
        ),
        (
            "/resource_changes/10/change/after_unknown/account_id",
            json!(true),
        ),
        (
            "/resource_changes/10/change/after_sensitive/account_id",
            json!(true),
        ),
        ("/resource_changes/10/change/after/zone_id", Value::Null),
        (
            "/resource_changes/10/change/after_unknown/zone_id",
            json!(true),
        ),
        (
            "/resource_changes/10/change/after_sensitive/zone_id",
            json!(true),
        ),
        (
            "/resource_changes/1/change/after_unknown/account",
            json!(true),
        ),
        ("/resource_changes/1/change/after_sensitive/id", json!(true)),
        ("/resource_changes/1/change/actions", json!(["delete"])),
        ("/resource_changes/10/mode", json!("data")),
        (
            "/configuration/root_module/resources/10/expressions/zone_id/references",
            json!([]),
        ),
        (
            "/configuration/root_module/resources/10/expressions/zone_id/references",
            json!(["cloudflare_zone.example.name"]),
        ),
    ] {
        let mut v = domain_fixture();
        let (parent, key) = path.rsplit_once('/').unwrap();
        v.pointer_mut(parent).unwrap()[key] = value;
        assert!(!domain_zone(&v), "{path}");
    }
    let mut v = domain_fixture();
    v["configuration"]["root_module"]["resources"][10]["expressions"]["zone_id"] =
        json!({"constant_value":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"});
    assert!(!domain_zone(&v));
    assert!(
        graph(&v)
            .nodes
            .iter()
            .find(|n| n.address == "cloudflare_workers_custom_domain.legacy")
            .unwrap()
            .references
            .iter()
            .any(|r| r.attribute == "service" && r.complete)
    );
}
#[test]
fn custom_domain_zone_data_and_ambiguity() {
    let mut v = domain_fixture();
    let mut duplicate = v["resource_changes"][1].clone();
    duplicate["address"] = json!("cloudflare_zone.duplicate");
    v["resource_changes"]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    assert!(!domain_zone(&v));
    v["resource_changes"][18]["deposed"] = json!("old");
    assert!(domain_zone(&v));
    let mut v = domain_fixture();
    for collection in ["resource_changes", "configuration/root_module/resources"] {
        let row = v.pointer_mut(&format!("/{collection}/1")).unwrap();
        row["address"] = json!("data.cloudflare_zone.example");
        row["mode"] = json!("data");
    }
    v["resource_changes"][1]["change"]["after"]["zone_id"] =
        json!("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    v["configuration"]["root_module"]["resources"][10]["expressions"]["zone_id"]["references"] =
        json!(["data.cloudflare_zone.example.zone_id"]);
    assert!(domain_zone(&v));
    v["resource_changes"][1]["change"]["after"]["id"] = json!("ffffffffffffffffffffffffffffffff");
    assert!(!domain_zone(&v));
}

#[test]
fn imported_literal_values_never_become_verified_zone_or_worker_links() {
    let mut v = domain_fixture();
    for (index, fields) in [
        (9, vec!["zone_id", "script"]),
        (10, vec!["zone_id", "service"]),
    ] {
        for field in fields {
            let value = v["resource_changes"][index]["change"]["after"][field].clone();
            v["configuration"]["root_module"]["resources"][index]["expressions"][field] =
                json!({"constant_value": value});
        }
    }
    for state in ["imported-a", "imported-b"] {
        let plans = plan::parse_inputs(vec![crate::model::PlanInput {
            state_id: crate::model::StateId::new(state).unwrap(),
            plan_json: v.to_string(),
        }])
        .unwrap();
        for plan in plans.states.values() {
            let g = semantic::transform(plan);
            for index in [9, 10] {
                let node = g
                    .nodes
                    .iter()
                    .find(|n| n.address == v["resource_changes"][index]["address"])
                    .unwrap();
                assert!(!node.references.iter().any(|r| r.complete
                    && matches!(r.attribute.as_str(), "zone_id" | "script" | "service")));
            }
        }
    }
    assert!(domain_zone(&domain_fixture()));
}

#[test]
fn legacy_records_and_other_sources_do_not_inherit_dns_membership() {
    assert!(linked(&fixture(), "cloudflare_dns_record.www"));
    for (kind, source) in [
        (
            "cloudflare_record",
            "registry.terraform.io/cloudflare/cloudflare",
        ),
        (
            "cloudflare_dns_record",
            "registry.terraform.io/example/cloudflare",
        ),
    ] {
        let address = format!("{kind}.www");
        let mut plan = fixture();
        for path in [
            "/resource_changes/2",
            "/configuration/root_module/resources/2",
        ] {
            let row = plan.pointer_mut(path).unwrap();
            row["type"] = json!(kind);
            row["address"] = json!(address);
        }
        plan["resource_changes"][2]["provider_name"] = json!(source);
        assert!(!linked(&plan, &address));
    }
}
