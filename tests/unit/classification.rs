use super::*;

#[test]
fn identities_require_exact_aws_types_and_keep_logical_placement() {
    use crate::model::{Placement, ProviderIdentity};
    for resource_type in [
        "aws_iam_role",
        "aws_iam_user",
        "aws_iam_group",
        "aws_iam_openid_connect_provider",
        "aws_iam_saml_provider",
    ] {
        let input = serde_json::json!({"format_version":"1.2", "resource_changes": [
            {"address":format!("{resource_type}.managed"), "type":resource_type},
            {"address":format!("data.{resource_type}.data"), "type":resource_type, "mode":"data"},
            {"address":format!("{resource_type}.managed"), "type":resource_type, "deposed":"old", "change":{"actions":["delete"]}},
            {"address":format!("{resource_type}.foreign"), "type":resource_type, "provider_name":"example.com/foreign/aws"},
            {"address":format!("{resource_type}_future.unknown"), "type":format!("{resource_type}_future")}
        ]});
        let graph = crate::semantic::transform(&crate::plan::parse(&input.to_string()).unwrap());
        assert_eq!(graph.nodes.len(), 5);
        assert_eq!(graph.coverage.selected.resources, 5);
        for node in &graph.nodes {
            if node.address.ends_with(".foreign") || node.address.ends_with(".unknown") {
                assert_eq!(node.role, ResourceRole::Unknown);
                assert_eq!(node.placement, Placement::Unresolved);
            } else {
                assert_eq!(node.role, ResourceRole::Identity);
                assert_eq!(node.placement, Placement::Logical);
            }
        }
        assert!(graph.edges.is_empty());
        assert_eq!(
            classify(&ProviderIdentity::inferred(resource_type), resource_type),
            ResourceRole::Identity
        );
    }
    for resource_type in [
        "aws_iam_policy",
        "aws_iam_role_policy",
        "aws_iam_user_policy",
        "aws_iam_group_policy",
        "aws_iam_instance_profile",
    ] {
        assert_eq!(
            classify(&ProviderIdentity::inferred(resource_type), resource_type),
            ResourceRole::Policy
        );
    }
    for resource_type in [
        "aws_iam_group_membership",
        "aws_iam_user_group_membership",
        "aws_iam_role_policy_attachment",
        "aws_iam_user_policy_attachment",
        "aws_iam_group_policy_attachment",
    ] {
        assert_eq!(
            classify(&ProviderIdentity::inferred(resource_type), resource_type),
            ResourceRole::Association
        );
    }
}

#[test]
fn dispatches_aws_and_preserves_unknown_provider_types() {
    assert_eq!(
        classify(
            &crate::model::ProviderIdentity::inferred("aws_vpc"),
            "aws_vpc"
        ),
        ResourceRole::Container
    );
    for resource_type in [
        "azurerm_virtual_network",
        "terraform_data",
        "custom_aws_vpc",
        "vpc",
        "aws_unknown",
        "",
    ] {
        assert_eq!(
            classify(
                &crate::model::ProviderIdentity::inferred(resource_type),
                resource_type
            ),
            ResourceRole::Unknown
        );
    }
}

