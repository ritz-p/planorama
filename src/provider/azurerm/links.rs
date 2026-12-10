use super::{Facts, PROVIDER, arm, role, rules};
use crate::model::{Action, AttributeReference, EdgeKind, EntityMode, TerraformEntity};
use serde_json::Value;
use std::collections::BTreeMap;

struct Resolver<'a> {
    nodes: &'a [TerraformEntity],
    ids: &'a BTreeMap<(String, bool), Option<usize>>,
    facts: &'a mut Facts,
}

impl Resolver<'_> {
    fn connect(&mut self, i: usize, path: &str, p: usize) {
        if p == i
            || self.nodes[p].mode != EntityMode::Managed
            || self.nodes[p].provider.source() != Some(PROVIDER)
        {
            return;
        }
        let Some(kind) = rules::relation(
            &self.nodes[i].resource_type,
            path,
            &self.nodes[p].resource_type,
        ) else {
            return;
        };
        if kind == EdgeKind::Containment {
            self.facts.links.retain(|&(parent, child, k)| {
                child != i
                    || k != kind
                    || self.nodes[parent].resource_type != "azurerm_resource_group"
            });
        }
        let (from, to) = if matches!(kind, EdgeKind::Association | EdgeKind::EventTarget) {
            (i, p)
        } else {
            (p, i)
        };
        self.facts.links.insert((from, to, kind));
    }
    fn walk(&mut self, i: usize, path: &str, v: &Value, masks: [&Value; 3]) {
        if masks.contains(&&Value::Bool(true)) {
            return;
        }
        match v {
            Value::String(s) if s.starts_with('/') => {
                if let Some(p) = arm(s)
                    .and_then(|id| self.ids.get(&(id, self.nodes[i].action == Action::Delete)))
                    .copied()
                    .flatten()
                {
                    self.connect(i, path, p);
                }
            }
            Value::Array(items) => {
                for (j, item) in items.iter().enumerate() {
                    self.walk(i, path, item, masks.map(|m| &m[j]));
                }
            }
            Value::Object(fields) => {
                for (key, value) in fields {
                    let next = if path.is_empty() {
                        key.clone()
                    } else {
                        format!("{path}.{key}")
                    };
                    self.walk(i, &next, value, masks.map(|m| &m[key]));
                }
            }
            _ => {}
        }
    }
}

