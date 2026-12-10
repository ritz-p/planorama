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
                    if path != "load_balancer_frontend_ip_configuration_ids" {
                        self.connect(i, path, p);
                    }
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
            for before in [false, true] {
                if n.action != Action::Unchanged && before != (n.action == Action::Delete) {
                    continue;
                }
                principals
                    .entry((id.clone(), before))
                    .and_modify(|p| *p = None)
                    .or_insert(Some(i));
            }
        }
    }
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| role(n).is_some()) {
        let (v, m) = values(i);
        resolver.walk(i, "", v, m);
        if n.resource_type == "azurerm_private_link_service" {
            let key = "load_balancer_frontend_ip_configuration_ids";
            if !m
                .iter()
                .any(|mask| mask == &&Value::Bool(true) || mask[key] == true)
            {
                for (index, id) in v[key].as_array().into_iter().flatten().enumerate() {
                    if m.iter().any(|mask| mask[key][index] == true) {
                        continue;
                    }
                    let Some(id) = id.as_str().and_then(arm) else {
                        continue;
                    };
                    let Some((lb, name)) = id.rsplit_once("/frontendipconfigurations/") else {
                        continue;
                    };
                    if let Some(Some(p)) = ids.get(&(lb.to_owned(), n.action == Action::Delete)) {
                        if nodes[*p].resource_type == "azurerm_lb"
                            && super::gateway::has_frontend(values(*p), name)
                        {
                            resolver.connect(i, key, *p);
                        }
                    }
                }
            }
        }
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
                if m.iter().any(|x| x == &&Value::Bool(true) || x[key] == true) {
                    continue;
                }
                let Some(name) = v[key]
                    .as_str()
                    .filter(|s| !s.is_empty() && !s.contains(['/', '?', '#']))
                else {
                    continue;
                };
                let namespace = servicebus_namespace((v, m));
                let Some(namespace) = namespace else {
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
            let indexed = super::indexed_reference(&n.resource_type, &r.attribute);
            let path = indexed.unwrap_or(&r.attribute);
            if indexed.is_none() && super::repeated_paths(&n.resource_type).contains(&path) {
                continue;
            }
            let Some(planned) = reference_value(v, &r.attribute, &r.indexed_block_lengths) else {
                continue;
            };
            let plural = path.ends_with("_ids")
                || matches!(
                    path,
                    "databases"
                        | "scopes"
                        | "action.action_group"
                        | "action.action_groups"
                        | "action_group.ids"
                );
            if plural {
                let mut known = std::collections::BTreeSet::new();
                if let Some(slots) = unknown_id_slots(v, m, path, &mut known) {
                    if slots == 0
                        || r.sources
                            .iter()
                            .filter(|p| {
                                text(values(**p), "id")
                                    .and_then(arm)
                                    .is_none_or(|id| !known.contains(&id))
                            })
                            .count()
                            > slots
                    {
                        continue;
                    }
                }
            }
            if (!plural && r.sources.len() != 1) || (r.sources.len() > 1 && !r.instances_explicit) {
                continue;
            }
            let forwarding = matches!(path, "forward_to" | "forward_dead_lettered_messages_to");
            let field = if path.ends_with("_name") || forwarding {
                "name"
            } else if matches!(path, "principal_id" | "object_id") {
                "principal_id"
            } else if path.ends_with("_id")
                || path.ends_with("_ids")
                || matches!(
                    path,
                    "registry.identity"
                        | "partner_server.id"
                        | "databases"
                        | "scope"
                        | "scopes"
                        | "action.action_group"
                        | "action.action_groups"
                        | "action_group.id"
                        | "action_group.ids"
                )
            {
                "id"
            } else {
                continue;
            };
            for p in &r.sources {
                if nodes[*p].action == Action::Delete {
                    continue;
                }
                let Some(attrs) = r.source_attributes_by_instance.get(p) else {
                    continue;
                };
                let nested_frontend = path == "load_balancer_frontend_ip_configuration_ids"
                    && n.resource_type == "azurerm_private_link_service"
                    && nodes[*p].resource_type == "azurerm_lb"
                    && !attrs.is_empty()
                    && attrs.iter().all(|a| super::gateway::frontend_reference(a));
                if !nested_frontend && !attrs.iter().eq([field]) {
                    continue;
                }
                if path == "load_balancer_frontend_ip_configuration_ids" && !nested_frontend {
                    continue;
                }
                let (target, target_masks) = values(*p);
                if path == "linked_service_name"
                    && !same_factory((v, m), (target, target_masks), i, *p, nodes, references)
                {
                    continue;
                }
                if forwarding
                    && servicebus_namespace((v, m))
                        .zip(servicebus_namespace((target, target_masks)))
                        .is_none_or(|(a, b)| a != b)
                {
                    continue;
                }
                if matches!(path, "runbook_name" | "schedule_name")
                    && conflicting_automation_accounts((v, m), (target, target_masks))
                {
                    continue;
                }
                if n.resource_type == "azurerm_eventhub_consumer_group"
                    && path == "eventhub_name"
                    && !same_eventhub_namespace(
                        (v, m),
                        (target, target_masks),
                        i,
                        *p,
                        nodes,
                        references,
                    )
                {
                    continue;
                }
                if field == "name"
                    && (n.provider_configuration.is_none()
                        || n.provider_configuration != nodes[*p].provider_configuration
                        || (!(path == "storage_account_name"
                            && nodes[*p].resource_type == "azurerm_storage_account"
                            && rules::relation(&n.resource_type, path, &nodes[*p].resource_type)
                                == Some(EdgeKind::Connection))
                            && conflicting_groups((v, m), (target, target_masks))))
                {
                    continue;
                }
                if path == "virtual_network_name" && n.resource_type == "azurerm_subnet" {
                    if let (Some(child), Some(parent)) = (
                        text((v, m), "id").and_then(arm),
                        text((target, target_masks), "id").and_then(arm),
                    ) {
                        if child
                            .rsplit_once("/subnets/")
                            .is_some_and(|(owner, _)| owner != parent)
                        {
                            continue;
                        }
                    }
                }
                if planned
                    .as_str()
                    .zip(target[field].as_str())
                    .is_some_and(|(a, b)| !a.eq_ignore_ascii_case(b))
                {
                    continue;
                }
                resolver.connect(i, path, *p);
            }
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

fn text<'a>((v, m): (&'a Value, [&Value; 3]), key: &str) -> Option<&'a str> {
    if m.iter()
        .any(|mask| mask == &&Value::Bool(true) || mask[key] == true)
    {
        return None;
    }
    v[key].as_str()
}

