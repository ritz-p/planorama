use crate::model::{Action, AttributeReference, ConfiguredValueMatch, EntityMode, TerraformEntity};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub(crate) const STABLE: &str = "registry.terraform.io/hashicorp/google";
pub(crate) const BETA: &str = "registry.terraform.io/hashicorp/google-beta";

type Key = (&'static str, &'static str, &'static str);
#[derive(Clone, Copy)]
struct Drawing {
    implemented: bool,
    service: &'static str,
    shape: &'static str,
    owner: &'static str,
}

fn drawing(entity: &TerraformEntity) -> Option<Drawing> {
    static TABLE: OnceLock<BTreeMap<Key, Drawing>> = OnceLock::new();
    let source = entity.provider.source()?;
    if !matches!(source, STABLE | BETA) {
        return None;
    }
    let mode = match entity.mode {
        EntityMode::Managed => "managed",
        EntityMode::Data => "data",
    };
    TABLE
        .get_or_init(|| {
            include_str!("google/resources.tsv")
                .lines()
                .skip(1)
                .map(|row| {
                    let fields: Vec<_> = row.split('\t').collect();
                    (
                        (fields[0], fields[1], fields[2]),
                        Drawing {
                            implemented: fields[8] == "implemented",
                            service: fields[3],
                            owner: fields[4],
                            shape: fields[6],
                        },
                    )
                })
                .collect()
        })
        .get(&(source, mode, entity.resource_type.as_str()))
        .copied()
}

fn path(value: &str) -> Option<&str> {
    let path = [
        "https://www.googleapis.com/compute/v1/",
        "https://compute.googleapis.com/compute/v1/",
        "https://compute.googleapis.com/compute/beta/",
        "https://www.googleapis.com/compute/beta/",
        "//compute.googleapis.com/",
    ]
    .iter()
    .find_map(|base| value.strip_prefix(base))
    .unwrap_or(value);
    if !path.starts_with("projects/")
        || path
            .split('/')
            .any(|s| s.is_empty() || matches!(s, "." | "..") || s.contains(['?', '#', ':']))
    {
        return None;
    }
    Some(path)
}

fn expected(field: &str) -> Option<(&'static str, &'static str)> {
    match field {
        "network" => Some(("network", "google_compute_network")),
        "subnetwork" => Some(("subnetwork", "google_compute_subnetwork")),
        "topic" => Some(("topic", "google_pubsub_topic")),
        "crypto_key_id" => Some(("crypto_key_id", "google_kms_crypto_key")),
        "key_ring" => Some(("key_ring", "google_kms_key_ring")),
        "secret" => Some(("secret", "google_secret_manager_secret")),
        "backend_service" => Some(("backend_service", "google_compute_backend_service")),
        "url_map" => Some(("url_map", "google_compute_url_map")),
        "instance_template" => Some(("instance_template", "google_compute_instance_template")),
        _ => None,
    }
}

fn known_value<'a>(change: &'a Value, key: &str) -> Option<&'a Value> {
    if ["after_unknown", "after_sensitive"].iter().any(|k| {
        let mask = &change[k];
        mask == true || (!mask[key].is_null() && mask[key] != false)
    }) {
        return None;
    }
    change["after"].get(key)
}

fn values<'a>(change: &'a Value, key: &str) -> Option<&'a str> {
    known_value(change, key)?.as_str().filter(|s| !s.is_empty())
}

fn identity<'a>(ty: &str, value: &'a str) -> Option<&'a str> {
    let id = path(value)?;
    let parts: Vec<_> = id.split('/').collect();
    let valid = match parts.as_slice() {
        ["projects", _, "global", "networks", _] => ty == "google_compute_network",
        ["projects", _, "regions", _, "subnetworks", _] => ty == "google_compute_subnetwork",
        ["projects", _, "global", "backendServices", _] => ty == "google_compute_backend_service",
        ["projects", _, "global", "urlMaps", _] => ty == "google_compute_url_map",
        ["projects", _, "global", "instanceTemplates", _] => {
            ty == "google_compute_instance_template"
        }
        ["projects", _, "topics", _] => ty == "google_pubsub_topic",
        ["projects", _, "secrets", _] => ty == "google_secret_manager_secret",
        ["projects", _, "locations", _, "keyRings", _] => ty == "google_kms_key_ring",
        [
            "projects",
            _,
            "locations",
            _,
            "keyRings",
            _,
            "cryptoKeys",
            _,
        ] => ty == "google_kms_crypto_key",
        _ => false,
    };
    valid.then_some(id)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    parents: BTreeSet<(usize, usize)>,
}

enum ProjectKey<'a> {
    Id(&'a str),
    Number(u64),
}