pub(super) fn collect<'a>(
    nodes: &[TerraformEntity],
    references: &[AttributeReference],
    ids: &BTreeMap<(String, bool), Option<usize>>,
    values: impl Fn(usize) -> (&'a Value, [&'a Value; 3]),
    facts: &mut Facts,
) {
    let mut resolver = Resolver { nodes, ids, facts };
    let mut principals = BTreeMap::new();
    for (i, n) in nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.resource_type == "azurerm_user_assigned_identity" && role(n).is_some())
    {
        let (v, m) = values(i);
        if let Some(id) = known_principal(v, m, "principal_id") {
            principals
                .entry((id, n.action == Action::Delete))
                .and_modify(|p| *p = None)
                .or_insert(Some(i));
        }
    }
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| role(n).is_some()) {
        let (v, m) = values(i);
        resolver.walk(i, "", v, m);
        if n.resource_type
            == "azurerm_network_interface_application_gateway_backend_address_pool_association"
            && m.iter()
                .all(|mask| mask != &&Value::Bool(true) && mask["backend_address_pool_id"] != true)
        {
            if let Some((parent, pool)) = v["backend_address_pool_id"]
                .as_str()
                .and_then(arm)
                .as_deref()
                .and_then(|id| id.rsplit_once("/backendaddresspools/"))
            {
                if let Some(Some(idx)) = ids.get(&(parent.to_owned(), n.action == Action::Delete)) {
                    if nodes[*idx].resource_type == "azurerm_application_gateway"
                        && super::gateway::has_pool(values(*idx), pool)
                    {
                        resolver.facts.links.insert((*idx, i, EdgeKind::Connection));
                    }
                }
            }
        }
        if matches!(
            n.resource_type.as_str(),
            "azurerm_role_assignment"
                | "azurerm_pim_active_role_assignment"
                | "azurerm_pim_eligible_role_assignment"
                | "azurerm_key_vault_access_policy"
        ) {
            let key = if n.resource_type == "azurerm_key_vault_access_policy" {
                "object_id"
            } else {
                "principal_id"
            };
            if let Some(Some(p)) = known_principal(v, m, key)
                .and_then(|id| principals.get(&(id, n.action == Action::Delete)))
            {
                resolver.connect(i, key, *p);
            }
        }
        if matches!(
            n.resource_type.as_str(),
            "azurerm_servicebus_subscription" | "azurerm_servicebus_queue"
        ) {
            for key in ["forward_to", "forward_dead_lettered_messages_to"] {
                if m.iter()
                    .any(|x| x == &&Value::Bool(true) || x[key] == true || x["id"] == true)
                {
                    continue;
                }
                let Some(name) = v[key]
                    .as_str()
                    .filter(|s| !s.is_empty() && !s.contains(['/', '?', '#']))
                else {
                    continue;
                };
                let Some(id) = v["id"].as_str().and_then(super::arm) else {
                    continue;
                };
                let Some((namespace, _)) = id
                    .split_once("/topics/")
                    .or_else(|| id.split_once("/queues/"))
                else {
                    continue;
                };
                let mut candidates = ["queues", "topics"].into_iter().filter_map(|kind| {
                    ids.get(&(
                        format!("{namespace}/{kind}/{}", name.to_ascii_lowercase()),
                        n.action == Action::Delete,
                    ))
                });
                if let Some(Some(target)) =
                    candidates.next().filter(|_| candidates.next().is_none())
                {
                    if i != *target
                        && matches!(
                            nodes[*target].resource_type.as_str(),
                            "azurerm_servicebus_queue" | "azurerm_servicebus_topic"
                        )
                    {
                        resolver
                            .facts
                            .links
                            .insert((i, *target, EdgeKind::EventTarget));
                    }
                }
            }
        }
        if n.resource_type == "azurerm_application_gateway" {
            super::gateway::routes(i, v, m, resolver.facts);
        }
        if n.action == Action::Delete {
            continue;
        }
        for r in references
            .iter()
            .filter(|r| r.target == i && r.complete && r.issues.is_empty())
        {
            let [p] = r.sources.as_slice() else {
                continue;
            };
            if nodes[*p].action == Action::Delete {
                continue;
            }
            let field = if r.attribute.ends_with("_name") {
                "name"
            } else if r.attribute.ends_with("_id")
                || r.attribute.ends_with("_ids")
                || matches!(r.attribute.as_str(), "scope" | "scopes" | "databases")
            {
                "id"
            } else {
                continue;
            };
            if !r.source_attributes.iter().eq([field]) {
                continue;
            }
            if field == "name"
                && (n.provider_configuration.is_none()
                    || n.provider_configuration != nodes[*p].provider_configuration)
            {
                continue;
            }
            let (target, _) = values(*p);
            if v.get(&r.attribute)
                .and_then(Value::as_str)
                .zip(target[field].as_str())
                .is_some_and(|(a, b)| !a.eq_ignore_ascii_case(b))
            {
                continue;
            }
            resolver.connect(i, &r.attribute, *p);
        }
    }
    for (i, _) in nodes.iter().enumerate().filter(|(_, n)| {
        matches!(
            n.resource_type.as_str(),
            "azurerm_lb_rule" | "azurerm_lb_nat_rule" | "azurerm_lb_outbound_rule"
        ) && role(n).is_some()
    }) {
        let mut owners = resolver
            .facts
            .links
            .iter()
            .filter(|(p, c, k)| {
                *c == i && *k == EdgeKind::Containment && nodes[*p].resource_type == "azurerm_lb"
            })
            .map(|(p, _, _)| *p);
        if let Some(owner) = owners.next().filter(|_| owners.next().is_none()) {
            super::gateway::frontend(i, values(i), values(owner), resolver.facts);
        }
    }
    for (i, _) in nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.resource_type == "azurerm_virtual_network" && role(n).is_some())
    {
        let (v, m) = values(i);
        if m.iter()
            .any(|mask| mask == &&Value::Bool(true) || mask["subnet"] == true)
        {
            continue;
        }
        let children: Vec<_> = resolver
            .facts
            .links
            .iter()
            .filter(|(parent, child, k)| {
                *parent == i
                    && *k == EdgeKind::Containment
                    && nodes[*child].resource_type == "azurerm_subnet"
            })
            .map(|(_, c, _)| values(*c).0)
            .collect();
        for (index, subnet) in v["subnet"].as_array().into_iter().flatten().enumerate() {
            if m.iter()
                .any(|mask| mask["subnet"][index] == true || mask["subnet"][index]["name"] == true)
            {
                continue;
            }
            if let Some(name) = subnet["name"].as_str().filter(|name| {
                !name.is_empty()
                    && !children.iter().any(|child| {
                        child["name"]
                            .as_str()
                            .is_none_or(|child_name| child_name.eq_ignore_ascii_case(name))
                    })
            }) {
                resolver
                    .facts
                    .notes
                    .push((i, "subnet", "Inline subnet", name.to_owned()));
            }
        }
    }
    super::analytics::collect(nodes, &values, resolver.facts);
}

fn known_principal(v: &Value, masks: [&Value; 3], key: &str) -> Option<String> {
    if masks
        .iter()
        .any(|mask| mask == &&Value::Bool(true) || mask[key] == true)
    {
        return None;
    }
    let id = v[key].as_str()?;
    super::subscription(id)?;
    Some(id.to_ascii_lowercase())
}