fn conflicting_groups(a: (&Value, [&Value; 3]), b: (&Value, [&Value; 3])) -> bool {
    let group = |values| {
        text(values, "id").and_then(arm).and_then(|id| {
            let (sub, tail) = id.split_once("/resourcegroups/")?;
            Some((sub.to_owned(), tail.split('/').next()?.to_owned()))
        })
    };
    if group(a).zip(group(b)).is_some_and(|(a, b)| a != b) {
        return true;
    }
    let name = |values| {
        text(values, "resource_group_name")
            .map(str::to_ascii_lowercase)
            .or_else(|| group(values).map(|(_, name)| name))
    };
    name(a).zip(name(b)).is_some_and(|(a, b)| a != b)
}

fn reference_value<'a>(mut value: &'a Value, path: &str, lengths: &[usize]) -> Option<&'a Value> {
    let mut lengths = lengths.iter();
    for part in path.split('.') {
        if let Ok(index) = part.parse::<usize>() {
            let length = *lengths.next()?;
            if index >= length || value.as_array().is_some_and(|rows| rows.len() != length) {
                return None;
            }
            value = &value[index];
        } else {
            value = &value[part];
        }
    }
    Some(value)
}

fn owner_arm(values: (&Value, [&Value; 3]), keys: &[&str], prefix: &str) -> Option<String> {
    keys.iter().find_map(|key| {
        let id = text(values, key).and_then(arm)?;
        let (root, tail) = id.split_once(prefix)?;
        Some(format!("{root}{prefix}{}", tail.split('/').next()?))
    })
}

fn servicebus_namespace(values: (&Value, [&Value; 3])) -> Option<String> {
    owner_arm(
        values,
        &["id", "topic_id", "namespace_id"],
        "/providers/microsoft.servicebus/namespaces/",
    )
}

