use crate::model::EdgeKind;

pub(super) fn relation(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    let resource = resource.strip_prefix("azurerm_")?;
    let target = target.strip_prefix("azurerm_")?;
    let (field, kind) = match (resource, path) {
        ("subnet" | "virtual_network_peering", "virtual_network_name") => {
            ("virtual_network", EdgeKind::Containment)
        }
        ("network_security_rule", "network_security_group_name") => {
            ("network_security_group", EdgeKind::Containment)
        }
        ("route", "route_table_name") => ("route_table", EdgeKind::Containment),
        ("network_interface", "ip_configuration.subnet_id") => ("subnet", EdgeKind::Connection),
        ("network_interface", "ip_configuration.public_ip_address_id") => {
            ("public_ip", EdgeKind::Connection)
        }
        ("virtual_network_peering", "remote_virtual_network_id") => {
            ("virtual_network", EdgeKind::Association)
        }
        ("virtual_network_dns_servers", "virtual_network_id") => {
            ("virtual_network", EdgeKind::Containment)
        }
        ("network_watcher_flow_log" | "network_packet_capture", "network_watcher_name") => {
            ("network_watcher", EdgeKind::Containment)
        }
        ("network_watcher_flow_log", "storage_account_id") => {
            ("storage_account", EdgeKind::Connection)
        }
        ("public_ip", "ddos_protection_plan_id") => {
            ("network_ddos_protection_plan", EdgeKind::Connection)
        }
        ("public_ip_prefix", "custom_ip_prefix_id") => ("custom_ip_prefix", EdgeKind::Connection),
        ("network_security_perimeter_access_rule", "subscription_ids") => {
            ("subscription", EdgeKind::Connection)
        }
        (_, "network_interface_id") => ("network_interface", EdgeKind::Connection),
        (_, "network_security_group_id") => ("network_security_group", EdgeKind::Connection),
        (_, "subnet_id") => ("subnet", EdgeKind::Connection),
        (_, "route_table_id") => ("route_table", EdgeKind::Connection),
        (_, "nat_gateway_id") => ("nat_gateway", EdgeKind::Connection),
        (_, "public_ip_address_id") => ("public_ip", EdgeKind::Connection),
        (_, "public_ip_prefix_id") => ("public_ip_prefix", EdgeKind::Connection),
        (
            _,
            "application_security_group_id"
            | "source_application_security_group_ids"
            | "destination_application_security_group_ids",
        ) => ("application_security_group", EdgeKind::Connection),
        (_, "network_security_perimeter_id") => {
            ("network_security_perimeter", EdgeKind::Containment)
        }
        ("network_security_perimeter_association", "network_security_perimeter_profile_id") => {
            ("network_security_perimeter_profile", EdgeKind::Connection)
        }
        (_, "network_security_perimeter_profile_id") => {
            ("network_security_perimeter_profile", EdgeKind::Containment)
        }
        (_, "backend_address_pool_id")
            if matches!(target, "lb_backend_address_pool" | "application_gateway") =>
        {
            (target, EdgeKind::Connection)
        }
        (_, "nat_rule_id") => ("lb_nat_rule", EdgeKind::Connection),
        (_, "service_endpoint_policy_ids") => (
            "subnet_service_endpoint_storage_policy",
            EdgeKind::Connection,
        ),
        (_, "target_resource_id" | "resource_id") => (target, EdgeKind::Connection),
        _ => return None,
    };
    (field == target).then_some(kind)
}