#[test]
fn additional_services_require_explicit_managed_types() {
    use crate::model::{EntityMode, ProviderIdentity};
    use crate::provider::additional::service;
    for (source, ty, expected) in [
        ("hashicorp/helm", "helm_release", "Helm"),
        ("integrations/github", "github_repository", "GitHub"),
        ("integrations/github", "github_branch", "GitHub"),
        ("integrations/github", "github_team", "GitHub"),
        ("integrations/github", "github_repository_file", "GitHub"),
        ("integrations/github", "github_team_repository", "GitHub"),
        ("integrations/github", "github_team_membership", "GitHub"),
        ("integrations/github", "github_branch_protection", "GitHub"),
        ("datadog/datadog", "datadog_monitor", "Datadog"),
        ("datadog/datadog", "datadog_dashboard", "Datadog"),
        ("datadog/datadog", "datadog_synthetics_test", "Datadog"),
        (
            "datadog/datadog",
            "datadog_service_level_objective",
            "Datadog",
        ),
        ("snowflakedb/snowflake", "snowflake_database", "Snowflake"),
        ("snowflakedb/snowflake", "snowflake_schema", "Snowflake"),
        ("snowflakedb/snowflake", "snowflake_warehouse", "Snowflake"),
        ("snowflakedb/snowflake", "snowflake_task", "Snowflake"),
        ("oracle/oci", "oci_core_vcn", "OCI"),
        ("oracle/oci", "oci_core_subnet", "OCI"),
        ("oracle/oci", "oci_core_instance", "OCI"),
        ("oracle/oci", "oci_core_internet_gateway", "OCI"),
        ("oracle/oci", "oci_core_security_list", "OCI"),
        ("kreuzwerker/docker", "docker_container", "Docker"),
        ("kreuzwerker/docker", "docker_image", "Docker"),
        ("kreuzwerker/docker", "docker_network", "Docker"),
        ("kreuzwerker/docker", "docker_volume", "Docker"),
        ("vmware/vsphere", "vsphere_virtual_machine", "vSphere"),
        ("vmware/vsphere", "vsphere_folder", "vSphere"),
        ("vmware/vsphere", "vsphere_tag", "vSphere"),
        ("vmware/vsphere", "vsphere_tag_category", "vSphere"),
        (
            "terraform-provider-openstack/openstack",
            "openstack_compute_instance_v2",
            "OpenStack",
        ),
        (
            "terraform-provider-openstack/openstack",
            "openstack_networking_port_v2",
            "OpenStack",
        ),
        (
            "terraform-provider-openstack/openstack",
            "openstack_networking_network_v2",
            "OpenStack",
        ),
        (
            "terraform-provider-openstack/openstack",
            "openstack_networking_subnet_v2",
            "OpenStack",
        ),
        ("aliyun/alicloud", "alicloud_instance", "Alibaba Cloud"),
        ("aliyun/alicloud", "alicloud_vswitch", "Alibaba Cloud"),
        ("aliyun/alicloud", "alicloud_vpc", "Alibaba Cloud"),
        (
            "aliyun/alicloud",
            "alicloud_security_group",
            "Alibaba Cloud",
        ),
        ("okta/okta", "okta_group", "Okta"),
        ("okta/okta", "okta_user", "Okta"),
        ("okta/okta", "okta_app_oauth", "Okta"),
        ("okta/okta", "okta_auth_server", "Okta"),
        ("hashicorp/vsphere", "vsphere_virtual_machine", "vSphere"),
        ("hashicorp/vsphere", "vsphere_folder", "vSphere"),
        ("hashicorp/vsphere", "vsphere_tag", "vSphere"),
        ("hashicorp/vsphere", "vsphere_tag_category", "vSphere"),
    ] {
        let provider = ProviderIdentity::from_source(source);
        assert_eq!(service(&provider, EntityMode::Managed, ty), Some(expected));
        assert_eq!(service(&provider, EntityMode::Data, ty), None);
        assert_eq!(
            service(&provider, EntityMode::Managed, &format!("{ty}_future")),
            None
        );
        assert_eq!(
            service(&ProviderIdentity::inferred(ty), EntityMode::Managed, ty),
            None
        );
        assert_eq!(
            service(
                &ProviderIdentity::from_source("example.test/private/other"),
                EntityMode::Managed,
                ty
            ),
            None
        );
    }
}

