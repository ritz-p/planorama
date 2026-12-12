pub(crate) mod access_analyzer;
pub(crate) mod accountaccess_configuration;
pub(crate) mod agentcore_gateway;
pub(crate) mod agentcore_runtime;
pub(crate) mod agentcore_services;
pub(crate) mod ai_service_configuration;
mod aliases;
mod analytics_databases;
mod api_gateway;
mod api_usage;
mod application_scaling;
pub(crate) mod application_services;
pub(crate) mod appmesh_configuration;
mod apprunner;
pub(crate) mod apprunner_configuration;
pub(crate) mod appsync;
mod appsync_datasource;
mod appsync_domains;
pub(crate) mod appsync_events;
mod appsync_execution;
mod appsync_helpers;
pub(crate) mod arc_configuration;
pub(crate) mod arc_readiness;
pub(crate) mod arc_routing_control;
mod associations;
pub(crate) mod athena_queries;
pub(crate) mod audit_manager;
mod autoscaling;
mod autoscaling_network;
mod backup;
mod backup_plan;
pub(crate) mod backup_reports;
pub(crate) mod backup_restore;
mod backup_vaults;
mod basic;
mod batch;
pub(crate) mod batch_configuration;
pub(crate) mod beanstalk_configuration;
pub(crate) mod bedrock_agents;
pub(crate) mod bedrock_models;
pub(crate) mod billing_services;
pub(crate) mod classic_elb;
mod classification;
pub(crate) mod cleanrooms_configuration;
pub(crate) mod client_vpn;
mod cloud_map;
pub(crate) mod cloudfront;
mod cloudfront_functions;
pub(crate) mod cloudfront_multitenant;
mod cloudfront_observability;
pub(crate) mod cloudfront_security;
pub(crate) mod cloudfront_vpc_origin;
pub(crate) mod cloudhsm_configuration;
#[cfg(test)]
#[path = "../../tests/unit/semantic/cloudtrail.rs"]
mod cloudtrail_tests;
pub(crate) mod cloudwan;
pub(crate) mod cloudwatch_alarms;
pub(crate) mod cloudwatch_delivery;
pub(crate) mod cloudwatch_logs;
pub(crate) mod cloudwatch_metrics;
pub(crate) mod cloudwatch_omni;
pub(crate) mod cognito;
#[cfg(test)]
#[path = "../../tests/unit/semantic/cognito.rs"]
mod cognito_tests;
pub(crate) mod communications;
mod components;
pub(crate) mod config_aggregation;
pub(crate) mod config_delivery;
pub(crate) mod config_rules;
mod configured_links;
mod containment;
pub(crate) use containment::{PlacementEvidence, placement_evidence};
mod data;
mod database_events;
mod database_snapshots;
mod databases;
pub(crate) mod dataexchange_configuration;
pub(crate) mod datapipeline_configuration;
mod datasync;
pub(crate) mod datazone;
pub(crate) mod datazone_access;
pub(crate) mod datazone_environments;
mod dax;
mod default_network;
pub(crate) mod delivery;
pub(crate) mod detective_graphs;
pub(super) mod diagnostics;
pub(crate) mod direct_connect;
pub(crate) mod directory_service;
pub(crate) mod dms_events;
pub(crate) mod dms_migration;
pub(crate) mod dms_references;
pub(crate) mod dms_serverless;
pub(crate) mod dsql;
mod dynamodb;
pub(crate) mod dynamodb_transfer;
pub(crate) mod ebs_provenance;
pub(crate) mod ec2_capacity;
pub(crate) mod ec2_fleets;
pub(crate) mod ec2_images;
pub(crate) mod ecr_configuration;
mod ecs_capacity;
mod ecs_workloads;
mod efs;
mod efs_evidence;
mod eks_auxiliary;
mod elasticache;
pub(crate) mod elbv2;
pub(crate) mod elbv2_cognito;
pub(crate) mod elbv2_network;
mod elbv2_tls;
pub(crate) mod email_engagement;
pub(crate) mod emr;
pub(crate) mod encryption;
mod eventbridge;
mod finding_exports;
pub(crate) mod finspace_kx_configuration;
mod firehose;
pub(crate) mod firehose_sources;
pub(crate) mod firewall_manager;
pub(crate) mod fis_configuration;
pub(crate) mod flink_configuration;
pub(crate) mod flow_logs;
mod fsx;
pub(crate) mod glacier_configuration;
pub(crate) mod global_accelerator;
mod glue;
pub(crate) mod glue_catalog;
pub(crate) mod glue_encryption;
mod glue_network;
pub(crate) mod glue_workloads;
pub(crate) mod guardduty_destinations;
pub(crate) mod guardduty_members;
mod iam;
pub(crate) mod iam_credentials;
pub(crate) mod iam_policies;
mod icons;
pub(crate) mod identity_center;
mod identity_center_instance;
pub(crate) mod identitystore;
pub(crate) mod imagebuilder;
pub(crate) mod imagebuilder_distribution;
pub(crate) mod inspector_assessments;
pub(crate) mod instance_launch;
pub(crate) mod ipam;
pub(crate) mod kendra;
pub(crate) mod keyspaces_configuration;
pub(crate) mod kinesis_owners;
pub(crate) mod kms;
pub(crate) mod lakeformation_selectors;
mod lambda;
pub(crate) mod lambda_capacity;
pub(crate) mod lambda_config;
pub(crate) mod lambda_core;
pub(crate) mod lambda_events;
pub(crate) mod lambda_policy;
pub(crate) mod lambda_qualified;
mod lex_notifications;
pub(crate) mod lightsail_configuration;
pub(crate) mod local_gateways;
pub(crate) mod lustre_sources;
pub(crate) mod macie_classification;
pub(crate) mod media_services;
mod members;
mod memorydb;
mod messaging;
pub(crate) mod messaging_policies;
pub(crate) mod microvms;
mod monitoring;
pub(crate) mod msk_connect;
pub(crate) mod msk_delivery;
pub(crate) mod mwaa_configuration;
mod nested_references;
mod network;
mod network_acl;
pub(crate) mod network_insights;
pub(crate) mod network_monitors;
pub(crate) mod networkfirewall;
pub(crate) mod networkfirewall_extended;
pub(crate) mod networkmanager;
pub(crate) mod oam;
mod observability;
pub(crate) mod observability_logs;
pub(crate) mod observability_monitors;
pub(crate) mod odb;
mod opensearch_serverless;
pub(crate) mod operations;
pub(crate) mod organization_accounts;
pub(crate) mod organization_policies;
pub(crate) mod organizations;
mod osis;
pub(crate) mod paymentcryptography_configuration;
mod placement;
pub(crate) mod prefix_list_entries;
pub(crate) mod private_ca_references;
mod privatelink;
pub(crate) mod profiles;
pub(crate) mod qbusiness;
pub(crate) mod query_logs;
pub(crate) mod quicksight;
pub(crate) mod rds_auxiliary;
mod rds_proxy;
pub(crate) mod recovery_configuration;
mod redshift_cluster;
mod redshift_endpoints;
pub(crate) mod redshift_helpers;
mod redshift_snapshots;
#[cfg(test)]
#[path = "../../tests/unit/semantic/redshift.rs"]
mod redshift_tests;
pub(crate) mod resilience_hub;
pub(crate) mod rolesanywhere;
pub(crate) mod route53_dnssec;
pub(crate) mod route53_health;
pub(crate) mod route_server;
pub(crate) mod rum;
pub(crate) mod s3_access;
mod s3_exports;
mod s3_grants;
pub(crate) mod s3_mrap;
pub(crate) mod s3files;
pub(crate) mod s3tables;
pub(crate) mod s3vectors;
mod sagemaker;
pub(crate) mod sagemaker_catalog;
pub(crate) mod sagemaker_jobs;
pub(crate) mod sagemaker_studio;
pub(crate) mod sagemaker_workforce;
mod scaling;
mod scraper;
pub(crate) mod search;
pub(crate) mod search_connections;
pub(crate) mod secondary_network;
pub(crate) mod secrets_manager;
pub(crate) mod security_lake;
pub(crate) mod securityhub_integrations;
pub(crate) mod securityhub_organization;
mod serverless_references;
pub(crate) mod shield;
pub(crate) mod signer_configuration;
pub(crate) mod site_vpn;
#[cfg(test)]
#[path = "../../tests/unit/semantic/step_functions.rs"]
mod step_functions_tests;
pub(crate) mod storagegateway;
mod streaming;
pub(crate) mod synthetics;
pub(crate) mod template_launch;
pub(crate) mod timestream_influx;
pub(crate) mod timestream_queries;
pub(crate) mod traffic_mirror;
pub(crate) mod transfer_as2;
pub(crate) mod transfer_identity;
pub(crate) mod transfer_server;
pub(crate) mod transfer_webapp;
pub(crate) mod transfer_workflow_configuration;
pub(crate) mod transit_attachments;
pub(crate) mod transit_multicast;
pub(crate) mod transit_policies;
pub(crate) mod transit_routes;
pub(crate) mod verified_access;
pub(crate) mod verifiedpermissions;
pub(crate) mod vpclattice;
pub(crate) mod waf_classic;
pub(crate) mod waf_destinations;
pub(crate) mod waf_statements;
pub(crate) mod workspace_iot;
pub(crate) mod xray_encryption;

