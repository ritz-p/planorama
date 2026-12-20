use super::*;
use crate::model::{EdgeKind, Placement, ResourceRole};
use serde_json::{Value, json};

fn sample(source: &str, ty: &str, path: &str, endpoint: &str) -> Value {
    let data = endpoint.starts_with("data.");
    let endpoint = endpoint.strip_prefix("data.").unwrap_or(endpoint);
    let address = format!(
        "{}{}.private_endpoint",
        if data { "data." } else { "" },
        endpoint
    );
    let consumer = format!("{ty}.private_consumer");
    let key = if endpoint == "proxmox_node_config" {
        "node_name"
    } else {
        "id"
    };
    let mut expression = json!({"references":[format!("{address}.{key}"),address]});
    for part in path.split('.').rev() {
        expression = if part == path.split('.').next().unwrap() {
            json!({(part):expression})
        } else {
            json!([{(part):expression}])
        };
    }
    json!({
        "format_version":"1.2",
        "resource_changes":[
            {"address":address,"mode":if data {"data"} else {"managed"},"type":endpoint,
             "name":"private_endpoint","provider_name":source,
             "change":{"actions":[if data {"read"} else {"create"}],"after":{},"after_unknown":{"id":true}}},
            {"address":consumer,"mode":"managed","type":ty,"name":"private_consumer","provider_name":source,
             "change":{"actions":["create"],"after":{"sensitive_field":"NEVER_DISPLAY"},"after_sensitive":{"sensitive_field":true}}}
        ],
        "configuration":{"root_module":{"resources":[{"address":consumer,"mode":"managed","type":ty,
            "name":"private_consumer","expressions":expression}]}}
    })
}

fn check_catalog(entries: &[Provider], expected: &[(&str, usize, usize)]) {
    assert_eq!(entries.len(), expected.len());
    for (entry, &(key, types, roles)) in entries.iter().zip(expected) {
        let provider = ProviderIdentity::from_source(key);
        assert_eq!(provider.source(), Some(entry.source));
        assert_eq!(entry.types.len(), types);
        assert_eq!(entry.roles.len(), roles);
        assert!(entry.types.windows(2).all(|p| p[0] < p[1]));
        for &ty in entry.types {
            assert_eq!(
                service(&provider, EntityMode::Managed, ty),
                Some(entry.service)
            );
            assert_eq!(service(&provider, EntityMode::Data, ty), None);
            assert_eq!(
                service(&ProviderIdentity::inferred(ty), EntityMode::Managed, ty),
                None
            );
            assert_eq!(
                service(
                    &ProviderIdentity::from_source(&format!("example.test/{key}")),
                    EntityMode::Managed,
                    ty
                ),
                None
            );
            assert_eq!(
                service(&provider, EntityMode::Managed, &format!("{ty}_future")),
                None
            );
        }
        let mut seen = std::collections::BTreeSet::new();
        for &(ty, path, endpoint, label) in entry.roles {
            assert!(seen.insert((ty, path, endpoint)));
            assert!(entry.types.contains(&ty));
            assert!(entry.types.contains(&endpoint) || endpoint.starts_with("data."));
            let input = sample(key, ty, path, endpoint).to_string();
            let plan = crate::plan::parse(&input).unwrap();
            let graph = crate::semantic::transform(&plan);
            let node = graph
                .nodes
                .iter()
                .find(|n| n.mode == EntityMode::Managed && n.resource_type == ty)
                .unwrap();
            assert_eq!(
                (node.role, node.placement),
                (ResourceRole::Node, Placement::Spatial)
            );
            assert!(
                node.references.iter().any(|r| r.label == label
                    && r.attribute == path
                    && r.show_spatial
                    && r.targets.len() == 1),
                "{ty}.{path} -> {endpoint}: {:?}",
                node.references
            );
            assert!(
                graph
                    .relationships
                    .iter()
                    .any(|r| if containment::PARENTS.contains(&(ty, path)) {
                        r.kind == EdgeKind::Containment && r.inferred
                    } else {
                        r.kind == EdgeKind::Dependency && !r.inferred
                    }),
                "{ty}.{path}"
            );
            for format in [crate::OutputFormat::Svg, crate::OutputFormat::Html] {
                let rendered = crate::generate(
                    &input,
                    &crate::Options {
                        format,
                        ..Default::default()
                    },
                )
                .unwrap()
                .content;
                assert!(rendered.contains(entry.service), "{ty}");
                assert!(
                    rendered.contains(&format!("{label}:")),
                    "{ty}.{path} {label}"
                );
                assert!(!rendered.contains("NEVER_DISPLAY"));
                let anonymous = crate::generate(
                    &input,
                    &crate::Options {
                        format,
                        anonymize: true,
                        ..Default::default()
                    },
                )
                .unwrap()
                .content;
                for hidden in ["private_consumer", "private_endpoint", "NEVER_DISPLAY"] {
                    assert!(!anonymous.contains(hidden), "{ty}.{path} {hidden}");
                }
            }
        }
    }
}