fn project_key(value: &Value) -> Option<ProjectKey<'_>> {
    if let Some(number) = value.as_u64() {
        return Some(ProjectKey::Number(number));
    }
    let raw = value.as_str()?;
    let key = raw.strip_prefix("projects/").unwrap_or(raw);
    if key.is_empty() || key.contains('/') {
        return None;
    }
    if key.bytes().all(|b| b.is_ascii_digit()) {
        return key.parse().ok().map(ProjectKey::Number);
    }
    Some(ProjectKey::Id(key))
}

fn project_conflicts(source: &Value, target: &Value) -> bool {
    let Some(project) = known_value(target, "project").and_then(project_key) else {
        return false;
    };
    let mut conflict = false;
    for field in ["project_id", "number", "id"] {
        let candidate = known_value(source, field).and_then(project_key);
        match (&project, candidate) {
            (ProjectKey::Id(a), Some(ProjectKey::Id(b))) => conflict = *a != b,
            (ProjectKey::Number(a), Some(ProjectKey::Number(b))) => conflict = *a != b,
            _ => continue,
        }
        if !conflict {
            return false;
        }
    }
    conflict
}

fn conflicts(source: &Value, target: &Value, ty: &str, field: &str) -> bool {
    let differs = |left, right| {
        values(source, left)
            .zip(values(target, right))
            .is_some_and(|(a, b)| a != b)
    };
    if ty == "google_project" {
        return project_conflicts(source, target);
    }
    if ty == "google_folder" {
        return false;
    }
    if differs("project", "project") {
        return true;
    }
    if ty == "google_container_cluster" && differs("location", "location") {
        return true;
    }
    match field {
        "dataset_id" => differs("dataset_id", field),
        "cluster" | "instance" | "bucket" => {
            values(target, field).is_some_and(|name| !name.contains('/')) && differs("name", field)
        }
        _ => false,
    }
}

fn collect_parents(
    nodes: &[TerraformEntity],
    references: &[AttributeReference],
    changes: &BTreeMap<&str, &Value>,
) -> Facts {
    let mut facts = Facts::default();
    for r in references {
        if !r.complete || r.sources.len() != 1 || !r.has_references {
            continue;
        }
        let Some(&p) = r.sources.first() else {
            continue;
        };
        let s = &nodes[p];
        let t = &nodes[r.target];
        if role(s) != Some(crate::model::ResourceRole::Container)
            || role(t).is_none()
            || t.mode != EntityMode::Managed
            || r.source_attributes.len() != 1
            || !r
                .source_attributes
                .iter()
                .all(|key| match s.resource_type.as_str() {
                    "google_project" => matches!(key.as_str(), "project_id" | "id" | "number"),
                    "google_folder" => matches!(key.as_str(), "name" | "folder_id" | "id"),
                    "google_bigquery_dataset" => matches!(key.as_str(), "dataset_id" | "id"),
                    _ => matches!(key.as_str(), "name" | "id"),
                })
            || !parent(&s.resource_type, &t.resource_type, &r.attribute)
        {
            continue;
        }
        if s.deposed_key.is_none() && t.deposed_key.is_none() {
            if let (Some(source), Some(target)) = (
                changes.get(s.address.as_str()),
                changes.get(t.address.as_str()),
            ) {
                if conflicts(source, target, &s.resource_type, &r.attribute) {
                    continue;
                }
            }
        }
        facts.parents.insert((p, r.target));
    }
    facts
}

