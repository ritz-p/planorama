use crate::model::{Action, AttributeReference, ConfiguredValueMatch, EntityMode, TerraformEntity};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub(crate) const STABLE: &str = "registry.terraform.io/hashicorp/google";
pub(crate) const BETA: &str = "registry.terraform.io/hashicorp/google-beta";

type Key = (&'static str, &'static str, &'static str);
#[derive(Clone, Copy)]
struct Drawing {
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

fn values<'a>(change: &'a Value, key: &str) -> Option<&'a str> {
    if ["after_unknown", "after_sensitive"].iter().any(|k| {
        let mask = &change[k];
        mask == true || (!mask[key].is_null() && mask[key] != false)
    }) {
        return None;
    }
    change["after"][key].as_str().filter(|s| !s.is_empty())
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

pub(crate) fn resolve(
    plan: &Value,
    nodes: &mut [TerraformEntity],
    references: &[AttributeReference],
    matches: &mut Vec<ConfiguredValueMatch>,
) {
    if !nodes.iter().any(|n| drawing(n).is_some()) {
        return;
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
        for key in change["after"]
            .as_object()
            .into_iter()
            .flat_map(|o| o.keys())
        {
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
}
