use super::{Facts, arm, role};
use crate::model::{Action, EdgeKind, TerraformEntity};
use serde_json::Value;
use std::collections::BTreeMap;

fn visible(masks: [&Value; 3], field: &str) -> bool {
    masks
        .iter()
        .all(|m| m != &&Value::Bool(true) && m[field] != true)
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum OwnerScope {
    Managed(usize),
    Arm(String),
}

fn register_name<S: Clone + Ord>(
    map: &mut BTreeMap<(S, String, bool), Option<usize>>,
    scope: S,
    name: &str,
    action: Action,
    index: usize,
) {
    for before in [false, true] {
        if action != Action::Unchanged && before != (action == Action::Delete) {
            continue;
        }
        map.entry((scope.clone(), name.to_ascii_lowercase(), before))
            .and_modify(|idx| *idx = None)
            .or_insert(Some(index));
    }
}

pub(super) fn collect<'a>(
    nodes: &[TerraformEntity],
    values: &impl Fn(usize) -> (&'a Value, [&'a Value; 3]),
    facts: &mut Facts,
) {
    let mut owners = BTreeMap::new();
    for &(parent, child, kind) in &facts.links {
        if kind == EdgeKind::Containment
            && matches!(
                nodes[parent].resource_type.as_str(),
                "azurerm_data_factory" | "azurerm_iothub"
            )
        {
            owners
                .entry((child, nodes[parent].resource_type.as_str()))
                .and_modify(|p| *p = None)
                .or_insert(Some(parent));
        }
    }
    let owner_scope = |idx: usize, ty: &str, field: &str| {
        let (v, m) = values(idx);
        if !visible([m[0], &Value::Null, m[2]], field) {
            return None;
        }
        if let Some(owner) = owners.get(&(idx, ty)) {
            return owner.map(OwnerScope::Managed);
        }
        if !field.ends_with("_id") || !visible(m, field) {
            return None;
        }
        v[field].as_str().and_then(arm).map(OwnerScope::Arm)
    };
    let mut endpoints = BTreeMap::new();
    let mut datasets = BTreeMap::new();
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| role(n).is_some()) {
        let (v, m) = values(i);

        if !visible(m, "name") {
            continue;
        }
        let Some(name) = v["name"].as_str() else {
            continue;
        };
        if n.resource_type.starts_with("azurerm_iothub_endpoint_") {
            if let Some(id) = owner_scope(i, "azurerm_iothub", "iothub_id") {
                register_name(&mut endpoints, id, name, n.action, i);
            }
        } else if n.resource_type.starts_with("azurerm_data_factory_dataset_")
            || n.resource_type == "azurerm_data_factory_custom_dataset"
        {
            if let Some(scope) = owner_scope(i, "azurerm_data_factory", "data_factory_id") {
                register_name(&mut datasets, scope, name, n.action, i);
            }
        }
    }
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| role(n).is_some()) {
        let (v, m) = values(i);
        let deleted = n.action == Action::Delete;
        if n.resource_type == "azurerm_data_factory_pipeline" && visible(m, "activities_json") {
            let Some(factory) = owner_scope(i, "azurerm_data_factory", "data_factory_id") else {
                continue;
            };
            let Some(activities) = v["activities_json"]
                .as_str()
                .and_then(|s| serde_json::from_str::<Vec<Value>>(s).ok())
            else {
                continue;
            };
            let mut pending: Vec<_> = activities.iter().collect();
            while let Some(activity) = pending.pop() {
                let properties = &activity["typeProperties"];
                let children: &[&str] = match activity["type"].as_str() {
                    Some("ForEach" | "Until") => &["activities"],
                    Some("IfCondition") => &["ifTrueActivities", "ifFalseActivities"],
                    Some("Switch") => &["defaultActivities"],
                    _ => &[],
                };
                for key in children {
                    pending.extend(properties[key].as_array().into_iter().flatten());
                }
                if activity["type"] == "Switch" {
                    for case in properties["cases"].as_array().into_iter().flatten() {
                        pending.extend(case["activities"].as_array().into_iter().flatten());
                    }
                }
                for field in ["inputs", "outputs"] {
                    let lookup = (field == "inputs" && activity["type"] == "Lookup")
                        .then(|| &properties["dataset"]);
                    for reference in activity[field]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .chain(lookup)
                        .filter(|r| r["type"] == "DatasetReference")
                    {
                        let Some(name) = reference["referenceName"]
                            .as_str()
                            .filter(|s| !s.starts_with('@'))
                        else {
                            continue;
                        };
                        if let Some(Some(target)) =
                            datasets.get(&(factory.clone(), name.to_ascii_lowercase(), deleted))
                        {
                            let link = if field == "inputs" {
                                (*target, i, EdgeKind::EventSource)
                            } else {
                                (i, *target, EdgeKind::EventTarget)
                            };
                            facts.links.insert(link);
                        }
                    }
                }
            }
        }
        if n.resource_type == "azurerm_iothub_route" && visible(m, "endpoint_names") {
            let Some(parent) = owner_scope(i, "azurerm_iothub", "iothub_name") else {
                continue;
            };
            for (j, name) in v["endpoint_names"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
            {
                if m.iter().any(|m| m["endpoint_names"][j] == true) {
                    continue;
                }
                if let Some(Some(to)) = name
                    .as_str()
                    .and_then(|s| endpoints.get(&(parent.clone(), s.to_ascii_lowercase(), deleted)))
                {
                    facts.links.insert((i, *to, EdgeKind::EventTarget));
                }
            }
        }
    }
}
