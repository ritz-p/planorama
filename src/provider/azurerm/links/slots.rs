use super::{Facts, arm, conflicting_groups, text};
use crate::model::{Action, EdgeKind, TerraformEntity};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const BINDING: &str = "azurerm_app_service_slot_virtual_network_swift_connection";

fn slot_type(ty: &str) -> bool {
    matches!(
        ty,
        "azurerm_app_service_slot"
            | "azurerm_function_app_slot"
            | "azurerm_linux_web_app_slot"
            | "azurerm_windows_web_app_slot"
            | "azurerm_linux_function_app_slot"
            | "azurerm_windows_function_app_slot"
    )
}

#[derive(Default)]
pub(super) struct Slots {
    apps: BTreeMap<usize, usize>,
    slots: BTreeMap<usize, usize>,
}

impl Slots {
    pub(super) fn record(
        &mut self,
        child: usize,
        field: &str,
        target: usize,
        nodes: &[TerraformEntity],
    ) -> bool {
        if nodes[child].resource_type != BINDING {
            return false;
        }
        let ty = nodes[target].resource_type.as_str();
        match field {
            "app_service_id" => {
                if matches!(
                    ty,
                    "azurerm_app_service"
                        | "azurerm_function_app"
                        | "azurerm_linux_web_app"
                        | "azurerm_windows_web_app"
                        | "azurerm_linux_function_app"
                        | "azurerm_windows_function_app"
                ) {
                    self.apps.insert(child, target);
                }
            }
            "slot_name" => {
                if slot_type(ty) {
                    self.slots.insert(child, target);
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn collect<'a>(
        &self,
        nodes: &[TerraformEntity],
        values_at: &impl Fn(usize, bool) -> (&'a Value, [&'a Value; 3]),
        facts: &mut Facts,
    ) {
        if !nodes
            .iter()
            .any(|n| n.resource_type == BINDING && super::role(n).is_some())
        {
            return;
        }
        let values =
            |i: usize, before| values_at(i, before && nodes[i].action != Action::Unchanged);
        let mut named = BTreeMap::<(String, bool), Vec<usize>>::new();
        for (i, n) in nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| slot_type(&n.resource_type) && super::role(n).is_some())
        {
            for before in [false, true] {
                if matches!(n.action, Action::Create | Action::Delete)
                    && before != (n.action == Action::Delete)
                {
                    continue;
                }
                if let Some(name) = text(values(i, before), "name") {
                    named
                        .entry((name.to_ascii_lowercase(), before))
                        .or_default()
                        .push(i);
                }
            }
        }
        let placed: BTreeSet<_> = facts
            .links
            .iter()
            .filter_map(|&(p, i, k)| {
                (k == EdgeKind::Containment && slot_type(&nodes[p].resource_type)).then_some(i)
            })
            .collect();
        let mut links = Vec::new();
        for (i, n) in nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.resource_type == BINDING && super::role(n).is_some())
        {
            if placed.contains(&i) {
                continue;
            }
            let before = n.action == Action::Delete;
            let v = values(i, before);
            let explicit = self.slots.get(&i);
            let candidates = match explicit {
                Some(slot) => std::slice::from_ref(slot),
                None => {
                    let Some(slots) = text(v, "slot_name")
                        .and_then(|s| named.get(&(s.to_ascii_lowercase(), before)))
                    else {
                        continue;
                    };
                    slots.as_slice()
                }
            };
            let owner = text(v, "app_service_id").and_then(arm);
            let slot = super::super::unique_matching(candidates, |p| {
                let candidate = values(p, before);
                let slot_id = text(candidate, "id").and_then(arm);
                if let (Some(binding), Some(slot)) = (text(v, "id").and_then(arm), &slot_id) {
                    return binding
                        .rsplit_once("/config/")
                        .is_some_and(|(owner, _)| owner == slot);
                }
                let slot_owner = slot_id
                    .as_ref()
                    .and_then(|id| id.rsplit_once("/slots/").map(|(app, _)| app.to_owned()))
                    .or_else(|| {
                        ["app_service_id", "function_app_id"]
                            .iter()
                            .find_map(|key| text(candidate, key).and_then(arm))
                    });
                if let (Some(app), Some(slot_app)) = (&owner, &slot_owner) {
                    return app == slot_app;
                }
                if before && matches!(nodes[p].action, Action::Update | Action::Replace) {
                    return false;
                }
                self.apps.get(&i).is_some_and(|app| {
                    facts.links.contains(&(*app, p, EdgeKind::Containment))
                        && !conflicting_groups(values(*app, before), candidate)
                })
            });
            if let Some(slot) = slot {
                links.push((slot, i, EdgeKind::Containment));
            }
        }
        let children: BTreeSet<_> = links.iter().map(|&(_, i, _)| i).collect();
        facts.links.retain(|&(p, i, k)| {
            k != EdgeKind::Containment
                || !children.contains(&i)
                || slot_type(&nodes[p].resource_type)
        });
        facts.links.extend(links);
    }
}