fn same_factory(
    a: (&Value, [&Value; 3]),
    b: (&Value, [&Value; 3]),
    child: usize,
    service: usize,
    nodes: &[TerraformEntity],
    references: &[AttributeReference],
) -> bool {
    let factory = |values| {
        owner_arm(
            values,
            &["data_factory_id", "id"],
            "/providers/microsoft.datafactory/factories/",
        )
    };
    if let (Some(a), Some(b)) = (factory(a), factory(b)) {
        return a == b;
    }
    let owner = |index| {
        let r = references.iter().find(|r| {
            r.target == index
                && r.attribute == "data_factory_id"
                && r.complete
                && r.issues.is_empty()
                && r.source_attributes.iter().eq(["id"])
        })?;
        match r.sources.as_slice() {
            [p] if nodes[*p].resource_type == "azurerm_data_factory"
                && nodes[*p].provider.source() == Some(PROVIDER) =>
            {
                Some(*p)
            }
            _ => None,
        }
    };
    owner(child)
        .zip(owner(service))
        .is_some_and(|(a, b)| a == b)
}

fn conflicting_automation_accounts(a: (&Value, [&Value; 3]), b: (&Value, [&Value; 3])) -> bool {
    let account = |values| {
        owner_arm(
            values,
            &["automation_account_id", "id"],
            "/providers/microsoft.automation/automationaccounts/",
        )
    };
    if let (Some(a), Some(b)) = (account(a), account(b)) {
        return a != b;
    }
    let name = |values| {
        text(values, "automation_account_name")
            .map(str::to_ascii_lowercase)
            .or_else(|| account(values)?.rsplit('/').next().map(str::to_owned))
    };
    name(a).zip(name(b)).is_some_and(|(a, b)| a != b)
}

fn unknown_id_slots(
    value: &Value,
    masks: [&Value; 3],
    path: &str,
    known: &mut std::collections::BTreeSet<String>,
) -> Option<usize> {
    if masks.contains(&&Value::Bool(true)) {
        return None;
    }
    if let Some(rows) = value.as_array() {
        if path.is_empty() {
            let mut unknown = 0;
            for (i, item) in rows.iter().enumerate() {
                if item.is_null() || masks.iter().any(|m| m[i] == true) {
                    unknown += 1;
                } else if let Some(id) = item.as_str().and_then(arm) {
                    known.insert(id);
                }
            }
            return Some(unknown);
        }
        return rows
            .iter()
            .enumerate()
            .map(|(i, row)| unknown_id_slots(row, masks.map(|m| &m[i]), path, known))
            .sum();
    }
    let (key, rest) = path.split_once('.').unwrap_or((path, ""));
    if key.is_empty() {
        return None;
    }
    unknown_id_slots(&value[key], masks.map(|m| &m[key]), rest, known)
}

fn same_eventhub_namespace(
    a: (&Value, [&Value; 3]),
    b: (&Value, [&Value; 3]),
    child: usize,
    hub: usize,
    nodes: &[TerraformEntity],
    references: &[AttributeReference],
) -> bool {
    let namespace = |values| {
        owner_arm(
            values,
            &["namespace_id", "eventhub_id", "id"],
            "/providers/microsoft.eventhub/namespaces/",
        )
    };
    if let (Some(a), Some(b)) = (namespace(a), namespace(b)) {
        return a == b;
    }
    let name = |values| {
        text(values, "namespace_name")
            .map(str::to_ascii_lowercase)
            .or_else(|| namespace(values)?.rsplit('/').next().map(str::to_owned))
    };
    if let (Some(a), Some(b)) = (name(a), name(b)) {
        return a == b;
    }
    let owner = |idx| {
        references
            .iter()
            .find(|r| {
                r.target == idx
                    && matches!(r.attribute.as_str(), "namespace_name" | "namespace_id")
                    && r.complete
                    && r.issues.is_empty()
                    && r.source_attributes
                        .iter()
                        .eq([if r.attribute == "namespace_id" {
                            "id"
                        } else {
                            "name"
                        }])
            })
            .and_then(|r| match r.sources.as_slice() {
                [source]
                    if nodes[*source].resource_type == "azurerm_eventhub_namespace"
                        && nodes[*source].provider.source() == Some(PROVIDER)
                        && nodes[*source].mode == EntityMode::Managed =>
                {
                    Some(*source)
                }
                _ => None,
            })
    };
    owner(child).zip(owner(hub)).is_some_and(|(a, b)| a == b)
}