#[cfg(test)]
#[path = "../../tests/unit/semantic/rds_global.rs"]
mod rds_global_tests;
pub(crate) mod resolver;
pub(crate) mod route53;
pub(crate) mod route53_records;
mod service_evidence;
pub(crate) mod service_references;
pub(crate) use placement::owner_affinities;
pub(crate) mod eni;
pub(crate) mod peering;
mod routes;
pub(crate) mod s3;
mod scope;
pub(crate) mod scope_selections;
mod security_group_rules;
mod security_groups;
mod service_members;
mod vpc_controls;
mod vpc_gateways;
mod vpc_routes;
pub(crate) mod waf;

#[cfg(test)]
#[path = "../../tests/unit/semantic/athena.rs"]
mod athena_tests;

#[cfg(test)]
#[path = "../../tests/unit/semantic/private_ca.rs"]
mod private_ca_tests;

#[cfg(test)]
#[path = "../../tests/unit/semantic/log_groups.rs"]
mod log_group_tests;

#[cfg(test)]
#[path = "../../tests/unit/semantic/ecs_clusters.rs"]
mod ecs_cluster_tests;

#[cfg(test)]
#[path = "../../tests/unit/semantic/eks.rs"]
mod eks_tests;

#[cfg(test)]
#[path = "../../tests/unit/semantic/serverless.rs"]
mod serverless_tests;