#[test]
fn reject_unverified_provider_roles() {
    let mut input = sample(
        "digitalocean/digitalocean",
        "digitalocean_loadbalancer",
        "droplet_ids",
        "digitalocean_droplet",
    );
    let has_role = |v: &Value| {
        let plan = crate::plan::parse(&v.to_string()).unwrap();
        crate::semantic::transform(&plan)
            .nodes
            .iter()
            .any(|n| n.references.iter().any(|r| r.label == "LB targets"))
    };
    assert!(has_role(&input));
    for (field, wrong) in [
        ("provider_name", "example.test/digitalocean/digitalocean"),
        ("mode", "data"),
        ("type", "digitalocean_vpc"),
    ] {
        let mut changed = input.clone();
        changed["resource_changes"][0][field] = json!(wrong);
        assert!(!has_role(&changed));
    }
    let mut plan = crate::plan::parse(&input.to_string()).unwrap();
    let mut reference = plan
        .attributes
        .iter()
        .find(|r| r.attribute == "droplet_ids")
        .unwrap()
        .clone();
    reference.complete = false;
    assert!(reference_role(&plan, &reference).is_none());
    reference.complete = true;
    reference.sources.push(reference.target);
    assert!(reference_role(&plan, &reference).is_none());
    plan.nodes[reference.target].mode = EntityMode::Data;
    reference.sources.pop();
    assert!(reference_role(&plan, &reference).is_none());
    input["configuration"]["root_module"]["resources"][0]["expressions"]["droplet_ids"] =
        json!({"constant_value":["digitalocean_droplet.private_endpoint"]});
    assert!(!has_role(&input));
    assert!(
        crate::semantic::transform(&crate::plan::parse(&input.to_string()).unwrap())
            .relationships
            .is_empty()
    );
}

#[test]
fn platforms_catalog_and_references() {
    check_catalog(
        platforms::PROVIDERS,
        &[
            ("digitalocean/digitalocean", 34, 11),
            ("hetznercloud/hcloud", 24, 10),
            ("bpg/proxmox", 34, 15),
            ("cloudstack/cloudstack", 28, 9),
            ("vultr/vultr", 20, 7),
            ("linode/linode", 23, 9),
            ("tailscale/tailscale", 20, 5),
            ("hashicorp/vault", 24, 9),
            ("gitlabhq/gitlab", 23, 9),
            ("grafana/grafana", 18, 7),
            ("mongodb/mongodbatlas", 16, 8),
            ("confluentinc/confluent", 17, 9),
        ],
    );
}

#[test]
fn infrastructure_catalog_and_references() {
    check_catalog(
        infrastructure::PROVIDERS,
        &[
            ("oracle/oci", 32, 14),
            ("kreuzwerker/docker", 12, 9),
            ("terraform-provider-openstack/openstack", 23, 12),
            ("vmware/vsphere", 21, 15),
            ("aliyun/alicloud", 27, 11),
            ("integrations/github", 25, 10),
            ("datadog/datadog", 23, 7),
            ("snowflakedb/snowflake", 23, 16),
        ],
    );
}

#[test]
fn vsphere_legacy_source_preserves_roles_without_mixing_sources() {
    let mut input = sample(
        "hashicorp/vsphere",
        "vsphere_virtual_machine",
        "datastore_id",
        "vsphere_nas_datastore",
    );
    let has_datastore = |input: &Value| {
        let plan = crate::plan::parse(&input.to_string()).unwrap();
        let graph = crate::semantic::transform(&plan);
        graph.nodes.iter().any(|n| {
            n.references
                .iter()
                .any(|r| r.show_spatial && r.label == "Datastore")
        })
    };
    assert!(has_datastore(&input));
    input["resource_changes"][0]["provider_name"] = json!("vmware/vsphere");
    assert!(!has_datastore(&input));
    input["resource_changes"][1]["provider_name"] = json!("vmware/vsphere");
    assert!(has_datastore(&input));
}

