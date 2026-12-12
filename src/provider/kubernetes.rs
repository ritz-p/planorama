use crate::model::{
    Edge, EdgeKind, EntityMode, Graph, ResourceRole, TerraformEntity, TerraformPlan,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

mod access;
mod manifest;
mod network;
mod reads;
mod storage;
mod workloads;

pub(crate) const PROVIDER: &str = "registry.terraform.io/hashicorp/kubernetes";

pub(crate) struct ResourceType {
    kind: &'static str,
    scope: &'static str,
    pub role: ResourceRole,
}

pub(crate) fn resource_type(name: &str) -> Option<ResourceType> {
    include_str!("kubernetes/resources.tsv")
        .lines()
        .find_map(|row| {
            let mut cells = row.split('\t');
            if cells.next()? != name {
                return None;
            }
            Some(ResourceType {
                kind: cells.next()?,
                scope: cells.next()?,
                role: match cells.next()? {
                    "Container" => ResourceRole::Container,
                    "Connector" => ResourceRole::Connector,
                    "Node" => ResourceRole::Node,
                    _ => return None,
                },
            })
        })
}

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Facts {
    members: BTreeMap<usize, usize>,
    containers: BTreeSet<usize>,
    endpoint_services: BTreeSet<(usize, usize)>,
    notes: BTreeSet<(usize, &'static str, String)>,
    links: BTreeSet<(usize, usize, EdgeKind)>,
}

impl Facts {
    pub(crate) fn associations(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.links
            .iter()
            .filter_map(|&(a, b, k)| (k == EdgeKind::Association).then_some((a, b)))
    }
}

struct Object<'a> {
    ty: &'a str,
    data: &'a Value,
    index: usize,
    cluster: &'a str,
    kind: &'a str,
    namespace: Option<&'a str>,
    name: Option<&'a str>,
}

type Identity<'a> = (&'a str, &'a str, Option<&'a str>, &'a str);

struct Objects<'a> {
    objects: Vec<Object<'a>>,
    names: BTreeMap<Identity<'a>, Option<usize>>,
}

impl Objects<'_> {
    fn named(
        &self,
        cluster: &str,
        kind: &str,
        namespace: Option<&str>,
        name: &str,
    ) -> Option<usize> {
        self.names
            .get(&(cluster, kind, namespace, name))
            .copied()
            .flatten()
    }
}

fn module_resources<'a>(module: &'a Value, values: &mut BTreeMap<&'a str, &'a Value>) {
    for resource in module["resources"].as_array().into_iter().flatten() {
        if let Some(address) = resource["address"].as_str() {
            values.insert(address, resource);
        }
    }
    for child in module["child_modules"].as_array().into_iter().flatten() {
        module_resources(child, values);
    }
}