#[cfg(test)]
#[path = "../../tests/unit/resource_support.rs"]
mod resource_support;
pub(super) use scope::scope;

pub(super) fn reference_label(resource_type: &str, attribute: &str) -> &'static str {
    let resource_type = aliases::canonical(resource_type);
    match (resource_type, attribute) {
        ("aws_ecs_service", "cluster") => "Cluster",
        ("aws_ecs_service", "task_definition") => "Task definition",
        ("aws_instance", "iam_instance_profile") => "Instance profile",
        ("aws_instance", "ami") => "AMI",
        (
            "aws_autoscaling_group",
            "launch_template.id"
            | "launch_template.name"
            | "mixed_instances_policy.launch_template.launch_template_specification.launch_template_id"
            | "mixed_instances_policy.launch_template.launch_template_specification.launch_template_name",
        ) => "Launch template",
        ("aws_iam_instance_profile", "role") => "Role",
        ("aws_ecs_task_definition", "execution_role_arn") => "Execution role",
        ("aws_ecs_task_definition", "task_role_arn") => "Task role",
        ("aws_cloudwatch_metric_alarm", "dimensions" | "dimensions.DBInstanceIdentifier") => {
            "Monitors"
        }
        ("aws_autoscaling_policy", "autoscaling_group_name") => "Auto Scaling group",
        _ => "References",
    }
}

