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
    use crate::model::Placement;
    for explicit in [false, true] {
        let mut input = serde_json::json!({
            "format_version":"1.2",
            "resource_changes":[
                {"type":"kubernetes_namespace_v1", "address":"kubernetes_namespace_v1.team","provider_name":"hashicorp/kubernetes","change":{"actions":["create"],"after":{"metadata":[{"name":"team"}]}}},
                {"type":"helm_release","address":"helm_release.app","provider_name":"hashicorp/helm","change":{"actions":["create"],"after":{"namespace":"team"}}}
            ],
            "configuration":{"root_module":{"resources":[
                {"address":"kubernetes_namespace_v1.team"},
                {"address":"helm_release.app","expressions":{"namespace":{"constant_value":"team"}}}
            ]}}
        });
        if explicit {
            input["configuration"]["root_module"]["resources"][1]["expressions"]["namespace"] = serde_json::json!({"references":["kubernetes_namespace_v1.team.metadata[0].name","kubernetes_namespace_v1.team"]});
        }
        let graph = crate::semantic::transform(&crate::plan::parse(&input.to_string()).unwrap());
        let helm = graph
            .nodes
            .iter()
            .find(|n| n.address == "helm_release.app")
            .unwrap();
        assert_eq!(helm.role, ResourceRole::Node);
        assert_eq!(helm.placement, Placement::Spatial);
        assert_eq!(graph.edges.len(), usize::from(explicit));
    }
}
