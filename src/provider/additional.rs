use crate::model::{AttributeReference, EntityMode, ProviderIdentity, TerraformPlan};

mod platforms;

struct Provider {
    source: &'static str,
    service: &'static str,
    types: &'static [&'static str],
    roles: &'static [(&'static str, &'static str, &'static str, &'static str)],
}

fn registered(source: &str) -> Option<&'static Provider> {
    platforms::PROVIDERS
        .iter()
        .find(|entry| entry.source == source)
}

pub(crate) fn reference_role(plan: &TerraformPlan, r: &AttributeReference) -> Option<&'static str> {
    let consumer = &plan.nodes[r.target];
    if consumer.mode != EntityMode::Managed
        || !r.complete
        || !r.issues.is_empty()
        || r.sources.is_empty()
    {
        return None;
    }
    let provider = registered(consumer.provider.source()?)?;
    provider
        .roles
        .iter()
        .find_map(|&(ty, attribute, expected, role)| {
            if ty != consumer.resource_type || attribute != r.attribute {
                return None;
            }
            let mode = if expected == "tailscale_device" {
                EntityMode::Data
            } else {
                EntityMode::Managed
            };
            r.sources
                .iter()
                .all(|&index| {
                    let target = &plan.nodes[index];
                    target.mode == mode
                        && target.provider == consumer.provider
                        && target.resource_type == expected
                })
                .then_some(role)
        })
}

pub(crate) fn service(
    provider: &ProviderIdentity,
    mode: EntityMode,
    ty: &str,
) -> Option<&'static str> {
    if mode != EntityMode::Managed {
        return None;
    }
    let source = provider.source()?;
    if let Some(entry) = registered(source) {
        return entry
            .types
            .binary_search(&ty)
            .is_ok()
            .then_some(entry.service);
    }
    match source {
        "registry.terraform.io/hashicorp/helm" => match ty {
            "helm_release" => Some("Helm"),
            _ => None,
        },
        "registry.terraform.io/integrations/github" => match ty {
            "github_repository"
            | "github_branch"
            | "github_team"
            | "github_repository_file"
            | "github_team_repository"
            | "github_team_membership"
            | "github_branch_protection" => Some("GitHub"),
            _ => None,
        },
        "registry.terraform.io/datadog/datadog" => match ty {
            "datadog_monitor"
            | "datadog_dashboard"
            | "datadog_synthetics_test"
            | "datadog_service_level_objective" => Some("Datadog"),
            _ => None,
        },
        "registry.terraform.io/snowflakedb/snowflake" => match ty {
            "snowflake_database"
            | "snowflake_schema"
            | "snowflake_warehouse"
            | "snowflake_task" => Some("Snowflake"),
            _ => None,
        },
        "registry.terraform.io/oracle/oci" => match ty {
            "oci_core_vcn"
            | "oci_core_subnet"
            | "oci_core_instance"
            | "oci_core_internet_gateway"
            | "oci_core_security_list" => Some("OCI"),
            _ => None,
        },
        "registry.terraform.io/kreuzwerker/docker" => match ty {
            "docker_container" | "docker_image" | "docker_network" | "docker_volume" => {
                Some("Docker")
            }
            _ => None,
        },
        "registry.terraform.io/vmware/vsphere" | "registry.terraform.io/hashicorp/vsphere" => {
            match ty {
                "vsphere_virtual_machine"
                | "vsphere_folder"
                | "vsphere_tag"
                | "vsphere_tag_category" => Some("vSphere"),
                _ => None,
            }
        }
        "registry.terraform.io/terraform-provider-openstack/openstack" => match ty {
            "openstack_compute_instance_v2"
            | "openstack_networking_port_v2"
            | "openstack_networking_network_v2"
            | "openstack_networking_subnet_v2" => Some("OpenStack"),
            _ => None,
        },
        "registry.terraform.io/aliyun/alicloud" => match ty {
            "alicloud_instance"
            | "alicloud_vswitch"
            | "alicloud_vpc"
            | "alicloud_security_group" => Some("Alibaba Cloud"),
            _ => None,
        },
        "registry.terraform.io/sacloud/sakura" => include_str!("additional/sakura-v3.txt")
            .lines()
            .any(|name| name == ty)
            .then_some("Sakura Cloud"),
        "registry.terraform.io/sacloud/sakuracloud" => include_str!("additional/sakura-v2.txt")
            .lines()
            .any(|name| name == ty)
            .then_some("Sakura Cloud"),
        "registry.terraform.io/okta/okta" => match ty {
            "okta_group" | "okta_user" | "okta_app_oauth" | "okta_auth_server" => Some("Okta"),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/additional.rs"]
mod tests;