#[test]
fn helm_scope_needs_more_than_a_matching_namespace_string() {
    use crate::model::{EdgeKind, Placement, RelationshipProvenance};
    use serde_json::json;

    let kubernetes = "registry.terraform.io/hashicorp/kubernetes";
    let helm = "registry.terraform.io/hashicorp/helm";
    let foreign = "registry.terraform.io/example/helm";
    let cluster_bindings = std::collections::BTreeMap::from([
        ("kubernetes.east", "cluster-a"),
        ("kubernetes.west", "cluster-b"),
        ("helm.deploy", "cluster-a"),
    ]);
    for (case, namespace, release, source, explicit, eligible) in [
        ("mapped pair", "east", "deploy", helm, true, true),
        ("literal", "east", "deploy", helm, false, false),
        ("other cluster", "west", "deploy", helm, true, false),
        ("unmapped alias", "east", "east", helm, true, false),
        ("unbound", "east", "unknown", helm, true, false),
        ("foreign type", "east", "deploy", foreign, true, false),
    ] {
        let target = format!("kubernetes_namespace_v1.{namespace}");
        let binding = format!("helm.{release}");
        let expression = if explicit {
            json!({"references":[format!("{target}.metadata[0].name"), target]})
        } else {
            json!({"constant_value":"team"})
        };
        let mut input = json!({
            "format_version":"1.2",
            "resource_changes":[
                {"type":"kubernetes_namespace_v1", "mode":"managed","address":"kubernetes_namespace_v1.east","provider_name":kubernetes,"change":{"actions":["create"],"after":{"metadata":[{"name":"team"}]}}},
                {"type":"kubernetes_namespace_v1", "mode":"managed","address":"kubernetes_namespace_v1.west","provider_name":kubernetes,"change":{"actions":["create"],"after":{"metadata":[{"name":"team"}]}}},
                {"type":"helm_release","mode":"managed","address":"helm_release.app","provider_name":source,"change":{"actions":["create"],"after":{"namespace":"team","chart":"ingress-nginx"}}}
            ],
            "configuration":{"provider_config":{
                "kubernetes.east":{"full_name":kubernetes,"alias":"east"},
                "kubernetes.west":{"full_name":kubernetes,"alias":"west"},
                "helm.deploy":{"full_name":source,"alias":"deploy"},
                "helm.east":{"full_name":source,"alias":"east"}
            },"root_module":{"resources":[
                {"address":"kubernetes_namespace_v1.east","mode":"managed","type":"kubernetes_namespace_v1","provider_config_key":"kubernetes.east"},
                {"address":"kubernetes_namespace_v1.west","mode":"managed","type":"kubernetes_namespace_v1","provider_config_key":"kubernetes.west"},
                {"address":"helm_release.app","mode":"managed","type":"helm_release","expressions":{"namespace":expression}}
            ]}}
        });
        if release != "unknown" {
            input["configuration"]["root_module"]["resources"][2]["provider_config_key"] =
                json!(binding);
        }
        let plan = crate::plan::parse(&input.to_string()).unwrap();
        let cluster = |i: usize| {
            let key = &plan.nodes[i].provider_configuration.as_ref()?.key;
            cluster_bindings.get(key.as_str()).copied()
        };
        let attribute = plan
            .attributes
            .iter()
            .find(|a| a.attribute == "namespace")
            .unwrap();
        let mapped = matches!(attribute.sources.as_slice(), [ns] if
            attribute.complete && attribute.instances_explicit
                && attribute.source_attributes.contains("metadata[0].name")
                && plan.nodes[attribute.target].provider.source() == Some(helm)
                && cluster(*ns).is_some() && cluster(*ns) == cluster(attribute.target));
        assert_eq!(mapped, eligible, "{case}");

        let graph = crate::semantic::transform(&plan);
        let node = graph
            .nodes
            .iter()
            .find(|n| n.address == "helm_release.app")
            .unwrap();
        if source == helm {
            assert_eq!(node.role, ResourceRole::Node);
            assert_eq!(node.placement, Placement::Spatial);
        } else {
            assert_eq!(node.role, ResourceRole::Unknown);
        }
        assert_eq!(graph.edges.len(), usize::from(explicit), "{case}");
        assert_eq!(graph.relationships.len(), usize::from(explicit), "{case}");
        if explicit {
            let relation = &graph.relationships[0];
            assert_eq!(relation.kind, EdgeKind::Dependency, "{case}");
            assert!(!relation.inferred);
            assert!(
                matches!(relation.provenance.as_slice(),
                    [RelationshipProvenance::Reference {from, to}] if from.address == target && to.address == "helm_release.app"
                ),
                "{case}"
            );
        }
    }
}