#[test]
fn mixed_platform_boundaries_and_provider_links() {
    let mut input: Value =
        serde_json::from_str(include_str!("../fixtures/mixed-platforms-plan.json")).unwrap();
    let graph = crate::semantic::transform(&crate::plan::parse(&input.to_string()).unwrap());
    assert_eq!(
        graph
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::Containment)
            .count(),
        4
    );
    assert_eq!(
        graph
            .relationships
            .iter()
            .filter(|r| r.kind == EdgeKind::Containment
                && matches!(
                    r.provenance.as_slice(),
                    [crate::model::RelationshipProvenance::Reference { .. }]
                ))
            .count(),
        4
    );
    assert_eq!(
        graph
            .nodes
            .iter()
            .flat_map(|n| &n.references)
            .filter(|r| r.label == "Cross-provider ref")
            .count(),
        2
    );
    for format in [crate::OutputFormat::Svg, crate::OutputFormat::Html] {
        let result = crate::generate(
            &input.to_string(),
            &crate::Options {
                format,
                anonymize: true,
                ..Default::default()
            },
        )
        .unwrap()
        .content;
        assert!(result.contains("data-provider-mark"));
        assert!(result.contains("Cross-provider ref"));
        assert!(!result.contains("digitalocean_droplet.web"));
    }
    for wrong in [
        json!({"constant_value":"private"}),
        json!({"references":["digitalocean_vpc.private.name","digitalocean_vpc.private"]}),
    ] {
        input["configuration"]["root_module"]["resources"][1]["expressions"]["vpc_uuid"] = wrong;
        let graph = crate::semantic::transform(&crate::plan::parse(&input.to_string()).unwrap());
        assert!(!graph.edges.iter().any(|e| e.kind == EdgeKind::Containment
            && graph.nodes[e.to].resource_type == "digitalocean_droplet"));
    }
}

#[test]
fn boundary_identifiers_use_the_applicable_snapshot() {
    for (source, child, path, parent, key) in [
        (
            "digitalocean/digitalocean",
            "digitalocean_droplet",
            "vpc_uuid",
            "digitalocean_vpc",
            "id",
        ),
        (
            "oracle/oci",
            "oci_core_instance",
            "create_vnic_details.subnet_id",
            "oci_core_subnet",
            "id",
        ),
        (
            "bpg/proxmox",
            "proxmox_virtual_environment_vm",
            "node_name",
            "proxmox_node_config",
            "node_name",
        ),
    ] {
        for (action, snapshot) in [("update", "after"), ("delete", "before")] {
            let mut input = sample(source, child, path, parent);
            for change in input["resource_changes"].as_array_mut().unwrap() {
                change["change"] = json!({"actions":[action]});
            }
            input["resource_changes"][0]["change"][snapshot] = json!({(key):"main"});
            for (actual, matches) in [("another", false), ("main", true)] {
                let value = if path.contains('.') {
                    json!({"create_vnic_details":[{"subnet_id":actual}]})
                } else {
                    json!({(path):actual})
                };
                input["resource_changes"][1]["change"][snapshot] = value;
                let graph =
                    crate::semantic::transform(&crate::plan::parse(&input.to_string()).unwrap());
                assert_eq!(
                    graph.edges.iter().any(|e| e.kind == EdgeKind::Containment),
                    matches,
                    "{child} {action} {actual}"
                );
                if !matches {
                    assert!(graph.edges.iter().any(|e| e.kind == EdgeKind::Dependency));
                }
            }
        }
    }
}

#[test]
fn proxmox_boundary_requires_compatible_configuration() {
    let mut input = sample(
        "bpg/proxmox",
        "proxmox_virtual_environment_vm",
        "node_name",
        "proxmox_node_config",
    );
    input["configuration"]["provider_config"] = json!({
        "proxmox.a":{"full_name":"registry.terraform.io/bpg/proxmox","alias":"a"},
        "proxmox.b":{"full_name":"registry.terraform.io/bpg/proxmox","alias":"b"}
    });
    for row in input["resource_changes"].as_array_mut().unwrap() {
        row["change"]["after"]["node_name"] = json!("node1");
    }
    let resources = &mut input["configuration"]["root_module"]["resources"];
    resources[0]["provider_config_key"] = json!("proxmox.a");
    resources.as_array_mut().unwrap().push(json!({"address":"proxmox_node_config.private_endpoint","type":"proxmox_node_config","mode":"managed"}));
    for (config, matched) in [("proxmox.a", true), ("proxmox.b", false)] {
        input["configuration"]["root_module"]["resources"][1]["provider_config_key"] =
            json!(config);
        let graph = crate::semantic::transform(&crate::plan::parse(&input.to_string()).unwrap());
        assert_eq!(
            graph.edges.iter().any(|e| e.kind == EdgeKind::Containment),
            matched
        );
        assert_eq!(
            graph.edges.iter().any(|e| e.kind == EdgeKind::Dependency),
            !matched
        );
    }
}
