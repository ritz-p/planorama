use super::{catalog, network};
use crate::model::EdgeKind;

pub(super) fn relation(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    if super::credential_subscription(resource, path) {
        return None;
    }
    let descriptor = catalog().get(resource)?;
    if descriptor.owner == "1901" {
        return network::relation(resource, path, target);
    }
    let resource = resource.strip_prefix("azurerm_")?;
    let target = target.strip_prefix("azurerm_")?;
    let built_in = match descriptor.owner {
        "1902" => edge(resource, path, target),
        "1903" => compute(resource, path, target),
        "1904" => apps(resource, path, target),
        "1905" => storage(resource, path, target),
        "1906" => databases(resource, path, target),
        "1907" => messaging(resource, path, target),
        "1908" => analytics(resource, path, target),
        "1909" => security(resource, path, target),
        "1910" => monitoring(resource, path, target),
        "1911" => governance(resource, path, target),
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
        "application_load_balancer_id" => "application_load_balancer",
        "express_route_circuit_name" => "express_route_circuit",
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

fn compute(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    match (resource, path, target) {
        (
            "batch_application" | "batch_certificate" | "batch_pool",
            "account_name",
            "batch_account",
        )
        | ("dedicated_host", "dedicated_host_group_id", "dedicated_host_group")
        | ("gallery_application", "gallery_id", "shared_image_gallery")
        | (
            "virtual_desktop_host_pool_registration_info",
            "hostpool_id",
            "virtual_desktop_host_pool",
        )
        | (
            "virtual_machine_implicit_data_disk_from_source" | "virtual_machine_run_command",
            "virtual_machine_id",
            "virtual_machine" | "linux_virtual_machine" | "windows_virtual_machine",
        ) => Some(EdgeKind::Containment),
        (
            "virtual_machine_extension",
            "virtual_machine_id",
            "virtual_machine" | "linux_virtual_machine" | "windows_virtual_machine",
        ) => Some(EdgeKind::Containment),
        (
            "virtual_machine_scale_set_extension",
            "virtual_machine_scale_set_id",
            "virtual_machine_scale_set"
            | "linux_virtual_machine_scale_set"
            | "windows_virtual_machine_scale_set",
        ) => Some(EdgeKind::Containment),
        (_, "virtual_machine_scale_set_id", "orchestrated_virtual_machine_scale_set") => {
            Some(EdgeKind::Containment)
        }
        ("shared_image", "gallery_name", "shared_image_gallery") => Some(EdgeKind::Containment),
        ("shared_image_version", "image_name", "shared_image") => Some(EdgeKind::Containment),
        ("virtual_machine_scale_set", "network_profile.ip_configuration.subnet_id", "subnet")
        | (_, "network_interface.ip_configuration.subnet_id", "subnet") => {
            Some(EdgeKind::Connection)
        }
        (_, "storage_data_disk.managed_disk_id", "managed_disk") => Some(EdgeKind::Connection),
        _ => None,
    }
}

fn apps(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    match (resource, path, target) {
        ("static_site_custom_domain", "static_site_id", "static_site")
        | ("container_app_custom_domain", "container_app_id", "container_app") => {
            Some(EdgeKind::Containment)
        }
        (child, "spring_cloud_service_id", "spring_cloud_service")
            if child.starts_with("spring_cloud_") =>
        {
            Some(EdgeKind::Containment)
        }
        (
            "app_service_hybrid_connection" | "app_service_public_certificate",
            "app_service_name",
            "app_service",
        )
        | ("container_connected_registry", "container_registry_id", "container_registry")
        | ("container_registry_webhook", "registry_name", "container_registry")
        | (
            "kubernetes_cluster_extension" | "kubernetes_flux_configuration",
            "cluster_id",
            "kubernetes_cluster",
        )
        | (
            "kubernetes_fleet_update_run" | "kubernetes_fleet_update_strategy",
            "kubernetes_fleet_manager_id",
            "kubernetes_fleet_manager",
        )
        | ("spring_cloud_certificate", "service_name", "spring_cloud_service")
        | ("spring_cloud_custom_domain", "spring_cloud_app_id", "spring_cloud_app")
        | ("web_app_hybrid_connection", "web_app_id", "windows_web_app" | "linux_web_app") => {
            Some(EdgeKind::Containment)
        }
        (
            "app_service_custom_hostname_binding",
            "app_service_name",
            "linux_web_app" | "windows_web_app",
        )
        | (
            "static_web_app_function_app_registration" | "static_web_app_custom_domain",
            "static_web_app_id",
            "static_web_app",
        )
        | (
            "spring_cloud_java_deployment"
            | "spring_cloud_container_deployment"
            | "spring_cloud_build_deployment"
            | "spring_cloud_active_deployment",
            "spring_cloud_app_id",
            "spring_cloud_app",
        )
        | ("spring_cloud_app", "service_name", "spring_cloud_service") => {
            Some(EdgeKind::Containment)
        }
        (
            "static_web_app_function_app_registration",
            "function_app_id",
            "linux_function_app"
            | "windows_function_app"
            | "function_app"
            | "function_app_flex_consumption",
        ) => Some(EdgeKind::Connection),
        ("app_service_slot_custom_hostname_binding", "app_service_slot_id", "app_service_slot") => {
            Some(EdgeKind::Containment)
        }
        ("kubernetes_fleet_member", "kubernetes_fleet_id", "kubernetes_fleet_manager") => {
            Some(EdgeKind::Containment)
        }
        ("kubernetes_fleet_member", "kubernetes_cluster_id", "kubernetes_cluster") => {
            Some(EdgeKind::Connection)
        }
        (_, "kubernetes_cluster_id", "kubernetes_cluster") => Some(EdgeKind::Containment),
        (_, "container_app_environment_id", "container_app_environment") => {
            Some(EdgeKind::Containment)
        }
        (
            "linux_web_app"
            | "windows_web_app"
            | "linux_function_app"
            | "windows_function_app"
            | "function_app_flex_consumption"
            | "app_service"
            | "function_app",
            "service_plan_id" | "app_service_plan_id",
            "service_plan" | "app_service_plan",
        ) => Some(EdgeKind::Containment),
        (
            _,
            "app_service_id" | "function_app_id",
            "windows_web_app"
            | "linux_web_app"
            | "windows_function_app"
            | "linux_function_app"
            | "app_service"
            | "function_app",
        ) => Some(EdgeKind::Containment),
        (
            "app_service_slot" | "app_service_custom_hostname_binding",
            "app_service_name",
            "app_service",
        )
        | ("function_app_slot", "function_app_name", "function_app") => Some(EdgeKind::Containment),
        (
            "container_registry_task"
            | "container_registry_cache_rule"
            | "container_registry_credential_set",
            "container_registry_id",
            "container_registry",
        )
        | (_, "container_registry_name", "container_registry") => Some(EdgeKind::Containment),
        (_, "identity.identity_ids", "user_assigned_identity") => Some(EdgeKind::Connection),
        (_, "default_node_pool.vnet_subnet_id" | "default_node_pool.pod_subnet_id", "subnet") => {
            Some(EdgeKind::Connection)
        }
        (_, "registry.identity", "user_assigned_identity") => Some(EdgeKind::Connection),
        (_, "storage_account_name", "storage_account") => Some(EdgeKind::Connection),
        _ => None,
    }
}

fn storage(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    match (resource, path, target) {
        (
            "netapp_volume_group_oracle" | "netapp_volume_group_sap_hana",
            "account_name",
            "netapp_account",
        )
        | (
            "site_recovery_services_vault_hyperv_site" | "site_recovery_vmware_replicated_vm",
            "recovery_vault_id",
            "recovery_services_vault",
        )
        | ("storage_encryption_scope", "storage_account_id", "storage_account")
        | (
            "data_protection_backup_vault_customer_managed_key",
            "data_protection_backup_vault_id",
            "data_protection_backup_vault",
        ) => Some(EdgeKind::Containment),
        (
            "storage_container_immutability_policy",
            "storage_container_resource_manager_id",
            "storage_container",
        ) => Some(EdgeKind::Containment),
        ("storage_table_entity", "storage_table_id", "storage_table") => {
            Some(EdgeKind::Containment)
        }
        (
            "storage_blob",
            "storage_container_id" | "storage_container_name",
            "storage_container",
        ) => Some(EdgeKind::Containment),
        (
            "storage_container"
            | "storage_share"
            | "storage_queue"
            | "storage_table"
            | "storage_file_share"
            | "storage_management_policy"
            | "storage_account_customer_managed_key"
            | "storage_account_local_user"
            | "storage_account_network_rules"
            | "storage_account_queue_properties"
            | "storage_account_static_website"
            | "storage_account_table_properties",
            "storage_account_id" | "storage_account_name",
            "storage_account",
        ) => Some(EdgeKind::Containment),
        (_, "storage_share_id" | "storage_share_name", "storage_share") => {
            Some(EdgeKind::Containment)
        }
        (_, "vault_id", "data_protection_backup_vault") => Some(EdgeKind::Containment),
        (_, "data_protection_backup_vault_id" | "vault_name", "data_protection_backup_vault")
            if resource.starts_with("data_protection_backup_instance_")
                || resource.starts_with("data_protection_backup_policy_") =>
        {
            Some(EdgeKind::Containment)
        }
        (
            "site_recovery_hyperv_replication_policy" | "site_recovery_vmware_replication_policy",
            "recovery_vault_id",
            "recovery_services_vault",
        ) => Some(EdgeKind::Containment),
        (_, "recovery_vault_name", "recovery_services_vault") => Some(EdgeKind::Containment),
        (
            "storage_sync_cloud_endpoint" | "storage_sync_server_endpoint",
            "storage_sync_group_id",
            "storage_sync_group",
        ) => Some(EdgeKind::Containment),
        (_, "storage_sync_id", "storage_sync") => Some(EdgeKind::Containment),
        (
            "netapp_pool"
            | "netapp_backup_policy"
            | "netapp_snapshot_policy"
            | "netapp_backup_vault",
            "account_name",
            "netapp_account",
        ) => Some(EdgeKind::Containment),
        ("netapp_volume", "pool_name", "netapp_pool") => Some(EdgeKind::Containment),
        (_, "target_storage_account_id" | "source_storage_account_id", "storage_account") => {
            Some(EdgeKind::Connection)
        }
        _ => None,
    }
}

fn databases(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    match (resource, path, target) {
        (
            "mssql_database_vulnerability_assessment_rule_baseline",
            "database_name",
            "mssql_database",
        ) => Some(EdgeKind::Containment),
        ("cosmosdb_cassandra_table", "cassandra_keyspace_id", "cosmosdb_cassandra_keyspace")
        | ("cosmosdb_sql_dedicated_gateway", "cosmosdb_account_id", "cosmosdb_account")
        | ("managed_redis_access_policy_assignment", "managed_redis_id", "managed_redis")
        | ("mssql_database_extended_auditing_policy", "database_id", "mssql_database")
        | (
            "mssql_managed_instance_security_alert_policy",
            "managed_instance_name",
            "mssql_managed_instance",
        )
        | ("mssql_server_dns_alias", "mssql_server_id", "mssql_server")
        | (
            "redis_cache_access_policy" | "redis_cache_access_policy_assignment",
            "redis_cache_id",
            "redis_cache",
        )
        | ("redis_firewall_rule", "redis_cache_name", "redis_cache") => Some(EdgeKind::Containment),
        (
            _,
            "server_id",
            "mssql_server" | "postgresql_flexible_server" | "mysql_flexible_server",
        ) => Some(EdgeKind::Containment),
        (_, "managed_instance_id", "mssql_managed_instance") => Some(EdgeKind::Containment),
        (
            _,
            "server_name",
            "mssql_server" | "postgresql_flexible_server" | "mysql_flexible_server",
        ) => Some(EdgeKind::Containment),
        (_, "account_name", "cosmosdb_account")
            if !matches!(
                resource,
                "cosmosdb_sql_stored_procedure"
                    | "cosmosdb_sql_container"
                    | "cosmosdb_mongo_collection"
                    | "cosmosdb_gremlin_graph"
            ) =>
        {
            Some(EdgeKind::Containment)
        }
        (
            "cosmosdb_sql_container" | "cosmosdb_sql_stored_procedure",
            "database_name",
            "cosmosdb_sql_database",
        ) => Some(EdgeKind::Containment),
        ("cosmosdb_gremlin_graph", "database_name", "cosmosdb_gremlin_database") => {
            Some(EdgeKind::Containment)
        }
        ("cosmosdb_mongo_collection", "database_name", "cosmosdb_mongo_database") => {
            Some(EdgeKind::Containment)
        }
        (_, "partner_server.id", "mssql_server") => Some(EdgeKind::Connection),
        ("mssql_failover_group", "databases", "mssql_database") => Some(EdgeKind::Connection),
        _ => None,
    }
}

fn messaging(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    match (resource, path, target) {
        (
            "api_management_api_release" | "api_management_api_tag",
            "api_id",
            "api_management_api",
        )
        | (
            "api_management_custom_domain"
            | "api_management_gateway"
            | "api_management_gateway_certificate_authority"
            | "api_management_gateway_host_name_configuration"
            | "api_management_notification_recipient_email"
            | "api_management_notification_recipient_user"
            | "api_management_policy"
            | "api_management_policy_fragment"
            | "api_management_redis_cache"
            | "api_management_tag"
            | "api_management_workspace",
            "api_management_id",
            "api_management",
        )
        | ("eventgrid_domain_topic", "domain_name", "eventgrid_domain")
        | (
            "eventhub_namespace_authorization_rule" | "eventhub_namespace_disaster_recovery_config",
            "namespace_name",
            "eventhub_namespace",
        )
        | (
            "servicebus_namespace_disaster_recovery_config",
            "primary_namespace_id",
            "servicebus_namespace",
        )
        | ("servicebus_topic_authorization_rule", "topic_id", "servicebus_topic")
        | (
            "eventhub_namespace_customer_managed_key",
            "eventhub_namespace_id",
            "eventhub_namespace",
        ) => Some(EdgeKind::Containment),
        (child, "logic_app_id", "logic_app_workflow")
            if child.starts_with("logic_app_action_")
                || child.starts_with("logic_app_trigger_") =>
        {
            Some(EdgeKind::Containment)
        }
        (_, "namespace_id", "servicebus_namespace" | "eventhub_namespace") => {
            Some(EdgeKind::Containment)
        }
        ("servicebus_subscription", "topic_id", "servicebus_topic") => Some(EdgeKind::Containment),
        (
            "eventhub_consumer_group" | "eventhub_authorization_rule",
            "eventhub_name",
            "eventhub",
        ) => Some(EdgeKind::Containment),
        (_, "api_management_name", "api_management")
            if !matches!(
                resource,
                "api_management_api_operation"
                    | "api_management_api_operation_policy"
                    | "api_management_api_policy"
                    | "api_management_api_schema"
                    | "api_management_api_diagnostic"
            ) =>
        {
            Some(EdgeKind::Containment)
        }
        (
            "api_management_api_operation"
            | "api_management_api_operation_policy"
            | "api_management_api_policy"
            | "api_management_api_schema"
            | "api_management_api_diagnostic",
            "api_name",
            "api_management_api",
        ) => Some(EdgeKind::Containment),
        (
            "servicebus_subscription" | "servicebus_queue",
            "forward_to" | "forward_dead_lettered_messages_to",
            "servicebus_queue" | "servicebus_topic",
        ) => Some(EdgeKind::EventTarget),
        ("eventgrid_event_subscription", "scope", _) => Some(EdgeKind::EventSource),
        (
            "eventgrid_event_subscription" | "eventgrid_system_topic_event_subscription",
            "eventhub_id"
            | "hybrid_connection_id"
            | "service_bus_queue_id"
            | "service_bus_topic_id"
            | "azure_function_endpoint.function_id",
            _,
        ) => Some(EdgeKind::EventTarget),
        _ => None,
    }
}

fn analytics(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    match (resource, path, target) {
        (
            "digital_twins_endpoint_eventgrid"
            | "digital_twins_endpoint_eventhub"
            | "digital_twins_endpoint_servicebus"
            | "digital_twins_time_series_database_connection",
            "digital_twins_id",
            "digital_twins_instance",
        )
        | ("iothub_dps_certificate", "iot_dps_name", "iothub_dps")
        | ("iothub_dps_shared_access_policy", "iothub_dps_name", "iothub_dps")
        | (
            "kusto_attached_database_configuration"
            | "kusto_cluster_managed_private_endpoint"
            | "kusto_cluster_principal_assignment"
            | "kusto_database",
            "cluster_name",
            "kusto_cluster",
        )
        | ("stream_analytics_job_schedule", "stream_analytics_job_id", "stream_analytics_job")
        | ("kusto_cluster_customer_managed_key", "cluster_id", "kusto_cluster") => {
            Some(EdgeKind::Containment)
        }
        (_, "data_factory_id", "data_factory") => Some(EdgeKind::Containment),
        (_, "machine_learning_workspace_id", "machine_learning_workspace") => {
            Some(EdgeKind::Containment)
        }
        (_, "cognitive_account_id", "cognitive_account")
            if resource.starts_with("cognitive_account_") || resource == "cognitive_deployment" =>
        {
            Some(EdgeKind::Containment)
        }
        (
            _,
            "workspace_id",
            "synapse_workspace" | "databricks_workspace" | "machine_learning_workspace",
        ) => Some(EdgeKind::Containment),
        (_, "iothub_name", "iothub") => Some(EdgeKind::Containment),
        (_, "synapse_workspace_id", "synapse_workspace") => Some(EdgeKind::Containment),
        (_, "data_factory_name", "data_factory") => Some(EdgeKind::Containment),
        ("kusto_iothub_data_connection", "iothub_id", "iothub") => Some(EdgeKind::EventSource),
        (
            "iothub_device_update_instance",
            "device_update_account_id",
            "iothub_device_update_account",
        ) => Some(EdgeKind::Containment),
        ("iothub_device_update_instance", "iothub_id", "iothub") => Some(EdgeKind::Connection),
        (_, "stream_analytics_job_name" | "stream_analytics_job_id", "stream_analytics_job")
            if resource.starts_with("stream_analytics_function_")
                || resource.starts_with("stream_analytics_output_")
                || resource.starts_with("stream_analytics_reference_input_")
                || resource.starts_with("stream_analytics_stream_input_") =>
        {
            Some(EdgeKind::Containment)
        }
        (_, "iothub_id", "iothub") if resource.starts_with("iothub_") => {
            Some(EdgeKind::Containment)
        }
        (_, "linked_service_name", _)
            if (resource.starts_with("data_factory_dataset_")
                || resource == "data_factory_custom_dataset")
                && (target.starts_with("data_factory_linked_service_")
                    || target == "data_factory_linked_custom_service") =>
        {
            Some(EdgeKind::Connection)
        }
        (_, "linked_service_id", _) => Some(EdgeKind::Connection),
        _ => None,
    }
}

fn security(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    match (resource, path, target) {
        (child, "log_analytics_workspace_id", "log_analytics_workspace")
            if child.starts_with("sentinel_") =>
        {
            Some(EdgeKind::Containment)
        }
        (
            "advanced_threat_protection",
            "target_resource_id",
            "cosmosdb_account" | "storage_account",
        )
        | ("iot_security_device_group", "iothub_id", "iothub")
        | ("security_center_assessment", "target_resource_id", "linux_virtual_machine_scale_set")
        | (
            "security_center_server_vulnerability_assessment_virtual_machine",
            "virtual_machine_id",
            "linux_virtual_machine" | "windows_virtual_machine" | "virtual_machine",
        )
        | (
            "sentinel_log_analytics_workspace_onboarding"
            | "sentinel_metadata"
            | "sentinel_threat_intelligence_indicator",
            "workspace_id",
            "log_analytics_workspace",
        ) => Some(EdgeKind::Containment),
        (_, "key_vault_id", "key_vault") => Some(EdgeKind::Containment),
        ("key_vault_access_policy", "object_id", "user_assigned_identity") => {
            Some(EdgeKind::Connection)
        }
        (
            "role_assignment" | "pim_active_role_assignment" | "pim_eligible_role_assignment",
            "scope",
            _,
        ) => Some(EdgeKind::Connection),
        (_, "principal_id", "user_assigned_identity") => Some(EdgeKind::Connection),
        (
            "federated_identity_credential",
            "user_assigned_identity_id",
            "user_assigned_identity",
        ) => Some(EdgeKind::Containment),
        _ => None,
    }
}

fn monitoring(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    match (resource, path, target) {
        (
            "application_insights_analytics_item",
            "application_insights_id",
            "application_insights",
        )
        | ("log_analytics_data_export_rule", "workspace_resource_id", "log_analytics_workspace")
        | (
            "log_analytics_datasource_windows_event"
            | "log_analytics_datasource_windows_performance_counter",
            "workspace_name",
            "log_analytics_workspace",
        ) => Some(EdgeKind::Containment),
        ("log_analytics_saved_search", "log_analytics_workspace_id", "log_analytics_workspace") => {
            Some(EdgeKind::Containment)
        }
        ("monitor_private_link_scoped_service", "scope_name", "monitor_private_link_scope") => {
            Some(EdgeKind::Containment)
        }
        ("monitor_diagnostic_setting", "target_resource_id", _) => Some(EdgeKind::EventSource),
        (
            "monitor_diagnostic_setting" | "monitor_aad_diagnostic_setting",
            "log_analytics_workspace_id"
            | "storage_account_id"
            | "eventhub_authorization_rule_id"
            | "partner_solution_id",
            _,
        ) => Some(EdgeKind::EventTarget),
        (
            "application_insights_api_key" | "application_insights_smart_detection_rule",
            "application_insights_id",
            "application_insights",
        ) => Some(EdgeKind::Containment),
        ("monitor_scheduled_query_rules_alert", "action.action_group", "monitor_action_group") => {
            Some(EdgeKind::Connection)
        }
        ("dashboard_grafana_managed_private_endpoint", "grafana_id", "dashboard_grafana") => {
            Some(EdgeKind::Containment)
        }
        (
            "monitor_alert_prometheus_rule_group",
            "rule.action.action_group_id",
            "monitor_action_group",
        )
        | ("monitor_smart_detector_alert_rule", "action_group.ids", "monitor_action_group") => {
            Some(EdgeKind::Connection)
        }
        ("application_insights", "workspace_id", "log_analytics_workspace") => {
            Some(EdgeKind::Connection)
        }
        (child, "workspace_id", "log_analytics_workspace" | "monitor_workspace")
            if child.starts_with("log_analytics_") || child.starts_with("monitor_workspace_") =>
        {
            Some(EdgeKind::Containment)
        }
        (
            "monitor_metric_alert"
            | "monitor_alert_prometheus_rule_group"
            | "monitor_alert_processing_rule_action_group"
            | "monitor_alert_processing_rule_suppression"
            | "monitor_scheduled_query_rules_alert_v2"
            | "monitor_activity_log_alert",
            "scopes",
            _,
        ) => Some(EdgeKind::Connection),
        (
            _,
            "action.action_group_id" | "action.action_groups" | "action_group.id",
            "monitor_action_group",
        ) => Some(EdgeKind::Connection),
        (
            "monitor_data_collection_rule",
            "destinations.log_analytics.workspace_resource_id",
            "log_analytics_workspace",
        ) => Some(EdgeKind::Connection),
        _ => None,
    }
}

fn governance(resource: &str, path: &str, target: &str) -> Option<EdgeKind> {
    match (resource, path, target) {
        (
            "maintenance_assignment_virtual_machine"
            | "policy_virtual_machine_configuration_assignment"
            | "virtual_machine_automanage_configuration_assignment",
            "virtual_machine_id",
            "linux_virtual_machine" | "windows_virtual_machine" | "virtual_machine",
        ) => Some(EdgeKind::Containment),
        (
            "automation_hybrid_runbook_worker",
            "worker_group_name",
            "automation_hybrid_runbook_worker_group",
        ) => Some(EdgeKind::Containment),
        (
            "healthcare_fhir_service" | "healthcare_service",
            "configuration_export_storage_account_name",
            "storage_account",
        )
        | ("dev_center_project_pool", "dev_box_definition_name", "dev_center_dev_box_definition")
        | (
            "dev_center_project_pool",
            "dev_center_attached_network_name",
            "dev_center_attached_network",
        )
        | ("automation_watcher", "script_name", "automation_runbook")
        | ("automation_hybrid_runbook_worker_group", "credential_name", "automation_credential") => {
            Some(EdgeKind::Connection)
        }
        ("automation_runbook", "runtime_environment_name", "automation_runtime_environment") => {
            Some(EdgeKind::Connection)
        }
        (
            "automation_connection_certificate",
            "automation_certificate_name",
            "automation_certificate",
        )
        | (
            "automation_connection_classic_certificate",
            "certificate_asset_name",
            "automation_certificate",
        ) => Some(EdgeKind::Connection),
        (_, "management_group_id", "management_group") | (_, "subscription_id", "subscription") => {
            Some(if resource.ends_with("_association") {
                EdgeKind::Connection
            } else {
                EdgeKind::Containment
            })
        }
        ("database_migration_project", "service_name", "database_migration_service") => {
            Some(EdgeKind::Connection)
        }
        ("healthcare_medtech_service", "eventhub_name", "eventhub") => Some(EdgeKind::EventSource),
        (
            "consumption_budget_resource_group"
            | "resource_group_cost_management_export"
            | "resource_group_cost_management_view"
            | "resource_group_policy_assignment"
            | "resource_group_policy_exemption"
            | "resource_group_policy_remediation",
            "resource_group_id",
            "resource_group",
        ) => Some(EdgeKind::Containment),
        (_, "automation_account_name" | "automation_account_id", "automation_account") => {
            Some(EdgeKind::Containment)
        }
        (
            "automation_job_schedule" | "automation_webhook",
            "runbook_name",
            "automation_runbook",
        ) => Some(EdgeKind::Connection),
        ("automation_job_schedule", "schedule_name", "automation_schedule") => {
            Some(EdgeKind::Connection)
        }
        (_, "scope", _) => Some(EdgeKind::Connection),
        (
            "policy_set_definition" | "management_group_policy_set_definition",
            "policy_definition_reference.policy_definition_id",
            "policy_definition",
        ) => Some(EdgeKind::Connection),
        (_, "dev_center_id", "dev_center") => Some(EdgeKind::Containment),
        (_, "lab_name", "dev_test_lab") => Some(EdgeKind::Containment),
        _ => None,
    }
}