#[test]
fn sakura_catalogs_require_matching_sources_and_managed_types() {
    use crate::model::{EntityMode, ProviderIdentity};
    use crate::provider::additional::service;
    let v3 = ProviderIdentity::from_source("sacloud/sakura");
    let v2 = ProviderIdentity::from_source("sacloud/sakuracloud");
    let foreign = ProviderIdentity::from_source("example.org/sacloud/sakura");
    for (source, other, prefix, list, count) in [
        (
            &v3,
            &v2,
            "sakura_",
            include_str!("../../src/provider/additional/sakura-v3.txt"),
            122,
        ),
        (
            &v2,
            &v3,
            "sakuracloud_",
            include_str!("../../src/provider/additional/sakura-v2.txt"),
            45,
        ),
    ] {
        assert_eq!(list.lines().count(), count);
        assert!(list.lines().is_sorted_by(|a, b| a < b));
        for ty in list.lines() {
            assert!(ty.starts_with(prefix));
            assert_eq!(
                service(source, EntityMode::Managed, ty),
                Some("Sakura Cloud")
            );
            assert_eq!(service(source, EntityMode::Data, ty), None);
            for bad in [other, &foreign, &ProviderIdentity::inferred(ty)] {
                assert_eq!(service(bad, EntityMode::Managed, ty), None);
            }
        }
        assert_eq!(
            service(source, EntityMode::Managed, &format!("{prefix}unlisted")),
            None
        );
    }
    for (source, ty) in [(&v3, "sakura_vpc_router"), (&v2, "sakuracloud_vpn_router")] {
        assert_eq!(service(source, EntityMode::Managed, ty), None);
    }
}

#[test]
fn sakura_plans_render_spatial_cards_and_explicit_references() {
    use crate::model::{EdgeKind, Placement, RelationshipProvenance};
    let input = include_str!("../fixtures/sakura-cloud-plan.json");
    for prefix in ["sakura", "sakuracloud"] {
        let mut plan: serde_json::Value =
            serde_json::from_str(&input.replace("sakura", prefix)).unwrap();
        if prefix == "sakuracloud" {
            plan["configuration"]["root_module"]["resources"][4]["expressions"]["network_interface"] = serde_json::json!([{
                "upstream":{"references":["sakuracloud_switch.private.id","sakuracloud_switch.private"]},
                "packet_filter_id":{"references":["sakuracloud_packet_filter.web.id","sakuracloud_packet_filter.web"]}
            }]);
        }
        let json = plan.to_string();
        let graph = crate::semantic::transform(&crate::plan::parse(&json).unwrap());
        assert_eq!(graph.nodes.len(), 5);
        assert!(
            graph
                .nodes
                .iter()
                .all(|n| n.role == ResourceRole::Node && n.placement == Placement::Spatial)
        );
        assert_eq!(graph.relationships.len(), 4, "{prefix}");
        for (source, target) in [
            ("archive.image", "disk.system"),
            ("disk.system", "server.app"),
            ("packet_filter.web", "server.app"),
            ("switch.private", "server.app"),
        ] {
            let source = format!("{prefix}_{source}");
            let target = format!("{prefix}_{target}");
            let found = graph.relationships.iter().any(|r| {
                r.kind == EdgeKind::Dependency
                    && !r.inferred
                    && matches!(
                        r.provenance.as_slice(),
                        [RelationshipProvenance::Reference{from,to}]
                            if from.address==source && to.address==target
                    )
            });
            assert!(found, "{source} -> {target}");
        }
        for format in [crate::OutputFormat::Svg, crate::OutputFormat::Html] {
            let rendered = crate::generate(
                &json,
                &crate::Options {
                    format,
                    ..Default::default()
                },
            )
            .unwrap();
            assert!(rendered.content.contains("Sakura Cloud"));
            assert!(rendered.content.contains(&format!("{prefix}_server.app")));
        }
        plan["configuration"]["root_module"]["resources"][4]["expressions"]["network_interface"] =
            serde_json::json!({"constant_value":[{"upstream":"private","packet_filter_id":"web"}]});
        let graph = crate::semantic::transform(&crate::plan::parse(&plan.to_string()).unwrap());
        assert_eq!(graph.relationships.len(), 2);
    }
}
