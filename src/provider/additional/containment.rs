use crate::model::{Action, EdgeKind, EntityMode, Graph, ResourceRole, TerraformPlan};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const PARENTS: &[(&str, &str)] = &[
    ("digitalocean_droplet", "vpc_uuid"),
    ("digitalocean_loadbalancer", "vpc_uuid"),
    ("digitalocean_database_cluster", "private_network_uuid"),
    ("digitalocean_database_db", "cluster_id"),
    ("digitalocean_kubernetes_node_pool", "cluster_id"),
    ("hcloud_network_subnet", "network_id"),
    ("proxmox_virtual_environment_vm", "node_name"),
    ("proxmox_virtual_environment_container", "node_name"),
    ("proxmox_vm", "node_name"),
    ("cloudstack_network", "vpc_id"),
    ("cloudstack_instance", "network_id"),
    ("linode_vpc_subnet", "vpc_id"),
    ("vultr_database_db", "database_id"),
    ("mongodbatlas_advanced_cluster", "project_id"),
    ("mongodbatlas_cluster", "project_id"),
    ("mongodbatlas_project_ip_access_list", "project_id"),
    ("mongodbatlas_network_container", "project_id"),
    ("gitlab_project", "namespace_id"),
    ("oci_core_subnet", "vcn_id"),
    ("oci_core_instance", "create_vnic_details.subnet_id"),
    ("oci_database_db_system", "subnet_id"),
    ("openstack_networking_subnet_v2", "network_id"),
    ("alicloud_vswitch", "vpc_id"),
    ("alicloud_instance", "vswitch_id"),
    ("alicloud_db_instance", "vswitch_id"),
    ("confluent_kafka_cluster", "environment.id"),
    ("confluent_kafka_topic", "kafka_cluster.id"),
];

pub(crate) fn apply(plan: &TerraformPlan, graph: &mut Graph) {
    if !plan
        .nodes
        .iter()
        .any(|n| n.provider.source().and_then(super::registered).is_some())
    {
        return;
    }
    let indexes: BTreeMap<_, _> = graph
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.deposed_key.is_none())
        .map(|(i, n)| (n.address.as_str(), i))
        .collect();
    let mut candidates = BTreeMap::<usize, BTreeSet<usize>>::new();
    for r in &plan.attributes {
        let child = &plan.nodes[r.target];
        if !PARENTS.contains(&(child.resource_type.as_str(), r.attribute.as_str()))
            || r.sources.len() != 1
            || r.source_attributes.len() != 1
            || super::reference_role(plan, r).is_none()
        {
            continue;
        }
        let parent = &plan.nodes[r.sources[0]];
        let key = if parent.resource_type == "proxmox_node_config" {
            "node_name"
        } else {
            "id"
        };
        if !r.source_attributes.contains(key)
            || parent.mode != EntityMode::Managed
            || parent.provider != child.provider
            || parent.deposed_key.is_some()
            || child.deposed_key.is_some()
            || (parent.action == Action::Delete) != (child.action == Action::Delete)
        {
            continue;
        }
        if let (Some(&from), Some(&to)) = (
            indexes.get(parent.address.as_str()),
            indexes.get(child.address.as_str()),
        ) {
            candidates.entry(to).or_default().insert(from);
        }
    }
    for edge in &mut graph.edges {
        if edge.kind == EdgeKind::Dependency
            && edge.change.is_none()
            && candidates
                .get(&edge.to)
                .is_some_and(|set| set.len() == 1 && set.contains(&edge.from))
        {
            graph.nodes[edge.from].role = ResourceRole::Container;
            edge.kind = EdgeKind::Containment;
        }
    }
}