pub(crate) fn resolve(
    plan: &Value,
    nodes: &mut [TerraformEntity],
    references: &[AttributeReference],
    matches: &mut Vec<ConfiguredValueMatch>,
) -> Facts {
    if !nodes.iter().any(|n| drawing(n).is_some()) {
        return Facts::default();
    }
    let changes: BTreeMap<_, _> = plan["resource_changes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["deposed"].is_null())
        .filter_map(|r| Some((r["address"].as_str()?, &r["change"])))
        .collect();
    let known: Vec<_> = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let d = drawing(n)?;
            if n.action == Action::Delete
                || n.deposed_key.is_some()
                || d.service.is_empty()
                || d.owner.is_empty()
                || d.shape.is_empty()
            {
                return None;
            }
            Some((i, n, *changes.get(n.address.as_str())?))
        })
        .collect();
    let mut ids = BTreeMap::<_, BTreeSet<usize>>::new();
    for &(i, n, change) in &known {
        if n.mode != EntityMode::Managed {
            continue;
        }
        let ty = n.resource_type.as_str();
        let paths: BTreeSet<_> = ["id", "self_link"]
            .iter()
            .filter_map(|k| identity(ty, values(change, k)?))
            .collect();
        if paths.len() != 1 {
            continue;
        }
        let Some(id) = paths.first() else { continue };
        let parts: Vec<_> = id.split('/').collect();
        if values(change, "project").is_some_and(|v| v != parts[1])
            || (parts[2] == "regions" && values(change, "region").is_some_and(|v| v != parts[3]))
        {
            continue;
        }
        ids.entry((ty, *id)).or_default().insert(i);
    }
    let mut notes = Vec::new();
    for (consumer, _, change) in known {
        let keys = ["after", "after_unknown"]
            .into_iter()
            .filter_map(|field| change[field].as_object())
            .flat_map(|fields| fields.keys())
            .collect::<BTreeSet<_>>();
        for key in keys {
            let Some((attribute, ty)) = expected(key) else {
                continue;
            };
            if change["after"][key].is_null()
                && change["after_unknown"] != true
                && change["after_unknown"][key] != true
            {
                continue;
            }
            if references
                .iter()
                .any(|r| r.target == consumer && r.attribute == *key && r.has_references)
            {
                continue;
            }
            let id = values(change, key).and_then(|v| identity(ty, v));
            let sources = id.and_then(|id| ids.get(&(ty, id)));
            let reason = match sources {
                Some(candidates) if candidates.len() == 1 && !candidates.contains(&consumer) => {
                    if let Some(&source) = candidates.first() {
                        matches.push(ConfiguredValueMatch {
                            consumer,
                            source,
                            attribute,
                        });
                    }
                    continue;
                }
                Some(_) => "ambiguous or self reference",
                None if id.is_some() => "no matching managed resource",
                None => "incomplete or unavailable identifier",
            };
            notes.push((consumer, attribute, reason));
        }
    }
    for (i, attribute, reason) in notes {
        nodes[i].configured_scopes.push((
            attribute,
            "Unresolved Google reference",
            format!("{attribute} ({reason})"),
        ));
    }
    collect_parents(nodes, references, &changes)
}

pub(crate) fn role(entity: &TerraformEntity) -> Option<crate::model::ResourceRole> {
    use crate::model::ResourceRole;
    let d = drawing(entity)?;
    if !d.implemented {
        return None;
    }
    match d.shape {
        "container" => Some(ResourceRole::Container),
        "connection" => Some(ResourceRole::Connector),
        "individual" | "read-object" | "read-policy" | "read-list" | "read-calculated" => {
            Some(ResourceRole::Node)
        }
        _ => None,
    }
}

fn parent(source: &str, target: &str, field: &str) -> bool {
    matches!(
        (source, target, field),
        ("google_folder", "google_folder", "parent")
            | ("google_folder", "google_project", "folder_id")
            | (
                "google_container_cluster",
                "google_container_node_pool",
                "cluster"
            )
            | (
                "google_storage_bucket",
                "google_storage_bucket_object",
                "bucket"
            )
            | (
                "google_sql_database_instance",
                "google_sql_database",
                "instance"
            )
            | (
                "google_spanner_instance",
                "google_spanner_database",
                "instance"
            )
            | (
                "google_bigquery_dataset",
                "google_bigquery_table",
                "dataset_id"
            )
            | ("google_kms_key_ring", "google_kms_crypto_key", "key_ring")
            | (
                "google_kms_crypto_key",
                "google_kms_crypto_key_version",
                "crypto_key"
            )
            | (
                "google_secret_manager_secret",
                "google_secret_manager_secret_version",
                "secret"
            )
            | ("google_project", _, "project")
    )
}

fn label(ty: &str, field: &str) -> &'static str {
    match field {
        "network" => "VPC reference",
        "subnetwork" => "Subnet reference",
        "network_interface.network" => "NIC network",
        "network_interface.subnetwork" => "NIC subnet",
        "backend.group" => "Backend group",
        "backend_service" => "Backend service",
        "target" => "Configured target",
        "url_map" => "URL map",
        "default_service" => "Default backend",
        "host_project" => "Shared VPC host",
        "service_project" => "Shared VPC service project",
        "managed_zone" => "DNS zone",
        "cluster" => "Cluster reference",
        "source_image" => "Image source",
        "source_disk" => "Disk source",
        "boot_disk.source" => "Boot disk",
        "node_config.service_account" => "Node identity",
        "template.service_account" => "Runtime identity",
        "template.containers.image" => "Deployment image",
        "source_archive_bucket" => "Source bucket",
        "instance_template" => "Instance template",
        "source_instance_template" => "Template source",
        "bucket" => "Bucket reference",
        "instance" if ty.starts_with("google_sql_") || ty.starts_with("google_spanner_") => {
            "Database instance"
        }
        "instance" => "Instance reference",
        "master_instance_name" => "Replica source",
        "source_instance" => "Backup source",
        "database" => "Database reference",
        "encryption_key_name" => "Encryption key",
        "private_network" => "Private network",
        "backup" => "Backup reference",
        "dataset_id" => "Dataset",
        "topic" => "Subscription topic",
        "dead_letter_policy.dead_letter_topic" => "Dead-letter topic",
        "push_config.push_endpoint" => "Push endpoint",
        "destination_table" => "Configured output",
        "input_data_config" => "Configured input",
        "model" => "Model reference",
        "endpoint" => "Configured endpoint",
        "event_trigger.pubsub_topic" => "Event topic",
        "subscription" => "Subscription reference",
        "key_ring" => "Key ring",
        "crypto_key" => "Key reference",
        "crypto_key_id" => "Encryption key",
        "secret" => "Secret reference",
        "destination" => "Log sink destination",
        "notification_channels" => "Notification channel",
        "certificate" => "Certificate reference",
        "project" | "project_id" => "Project reference",
        "parent" | "folder_id" | "org_id" => "Hierarchy reference",
        "member" | "members" => "IAM principal",
        "role" => "IAM role",
        "service_account" | "service_account_id" | "service_account.email" => "Service account",
        _ if ty.contains("_iam_") => "IAM target",
        _ => "Configuration reference",
    }
}