pub(super) fn placement(resource_type: &str) -> crate::model::Placement {
    let resource_type = aliases::canonical(resource_type);
    match resource_type {
        "aws_default_vpc" | "aws_default_subnet" | "aws_default_route_table" => {
            crate::model::Placement::Spatial
        }
        "aws_bedrockagentcore_agent_runtime"
        | "aws_bedrockagentcore_browser"
        | "aws_bedrockagentcore_code_interpreter"
        | "aws_bedrockagentcore_harness" => crate::model::Placement::Spatial,
        "aws_bedrockagentcore_gateway" => crate::model::Placement::Spatial,
        "aws_datazone_domain" | "aws_datazone_environment" => crate::model::Placement::Spatial,
        "aws_datasync_agent" => crate::model::Placement::Spatial,
        "aws_backup_logically_air_gapped_vault" => crate::model::Placement::Spatial,
        "aws_db_proxy_endpoint" => crate::model::Placement::Spatial,
        "aws_appsync_graphql_api" | "aws_appsync_api" => crate::model::Placement::Spatial,
        "aws_cloudsearch_domain" | "aws_elasticsearch_domain" | "aws_opensearch_application" => {
            crate::model::Placement::Spatial
        }
        "aws_s3control_bucket" | "aws_s3outposts_endpoint" => crate::model::Placement::Spatial,
        "aws_egress_only_internet_gateway" | "aws_vpc_endpoint_service" => {
            crate::model::Placement::Spatial
        }
        "aws_redshift_parameter_group" => crate::model::Placement::Logical,
        "aws_organizations_policy" | "aws_organizations_policy_attachment" => {
            crate::model::Placement::Logical
        }
        "aws_db_proxy_default_target_group" | "aws_db_proxy_target" => {
            crate::model::Placement::Logical
        }
        "aws_eks_addon" | "aws_eks_access_entry" => crate::model::Placement::Logical,
        "aws_ecr_repository_policy" | "aws_ecr_lifecycle_policy" => {
            crate::model::Placement::Logical
        }
        "aws_s3_bucket_policy"
        | "aws_s3_bucket_notification"
        | "aws_s3_bucket_replication_configuration" => crate::model::Placement::Logical,
        "aws_wafv2_web_acl_association" | "aws_lb_target_group_attachment" => {
            crate::model::Placement::Logical
        }
        "aws_cloudfront_origin_access_control"
        | "aws_cloudfront_origin_access_identity"
        | "aws_cloudfront_cache_policy"
        | "aws_cloudfront_origin_request_policy"
        | "aws_cloudfront_response_headers_policy" => crate::model::Placement::Logical,
        "aws_acmpca_certificate_authority_certificate"
        | "aws_acm_certificate_validation"
        | "aws_ssm_parameter"
        | "aws_s3_bucket_server_side_encryption_configuration"
        | "aws_ecs_task_definition"
        | "aws_iam_role"
        | "aws_iam_user"
        | "aws_iam_openid_connect_provider"
        | "aws_iam_saml_provider"
        | "aws_iam_group"
        | "aws_iam_user_policy"
        | "aws_iam_group_policy"
        | "aws_iam_group_membership"
        | "aws_iam_user_group_membership"
        | "aws_iam_user_policy_attachment"
        | "aws_iam_group_policy_attachment"
        | "aws_iam_role_policy_attachment"
        | "aws_iam_policy"
        | "aws_iam_role_policy"
        | "aws_iam_instance_profile"
        | "aws_cloudwatch_metric_alarm"
        | "aws_autoscaling_policy"
        | "aws_ami"
        | "aws_launch_template" => crate::model::Placement::Logical,
        "aws_sns_topic_subscription"
        | "aws_lambda_event_source_mapping"
        | "aws_cloudwatch_event_target" => crate::model::Placement::Logical,
        _ if classification::classify(resource_type) != crate::model::ResourceRole::Unknown => {
            crate::model::Placement::Spatial
        }
        _ => basic::get(resource_type)
            .map_or(crate::model::Placement::Unresolved, |entry| entry.placement),
    }
}

pub(crate) fn classify(resource_type: &str) -> crate::model::ResourceRole {
    let resource_type = aliases::canonical(resource_type);
    let role = classification::classify(resource_type);
    if role == crate::model::ResourceRole::Unknown {
        basic::get(resource_type).map_or(role, |entry| entry.role)
    } else {
        role
    }
}
pub(crate) fn data_role(resource_type: &str) -> crate::model::ResourceRole {
    let resource_type = aliases::data_type(resource_type);
    classification::classify(resource_type)
}

pub(crate) fn data_placement(resource_type: &str) -> crate::model::Placement {
    let resource_type = aliases::data_type(resource_type);
    if classification::classify(resource_type) == crate::model::ResourceRole::Unknown {
        crate::model::Placement::Unresolved
    } else {
        placement(resource_type)
    }
}

