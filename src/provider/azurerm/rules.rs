use super::{catalog, network};
use crate::model::EdgeKind;

pub(super) fn relation(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    let descriptor = catalog().get(resource)?;
    if descriptor.owner == "1901" {
        return network::relation(resource, path, target);
    }
    let resource = resource.strip_prefix("azurerm_")?;
    let target = target.strip_prefix("azurerm_")?;
    let built_in = match descriptor.owner {
        "1902" => edge(resource, path, target),
        _ => return None,
    };
    built_in.or_else(|| {
        let identity_field = path.ends_with("_id") || path.ends_with("_ids");
        (identity_field && descriptor.fields.split(',').any(|field| field == path))
            .then_some(EdgeKind::Connection)
    })
}

fn edge(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    let parent = match path {
        "loadbalancer_id" => "lb",
        "cdn_frontdoor_profile_id" => "cdn_frontdoor_profile",
        "private_dns_resolver_id" => "private_dns_resolver",
        "virtual_wan_id" => "virtual_wan",
        "firewall_policy_id" if resource == "firewall_policy_rule_collection_group" => {
            "firewall_policy"
        }
        "private_dns_zone_id"
            if resource.starts_with("private_dns_") && resource.ends_with("_record") =>
        {
            "private_dns_zone"
        }
        "private_dns_zone_name" => "private_dns_zone",
        "zone_name" if resource.starts_with("dns_") => "dns_zone",
        "zone_name" if resource.starts_with("private_dns_") => "private_dns_zone",
        _ => "",
    };
    if parent == target {
        return Some(EdgeKind::Containment);
    }
    match (resource, path, target) {
        (
            "network_connection_monitor"
            | "virtual_machine_packet_capture"
            | "virtual_machine_scale_set_packet_capture",
            "network_watcher_id",
            "network_watcher",
        ) => Some(EdgeKind::Containment),
        ("private_endpoint", "private_service_connection.private_connection_resource_id", _) => {
            Some(EdgeKind::Association)
        }
        ("private_endpoint", "private_dns_zone_group.private_dns_zone_ids", "private_dns_zone") => {
            Some(EdgeKind::Connection)
        }
        ("application_gateway", "gateway_ip_configuration.subnet_id", "subnet")
        | (
            "application_gateway" | "lb",
            "frontend_ip_configuration.public_ip_address_id",
            "public_ip",
        )
        | ("application_gateway" | "lb", "frontend_ip_configuration.subnet_id", "subnet") => {
            Some(EdgeKind::Connection)
        }
        _ => None,
    }
}
