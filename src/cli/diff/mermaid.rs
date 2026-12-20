use super::{Comparison, Key, Names};
use serde_json::json;
use std::collections::BTreeMap;

fn name(k: &Key, names: &Names<'_>) -> String {
    if let Some(ids) = names {
        return format!(
            "{} {}",
            if k.component { "Component" } else { "Resource" },
            ids[k]
        );
    }
    let mut label = if k.state == "default" {
        k.address.clone()
    } else {
        format!("{}: {}", k.state, k.address)
    };
    if let Some(deposed) = &k.deposed {
        label.push_str(&format!(" (deposed {deposed})"));
    }
    label
}

pub(super) fn render(diff: &Comparison, names: &Names<'_>) -> Result<String, String> {
    let identity = |key: &Key| super::report_identity(key, names);
    let mut nodes = BTreeMap::new();
    let mut links = Vec::new();
    for (change, edges) in [
        ("added", &diff.added_links),
        ("removed", &diff.removed_links),
    ] {
        for edge in edges {
            for key in [&edge.from, &edge.to] {
                nodes.entry(key).or_insert(("unchanged", name(key, names)));
            }
            links.push(json!({"from":identity(&edge.from),"to":identity(&edge.to),"kind":format!("{change} {}",edge.kind),"direction":edge.direction,"change":change}));
        }
    }
    for k in &diff.added {
        nodes.insert(k, ("create", format!("Added: {}", name(k, names))));
    }
    for k in &diff.removed {
        nodes.insert(k, ("delete", format!("Removed: {}", name(k, names))));
    }
    for k in &diff.unknown {
        nodes.insert(k, ("unknown", format!("Unknown: {}", name(k, names))));
    }
    for change in &diff.changed {
        let mut text = name(&change.after, names);
        if change.before != change.after && names.is_none() {
            text = format!("{} to {text}", name(&change.before, names));
        }
        if !change.fields.is_empty() {
            text.push_str(&format!(" ({})", change.fields.join(", ")));
        }
        nodes.insert(&change.after, ("update", format!("Changed: {text}")));
    }
    let mut rows = nodes
        .into_iter()
        .map(|(key, (action, address))| json!({"identity":identity(key),"action":action,"address":address}))
        .collect::<Vec<_>>();
    for reason in &diff.limitations {
        rows.push(json!({"identity":reason,"address":reason,"action":"unknown"}));
    }
    if rows.is_empty() {
        rows.push(json!({"identity":"empty","address":"No architecture changes"}));
    }
    crate::mermaid::render(rows.iter(), &links)
}