pub(crate) fn service_name(resource_type: &str) -> Option<&'static str> {
    let resource_type = aliases::canonical(resource_type);
    icons::icon_for(resource_type)
        .map(|icon| icon.service_name())
        .or_else(|| basic::get(resource_type).map(|entry| entry.service))
}

pub(crate) fn icon_for(resource_type: &str) -> Option<crate::icons::ResourceIcon> {
    let resource_type = aliases::canonical(resource_type);
    icons::icon_for(resource_type)
        .or_else(|| basic::get(resource_type).and_then(|entry| entry.icon))
}
pub(crate) fn data_icon(resource_type: &str) -> Option<crate::icons::ResourceIcon> {
    let resource_type = aliases::data_type(resource_type);
    icons::icon_for(resource_type)
}
pub(super) fn transform(raw: crate::semantic::Input) -> crate::model::Graph {
    let mut graph = security_groups::infer(&raw, containment::infer(&raw));
    streaming::present(&raw, &mut graph);
    scraper::present(&raw, &mut graph);
    memorydb::present(&raw, &mut graph);
    dax::present(&raw, &mut graph);
    databases::present(&raw, &mut graph);
    dms_serverless::present(&raw, &mut graph);
    apprunner::present(&raw, &mut graph);
    sagemaker::present(&raw, &mut graph);
    opensearch_serverless::present(&raw, &mut graph);
    osis::present(&raw, &mut graph);
    glue_network::present(&raw, &mut graph);
    search::present(&raw, &mut graph);
    batch::present(&raw, &mut graph);
    autoscaling_network::present(&raw, &mut graph);
    fsx::present(&raw, &mut graph);
    datasync::present(&raw, &mut graph);
    networkfirewall::present(&raw, &mut graph);
    networkfirewall_extended::present(&raw, &mut graph);
    network_monitors::present(&raw, &mut graph);
    directory_service::present(&raw, &mut graph);
    cognito::present(&raw, &mut graph);
    agentcore_runtime::present(&raw, &mut graph);
    datazone_environments::present(&raw, &mut graph);
    verified_access::present(&raw, &mut graph);
    site_vpn::present(&raw, &mut graph);
    routes::present(&raw, &mut graph);
    members::present(&raw, &mut graph);
    monitoring::present(&raw, &mut graph);
    autoscaling::present(&raw, &mut graph);
    messaging::present(&raw, &mut graph);
    service_references::present(&raw, &mut graph);
    s3files::present(&raw, &mut graph);
    vpclattice::present(&raw, &mut graph);
    transfer_server::present(&raw, &mut graph);
    transfer_webapp::present(&raw, &mut graph);
    imagebuilder::present(&raw, &mut graph);
    classic_elb::present(&raw, &mut graph);
    synthetics::present(&raw, &mut graph);
    emr::present(&raw, &mut graph);
    quicksight::present(&raw, &mut graph);
    sagemaker_studio::present(&raw, &mut graph);
    sagemaker_jobs::present(&raw, &mut graph);
    cloudhsm_configuration::present(&raw, &mut graph);
    flink_configuration::present(&raw, &mut graph);
    mwaa_configuration::present(&raw, &mut graph);
    application_services::present(&raw, &mut graph);
    sagemaker_workforce::present(&raw, &mut graph);
    msk_connect::present(&raw, &mut graph);
    timestream_influx::present(&raw, &mut graph);
    analytics_databases::present(&raw, &mut graph);
    lambda_core::present(&raw, &mut graph);
    lambda_capacity::present(&raw, &mut graph);
    cloudfront_vpc_origin::present(&raw, &mut graph);
    efs::present(&raw, &mut graph);
    service_members::present(&raw, &mut graph);
    global_accelerator::present(&mut graph);
    encryption::present(&raw, &mut graph);
    let contained = crate::semantic::Input { graph, ..raw };
    let mut graph = data::visible(associations::lower(&contained));
    graph
        .components
        .extend(components::infer(&contained, &graph));
    organizations::present(&contained, &mut graph);
    organization_policies::present(&contained, &mut graph);
    graph
}