fn redact(value: &mut Value, mask: &Value) {
    match mask {
        Value::Bool(true) => *value = Value::Null,
        Value::Object(fields) => {
            if let Some(object) = value.as_object_mut() {
                for (key, mask) in fields {
                    redact(object.entry(key).or_insert(Value::Null), mask);
                }
            }
        }
        Value::Array(fields) => {
            if let Some(array) = value.as_array_mut() {
                for (item, mask) in array.iter_mut().zip(fields) {
                    redact(item, mask);
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn collect(plan: &Value, nodes: &[TerraformEntity]) -> Facts {
    let mut facts = Facts::default();
    if !nodes
        .iter()
        .any(|node| node.provider.source() == Some(PROVIDER))
    {
        return facts;
    }
    let mut values = BTreeMap::new();
    module_resources(&plan["planned_values"]["root_module"], &mut values);
    let mut prior = BTreeMap::new();
    module_resources(&plan["prior_state"]["values"]["root_module"], &mut prior);
    let changes: BTreeMap<_, _> = plan["resource_changes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|change| change["deposed"].is_null())
        .filter_map(|change| Some((change["address"].as_str()?, &change["change"])))
        .collect();
    let mut known = Vec::new();
    let mut reads = Vec::new();
    for (index, node) in nodes.iter().enumerate() {
        if node.provider.source() != Some(PROVIDER) || node.deposed_key.is_some() {
            continue;
        }
        let binding = node
            .provider_configuration
            .as_ref()
            .filter(|b| plan["configuration"]["provider_config"][&b.key]["full_name"] == PROVIDER);
        let address = node.address.as_str();
        if node.mode == EntityMode::Data {
            let change = changes.get(address).copied();
            let read_values = values.get(address).copied().or_else(|| {
                prior.get(address).copied().filter(|resource| {
                    change.is_none()
                        && resource["mode"] == "data"
                        && resource["provider_name"] == PROVIDER
                })
            });
            if let Some(key) = binding
                .and_then(|b| reads::identity(&node.resource_type, &b.key, change, read_values))
            {
                reads.push((index, key));
            }
            continue;
        }
        let Some(ty) = resource_type(&node.resource_type) else {
            continue;
        };
        let mut data = if let Some(change) = changes.get(address) {
            let mut after = change["after"].clone();
            workloads::normalize_labels(&mut after, ty.kind);
            redact(&mut after, &change["after_unknown"]);
            redact(&mut after, &change["after_sensitive"]);
            after
        } else if let Some(resource) = values.get(address) {
            let mut data = resource["values"].clone();
            workloads::normalize_labels(&mut data, ty.kind);
            data
        } else {
            continue;
        };
        if let Some(resource) = values.get(address) {
            redact(&mut data, &resource["sensitive_values"]);
        }
        if ty.kind == "Manifest" {
            manifest::describe(index, &data, &mut facts);
            if manifest::native(&data) == Some("Namespace") {
                facts.containers.insert(index);
            }
        }
        let Some(binding) = binding else {
            continue;
        };
        known.push((index, ty, binding.key.as_str(), data));
    }
    let mut inventory = Objects {
        objects: Vec::new(),
        names: BTreeMap::new(),
    };
    for (index, ty, cluster, data) in &known {
        let metadata = if ty.kind == "Manifest" {
            &data["manifest"]["metadata"]
        } else {
            let metadata = &data["metadata"];
            metadata
                .as_array()
                .and_then(|items| items.first())
                .unwrap_or(metadata)
        };
        let namespace = metadata["namespace"]
            .as_str()
            .filter(|name| ty.scope != "cluster" && !name.is_empty());
        let object = Object {
            ty: &nodes[*index].resource_type,
            data,
            index: *index,
            cluster,
            kind: ty.kind,
            namespace,
            name: metadata["name"].as_str(),
        };
        if let Some(name) = object.name.filter(|name| !name.is_empty()) {
            let native = manifest::native(data);
            if ty.scope == "cluster"
                || ty.scope == "namespaced" && namespace.is_some()
                || ty.kind == "Manifest"
                    && native
                        .is_some_and(|kind| manifest::cluster_kind(kind) == namespace.is_none())
            {
                inventory
                    .names
                    .entry((*cluster, native.unwrap_or(ty.kind), namespace, name))
                    .and_modify(|id| *id = None)
                    .or_insert(Some(*index));
            }
        }
        inventory.objects.push(object);
    }
    manifest::resolve_identities(&inventory, &reads, &mut facts);
    for object in &inventory.objects {
        storage::relations(object, &inventory, &mut facts);
        workloads::relations(object, &inventory, &mut facts);
        network::relations(object, &inventory, &mut facts);
        access::relations(object, &inventory, &mut facts);
        if let Some(parent) = object
            .namespace
            .and_then(|ns| inventory.named(object.cluster, "Namespace", None, ns))
        {
            if parent != object.index && object.kind != "Namespace" {
                facts
                    .links
                    .insert((parent, object.index, EdgeKind::Containment));
            }
        }
    }
    facts
}

pub(crate) fn apply(plan: &TerraformPlan, graph: &mut Graph) {
    if plan.kubernetes == Facts::default() {
        return;
    }
    let indexes: BTreeMap<_, _> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| ((n.address.clone(), n.deposed_key.clone()), i))
        .collect();
    let locate = |i: usize| indexes.get(&(plan.nodes[i].address.clone(), None)).copied();
    for &index in &plan.kubernetes.containers {
        if let Some(node) = locate(index) {
            graph.nodes[node].role = ResourceRole::Container;
        }
    }
    for (&member, &owner) in &plan.kubernetes.members {
        if let Some(member) = locate(member) {
            graph.nodes[member].member_owner = Some(crate::model::PresentationOwner {
                target: (&plan.nodes[owner]).into(),
                attribute: "metadata",
                label: "Managed object",
                section: "Partial management",
            });
        }
    }
    for (index, label, value) in &plan.kubernetes.notes {
        if let Some(node) = locate(*index) {
            graph.nodes[node]
                .references
                .push(crate::model::ResourceReference {
                    kind: crate::model::ReferenceKind::ConfiguredScope(value.clone()),
                    label,
                    attribute: label.to_string(),
                    show_spatial: true,
                    preserve_spatial: false,
                    targets: Vec::new(),
                    complete: true,
                    dependency: false,
                    issues: Default::default(),
                });
        }
    }
    let direct = plan
        .kubernetes
        .links
        .iter()
        .map(|&(from, to, kind)| (from, to, kind, from));
    let endpoints = plan
        .kubernetes
        .endpoint_services
        .iter()
        .map(|&(endpoint, service)| (service, endpoint, EdgeKind::Association, endpoint));
    for (source, target, kind, origin) in direct.chain(endpoints) {
        if let (Some(from), Some(to)) = (locate(source), locate(target)) {
            graph.edges.push(Edge {
                from,
                to,
                kind,
                change: (kind == EdgeKind::Association).then(|| crate::model::EdgeChange {
                    directionality: crate::model::Directionality::Directed,
                    address: plan.nodes[origin].address.clone(),
                    previous_address: plan.nodes[origin].previous_address.clone(),
                    metadata: plan.nodes[origin].metadata.clone(),
                    action: plan.nodes[origin].action,
                }),
            });
        }
    }
}