pub(crate) fn apply(plan: &crate::model::TerraformPlan, graph: &mut crate::model::Graph) {
    use crate::model::{Edge, EdgeKind};
    if !plan.nodes.iter().any(|n| role(n).is_some()) {
        return;
    }
    let indexes: BTreeMap<_, _> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| ((n.address.clone(), n.deposed_key.clone()), i))
        .collect();
    let reads: BTreeSet<_> = plan
        .nodes
        .iter()
        .filter(|n| n.mode == EntityMode::Data)
        .map(|n| (&n.address, &n.deposed_key))
        .collect();
    let mut parents = BTreeMap::<usize, BTreeSet<(usize, bool)>>::new();
    for entity in &plan.nodes {
        let Some(d) = drawing(entity).filter(|d| d.implemented) else {
            continue;
        };
        let Some(&i) = indexes.get(&(entity.address.clone(), entity.deposed_key.clone())) else {
            continue;
        };
        let node = &mut graph.nodes[i];
        node.service_name = Some(d.service);
        if entity.mode == EntityMode::Data {
            let kind = match d.shape {
                "read-policy" => "Data · policy generation",
                "read-calculated" => "Data · configuration or calculation",
                "read-list" => "Data · collection lookup",
                _ => "Data · resource lookup",
            };
            node.references.push(crate::model::ResourceReference {
                kind: crate::model::ReferenceKind::Information,
                preserve_spatial: false,
                show_spatial: true,
                attribute: "data".into(),
                label: kind,
                targets: Vec::new(),
                complete: true,
                dependency: false,
                issues: Default::default(),
            });
        }
        for r in &mut node.references {
            if r.dependency || r.kind != crate::model::ReferenceKind::Configured {
                continue;
            }
            r.label = if entity.mode == EntityMode::Data {
                "Lookup input"
            } else if r.targets.iter().all(|target| {
                target.state.is_none()
                    && reads.contains(&(&target.id.address, &target.id.deposed_key))
            }) && !r.targets.is_empty()
            {
                "Data result"
            } else {
                label(&node.resource_type, &r.attribute)
            };
            r.show_spatial = true;
        }
    }
    for &(source, target) in &plan.google.parents {
        let s = &plan.nodes[source];
        let t = &plan.nodes[target];
        let lookup = |e: &TerraformEntity| {
            indexes
                .get(&(e.address.clone(), e.deposed_key.clone()))
                .copied()
        };
        if let (Some(from), Some(to)) = (lookup(s), lookup(t)) {
            if from != to {
                parents
                    .entry(to)
                    .or_default()
                    .insert((from, s.resource_type == "google_project"));
            }
        }
    }
    for (to, options) in parents {
        let specific = options.iter().any(|(_, project)| !*project);
        let mut matching = options.iter().filter(|(_, project)| *project != specific);
        let Some(&(from, _)) = matching.next() else {
            continue;
        };
        if matching.next().is_some() {
            continue;
        }
        let mut ancestor = from;
        let mut seen = BTreeSet::new();
        while seen.insert(ancestor) {
            let Some(edge) = graph
                .edges
                .iter()
                .find(|e| e.to == ancestor && e.kind == EdgeKind::Containment)
            else {
                break;
            };
            ancestor = edge.from;
        }
        if seen.contains(&to) {
            continue;
        }
        graph
            .edges
            .retain(|e| !(e.from == from && e.to == to && e.kind == EdgeKind::Dependency));
        graph.edges.push(Edge {
            from,
            to,
            kind: EdgeKind::Containment,
            change: None,
        });
    }
}
