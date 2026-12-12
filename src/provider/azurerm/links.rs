mod slots;
use super::{Facts, PROVIDER, arm, role, rules};
use crate::model::{Action, AttributeReference, EdgeKind, EntityMode, TerraformEntity};
use serde_json::Value;
use std::collections::BTreeMap;

struct Resolver<'a> {
    slots: slots::Slots,
    nodes: &'a [TerraformEntity],
    ids: &'a BTreeMap<(String, bool), Vec<usize>>,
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
        if self.slots.record(i, path, p, self.nodes) {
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
                    || !matches!(
                        self.nodes[parent].resource_type.as_str(),
                        "azurerm_resource_group" | "azurerm_subscription"
                    )
            });
        }
        let (from, to) = if matches!(kind, EdgeKind::Association | EdgeKind::EventTarget) {
            (i, p)
        } else {
            (p, i)
        };
        self.facts.links.insert((from, to, kind));
    }
    fn endpoint(&self, child: usize, path: &str, candidates: &[usize]) -> Option<usize> {
        let relation = |p: usize| {
            rules::relation(
                &self.nodes[child].resource_type,
                path,
                &self.nodes[p].resource_type,
            )
        };
        let mut owners = candidates
            .iter()
            .copied()
            .filter(|&p| p != child && relation(p) == Some(EdgeKind::Containment));
        if let Some(p) = owners.next() {
            return owners.next().is_none().then_some(p);
        }
        super::unique_matching(candidates, |p| p != child && relation(p).is_some())
    }
    fn walk(&mut self, i: usize, path: &str, v: &Value, masks: [&Value; 3]) {
        if masks.contains(&&Value::Bool(true)) {
            return;
        }
        match v {
            Value::String(s) if s.starts_with('/') => {
                if let Some(p) = arm(s)
                    .and_then(|id| self.ids.get(&(id, self.nodes[i].action == Action::Delete)))
                    .and_then(|candidates| self.endpoint(i, path, candidates))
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
    ids: &BTreeMap<(String, bool), Vec<usize>>,
    values_at: impl Fn(usize, bool) -> (&'a Value, [&'a Value; 3]),
    facts: &mut Facts,
) {
    let values = |i: usize| values_at(i, nodes[i].action == Action::Delete);
    let related_values = |source: usize, target: usize| {
        values_at(
            target,
            nodes[source].action == Action::Delete && nodes[target].action != Action::Unchanged,
        )
    };
    let mut resolver = Resolver {
        nodes,
        ids,
        facts,
        slots: Default::default(),
    };
    let mut principals = BTreeMap::new();
    for (i, n) in nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.resource_type == "azurerm_user_assigned_identity" && role(n).is_some())
    {
        for before in [false, true] {
            if !matches!(
                n.action,
                Action::Unchanged | Action::Update | Action::Replace
            ) && before != (n.action == Action::Delete)
            {
                continue;
            }
            let (v, m) = values_at(i, before && n.action != Action::Unchanged);
            if let Some(id) = known_principal(v, m, "principal_id") {
                principals
                    .entry((id, before))
                    .and_modify(|p| *p = None)
                    .or_insert(Some(i));
            }
        }
    }
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| role(n).is_some()) {
        let (v, m) = values(i);
        resolver.walk(i, "", v, m);
        if n.resource_type
            == "azurerm_network_interface_application_gateway_backend_address_pool_association"
        {
            if let Some(id) = text((v, m), "backend_address_pool_id").and_then(arm) {
                if let Some((gateway, pool)) = id.rsplit_once("/backendaddresspools/") {
                    let parent = ids
                        .get(&(gateway.to_owned(), n.action == Action::Delete))
                        .and_then(|c| {
                            super::unique_matching(c, |p| {
                                nodes[p].resource_type == "azurerm_application_gateway"
                            })
                        });
                    if let Some(p) =
                        parent.filter(|p| super::gateway::has_pool(related_values(i, *p), pool))
                    {
                        resolver.facts.links.insert((p, i, EdgeKind::Connection));
                    }
                }
            }
        }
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
                    if let Some(p) = ids
                        .get(&(lb.to_owned(), n.action == Action::Delete))
                        .and_then(|c| {
                            super::unique_matching(c, |p| nodes[p].resource_type == "azurerm_lb")
                        })
                    {
                        if super::gateway::has_frontend(related_values(i, p), name) {
                            resolver.connect(i, key, p);
                        }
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
                | "azurerm_key_vault_managed_hardware_security_module_role_assignment"
                | "azurerm_marketplace_role_assignment"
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
                let namespace = forwarding_scope_node(i, nodes, &values, references)
                    .and_then(|p| servicebus_namespace(values(p)));
                let Some(namespace) = namespace else {
                    continue;
                };
                let mut candidates = ["queues", "topics"].into_iter().filter_map(|kind| {
                    ids.get(&(
                        format!("{namespace}/{kind}/{}", name.to_ascii_lowercase()),
                        n.action == Action::Delete,
                    ))
                    .map(|c| {
                        super::unique_matching(c, |p| {
                            matches!(
                                nodes[p].resource_type.as_str(),
                                "azurerm_servicebus_queue" | "azurerm_servicebus_topic"
                            )
                        })
                    })
                });
                if let Some(Some(target)) =
                    candidates.next().filter(|_| candidates.next().is_none())
                {
                    if i != target {
                        resolver
                            .facts
                            .links
                            .insert((i, target, EdgeKind::EventTarget));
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
            if [m[0], m[2]]
                .iter()
                .any(|mask| super::sensitive_path(mask, &r.attribute))
                || known_null(Some(v), m[1], &r.attribute, !m[1].is_null())
            {
                continue;
            }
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
                if n.resource_type
                    == "azurerm_network_interface_application_gateway_backend_address_pool_association"
                    && path == "backend_address_pool_id"
                    && nodes[*p].resource_type == "azurerm_application_gateway"
                {
                    let (_, masks) = values(*p);
                    if planned.is_null()
                        && nodes[*p].mode == EntityMode::Managed
                        && nodes[*p].provider.source() == Some(PROVIDER)
                        && [masks[0], masks[2]].iter().all(|mask| {
                            mask != &&Value::Bool(true) && mask["backend_address_pool"] != true
                        })
                        && !attrs.is_empty()
                        && attrs.iter().all(|a| pool_reference(a))
                        && [m[0], m[2]]
                            .iter()
                            .all(|mask| mask != &&Value::Bool(true) && mask[path] != true)
                    {
                        resolver.facts.links.insert((*p, i, EdgeKind::Connection));
                    }
                    continue;
                }
                let nested_frontend = path == "load_balancer_frontend_ip_configuration_ids"
                    && n.resource_type == "azurerm_private_link_service"
                    && nodes[*p].resource_type == "azurerm_lb"
                    && !attrs.is_empty()
                    && attrs.iter().all(|a| super::gateway::frontend_reference(a));
                let field = if path == "storage_container_resource_manager_id"
                    && n.resource_type == "azurerm_storage_container_immutability_policy"
                    && nodes[*p].resource_type == "azurerm_storage_container"
                    && attrs.iter().eq(["resource_manager_id"])
                {
                    "resource_manager_id"
                } else if path == "role_definition_id"
                    && nodes[*p].resource_type == "azurerm_role_definition"
                {
                    if attrs.iter().eq(["role_definition_resource_id"]) {
                        "role_definition_resource_id"
                    } else if text(values(*p), "id")
                        .and_then(super::role_definition_arm)
                        .is_some()
                    {
                        "id"
                    } else {
                        continue;
                    }
                } else {
                    field
                };
                let output_id = field == "id" && attrs.is_empty() && r.ids_only;
                if !nested_frontend && !output_id && !attrs.iter().eq([field]) {
                    continue;
                }
                if path == "load_balancer_frontend_ip_configuration_ids" && !nested_frontend {
                    continue;
                }
                let (target, target_masks) = values(*p);
                if [target_masks[0], target_masks[2]]
                    .iter()
                    .any(|mask| super::sensitive_path(mask, field))
                {
                    continue;
                }

                if matches!(path, "runbook_name" | "schedule_name")
                    && conflicting_automation_accounts((v, m), (target, target_masks))
                {
                    continue;
                }
                let pool_reference = n.resource_type == "azurerm_dev_center_project_pool"
                    && matches!(
                        (path, nodes[*p].resource_type.as_str()),
                        (
                            "dev_box_definition_name",
                            "azurerm_dev_center_dev_box_definition"
                        ) | (
                            "dev_center_attached_network_name",
                            "azurerm_dev_center_attached_network"
                        )
                    );
                let scope_node = if pool_reference {
                    let Some(project) = pool_project(i, nodes, &values, references, ids) else {
                        continue;
                    };
                    project
                } else {
                    i
                };
                if !scoped_name_matches(path, scope_node, *p, nodes, &values, references) {
                    continue;
                }
                if field == "name" {
                    let cross_group = pool_reference
                        || (n.resource_type == "azurerm_healthcare_medtech_service"
                            && path == "eventhub_name"
                            && nodes[*p].resource_type == "azurerm_eventhub")
                        || (matches!(
                            path,
                            "storage_account_name" | "configuration_export_storage_account_name"
                        ) && nodes[*p].resource_type == "azurerm_storage_account"
                            && rules::relation(&n.resource_type, path, &nodes[*p].resource_type)
                                == Some(EdgeKind::Connection));
                    if n.provider_configuration.is_none()
                        || n.provider_configuration != nodes[*p].provider_configuration
                        || (!cross_group && conflicting_groups((v, m), (target, target_masks)))
                    {
                        continue;
                    }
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
                if matches!(
                    field,
                    "id" | "name"
                        | "resource_manager_id"
                        | "principal_id"
                        | "role_definition_resource_id"
                ) && planned.is_string()
                    && text((target, target_masks), field).is_none()
                {
                    continue;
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
    resolver.slots.collect(nodes, &values_at, resolver.facts);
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
            super::gateway::frontend(i, values(i), related_values(i, owner), resolver.facts);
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
    let grouped_workers: std::collections::BTreeSet<_> = resolver
        .facts
        .links
        .iter()
        .filter_map(|&(parent, child, kind)| {
            (kind == EdgeKind::Containment
                && nodes[parent].resource_type == "azurerm_automation_hybrid_runbook_worker_group"
                && nodes[child].resource_type == "azurerm_automation_hybrid_runbook_worker")
                .then_some(child)
        })
        .collect();
    resolver.facts.links.retain(|&(parent, child, kind)| {
        !(kind == EdgeKind::Containment
            && nodes[parent].resource_type == "azurerm_automation_account"
            && grouped_workers.contains(&child))
    });
    super::analytics::collect(nodes, &values_at, ids, resolver.facts);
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

fn pool_reference(attr: &str) -> bool {
    if attr == "backend_address_pool" {
        return true;
    }
    attr.strip_prefix("backend_address_pool[")
        .and_then(|s| s.strip_suffix("].id"))
        .or_else(|| {
            attr.strip_prefix("backend_address_pool.")
                .and_then(|s| s.strip_suffix(".id"))
        })
        .is_some_and(|index| index.parse::<usize>().is_ok())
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

pub(super) fn reference_value<'a>(
    mut value: &'a Value,
    path: &str,
    lengths: &[usize],
) -> Option<&'a Value> {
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

fn forwarding_scope_node<'a>(
    idx: usize,
    nodes: &[TerraformEntity],
    values: &impl Fn(usize) -> (&'a Value, [&'a Value; 3]),
    references: &[AttributeReference],
) -> Option<usize> {
    let (v, m) = values(idx);
    if nodes[idx].resource_type != "azurerm_servicebus_subscription"
        || servicebus_namespace((v, m)).is_some()
    {
        return Some(idx);
    }
    referenced_parent_id(
        idx,
        "topic_id",
        "azurerm_servicebus_topic",
        nodes,
        values,
        references,
    )
}

fn referenced_parent_id<'a>(
    idx: usize,
    field: &str,
    parent_type: &str,
    nodes: &[TerraformEntity],
    values: &impl Fn(usize) -> (&'a Value, [&'a Value; 3]),
    references: &[AttributeReference],
) -> Option<usize> {
    let (v, m) = values(idx);
    if nodes[idx].action == Action::Delete
        || [m[0], m[2]]
            .iter()
            .any(|mask| super::sensitive_path(mask, field))
        || known_null(Some(v), m[1], field, !m[1].is_null())
    {
        return None;
    }
    let r = references.iter().find(|r| {
        r.target == idx && r.attribute == field && r.complete && r.issues.is_empty() && r.ids_only
    })?;
    let [p] = r.sources.as_slice() else {
        return None;
    };
    let parent = &nodes[*p];
    if parent.resource_type != parent_type
        || parent.mode != EntityMode::Managed
        || parent.provider.source() != Some(PROVIDER)
        || parent.action == Action::Delete
    {
        return None;
    }
    let (parent_values, masks) = values(*p);
    if [masks[0], masks[2]]
        .iter()
        .any(|mask| super::sensitive_path(mask, "id"))
        || v[field].as_str().is_some_and(|id| {
            text((parent_values, masks), "id").is_none_or(|actual| !actual.eq_ignore_ascii_case(id))
        })
    {
        return None;
    }
    Some(*p)
}

fn servicebus_namespace(values: (&Value, [&Value; 3])) -> Option<String> {
    owner_arm(
        values,
        &["id", "topic_id", "namespace_id"],
        "/providers/microsoft.servicebus/namespaces/",
    )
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

fn known_null(value: Option<&Value>, unknown: &Value, path: &str, complete_mask: bool) -> bool {
    if unknown == true {
        return false;
    }
    if path.is_empty() {
        return value.map_or(complete_mask, Value::is_null);
    }
    let (key, rest) = path.split_once('.').unwrap_or((path, ""));
    if let Ok(index) = key.parse::<usize>() {
        return known_null(
            value.and_then(|v| v.get(index)),
            &unknown[index],
            rest,
            complete_mask,
        );
    }
    if value.is_some_and(Value::is_array) || unknown.is_array() {
        let rows = value.and_then(Value::as_array).map_or(0, Vec::len);
        let masks = unknown.as_array().map_or(0, Vec::len);
        return (0..rows.max(masks)).all(|idx| {
            known_null(
                value.and_then(|v| v.get(idx)),
                &unknown[idx],
                path,
                complete_mask,
            )
        });
    }
    known_null(
        value.and_then(|v| v.get(key)),
        &unknown[key],
        rest,
        complete_mask,
    )
}

fn pool_project<'a>(
    idx: usize,
    nodes: &[TerraformEntity],
    values: &impl Fn(usize) -> (&'a Value, [&'a Value; 3]),
    references: &[AttributeReference],
    ids: &BTreeMap<(String, bool), Vec<usize>>,
) -> Option<usize> {
    let (v, m) = values(idx);
    let field = "dev_center_project_id";
    if [m[0], m[2]]
        .iter()
        .any(|mask| super::sensitive_path(mask, field))
    {
        return None;
    }
    let owner = text((v, m), "id")
        .and_then(arm)
        .and_then(|id| id.rsplit_once("/pools/").map(|(p, _)| p.to_owned()));
    let explicit = text((v, m), field);
    let id = match explicit {
        Some(raw) => Some(arm(raw)?),
        None => None,
    };
    if owner.as_ref().zip(id.as_ref()).is_some_and(|(a, b)| a != b) {
        return None;
    }
    if let Some(id) = id.or(owner) {
        return super::unique_matching(ids.get(&(id, nodes[idx].action == Action::Delete))?, |p| {
            nodes[p].resource_type == "azurerm_dev_center_project"
        });
    }
    referenced_parent_id(
        idx,
        field,
        "azurerm_dev_center_project",
        nodes,
        values,
        references,
    )
}

fn scoped_name_matches<'a>(
    path: &str,
    child_index: usize,
    parent_index: usize,
    nodes: &[TerraformEntity],
    values: &impl Fn(usize) -> (&'a Value, [&'a Value; 3]),
    references: &[AttributeReference],
) -> bool {
    let child_index = if matches!(path, "forward_to" | "forward_dead_lettered_messages_to") {
        let Some(p) = forwarding_scope_node(child_index, nodes, values, references) else {
            return false;
        };
        p
    } else {
        child_index
    };
    let child = &nodes[child_index];
    let parent = &nodes[parent_index];
    let (left_name, right_name, owner_type, collection, direct) =
        match (path, parent.resource_type.as_str()) {
            ("image_name", "azurerm_shared_image")
                if child.resource_type == "azurerm_shared_image_version" =>
            {
                (
                    "gallery_name",
                    "gallery_name",
                    "azurerm_shared_image_gallery",
                    "/providers/microsoft.compute/galleries/",
                    true,
                )
            }
            ("linked_service_name", _) => (
                "data_factory_id",
                "data_factory_id",
                "azurerm_data_factory",
                "/providers/microsoft.datafactory/factories/",
                false,
            ),
            ("database_name", "azurerm_mssql_database")
                if child.resource_type
                    == "azurerm_mssql_database_vulnerability_assessment_rule_baseline" =>
            {
                let collection = "/providers/microsoft.sql/servers/";
                let left = owner_arm(
                    values(child_index),
                    &["server_vulnerability_assessment_id", "id"],
                    collection,
                );
                let right = owner_arm(values(parent_index), &["server_id", "id"], collection);
                return left.zip(right).is_some_and(|(a, b)| a == b);
            }
            ("dev_center_attached_network_name", "azurerm_dev_center_attached_network")
            | ("dev_box_definition_name", "azurerm_dev_center_dev_box_definition") => (
                "dev_center_id",
                "dev_center_id",
                "azurerm_dev_center",
                "/providers/microsoft.devcenter/devcenters/",
                false,
            ),
            ("worker_group_name", "azurerm_automation_hybrid_runbook_worker_group") => (
                "automation_account_name",
                "automation_account_name",
                "azurerm_automation_account",
                "/providers/microsoft.automation/automationaccounts/",
                true,
            ),
            ("script_name", "azurerm_automation_runbook")
            | ("credential_name", "azurerm_automation_credential")
            | ("runtime_environment_name", "azurerm_automation_runtime_environment") => (
                "automation_account_name",
                "automation_account_name",
                "azurerm_automation_account",
                "/providers/microsoft.automation/automationaccounts/",
                false,
            ),
            (
                "automation_certificate_name" | "certificate_asset_name",
                "azurerm_automation_certificate",
            ) => (
                "automation_account_name",
                "automation_account_name",
                "azurerm_automation_account",
                "/providers/microsoft.automation/automationaccounts/",
                false,
            ),
            (
                "forward_to" | "forward_dead_lettered_messages_to",
                "azurerm_servicebus_queue" | "azurerm_servicebus_topic",
            ) => (
                "namespace_id",
                "namespace_id",
                "azurerm_servicebus_namespace",
                "/providers/microsoft.servicebus/namespaces/",
                false,
            ),
            ("pool_name", "azurerm_netapp_pool")
                if child.resource_type == "azurerm_netapp_volume" =>
            {
                (
                    "account_name",
                    "account_name",
                    "azurerm_netapp_account",
                    "/providers/microsoft.netapp/netappaccounts/",
                    true,
                )
            }
            ("storage_container_name", "azurerm_storage_container")
                if child.resource_type == "azurerm_storage_blob" =>
            {
                (
                    "storage_account_name",
                    "storage_account_name",
                    "azurerm_storage_account",
                    "/providers/microsoft.storage/storageaccounts/",
                    true,
                )
            }
            ("database_name", t)
                if child.resource_type.starts_with("azurerm_cosmosdb_")
                    && t.starts_with("azurerm_cosmosdb_") =>
            {
                (
                    "account_name",
                    "account_name",
                    "azurerm_cosmosdb_account",
                    "/providers/microsoft.documentdb/databaseaccounts/",
                    true,
                )
            }
            ("api_name", "azurerm_api_management_api") => (
                "api_management_name",
                "api_management_name",
                "azurerm_api_management",
                "/providers/microsoft.apimanagement/service/",
                true,
            ),
            ("eventhub_name", "azurerm_eventhub")
                if matches!(
                    child.resource_type.as_str(),
                    "azurerm_eventhub_consumer_group" | "azurerm_eventhub_authorization_rule"
                ) =>
            {
                (
                    "namespace_name",
                    "namespace_name",
                    "azurerm_eventhub_namespace",
                    "/providers/microsoft.eventhub/namespaces/",
                    true,
                )
            }
            ("eventhub_name", "azurerm_eventhub")
                if child.resource_type == "azurerm_healthcare_medtech_service" =>
            {
                (
                    "eventhub_namespace_name",
                    "namespace_name",
                    "azurerm_eventhub_namespace",
                    "/providers/microsoft.eventhub/namespaces/",
                    false,
                )
            }
            _ => return true,
        };
    let (a, am) = values(child_index);
    let (b, bm) = values(parent_index);
    let child_id = text((a, am), "id").and_then(arm);
    let parent_id = text((b, bm), "id").and_then(arm);
    if direct {
        if let (Some(c), Some(p)) = (&child_id, &parent_id) {
            if !c.strip_prefix(p).is_some_and(|s| s.starts_with('/')) {
                return false;
            }
        }
    }
    let scope_id = |values| {
        [
            "id",
            "namespace_id",
            "topic_id",
            "eventhub_id",
            "data_factory_id",
            "storage_account_id",
            "automation_account_id",
            "dev_center_id",
        ]
        .iter()
        .find_map(|key| {
            let id = text(values, key).and_then(arm)?;
            let (root, rest) = id.split_once(collection)?;
            Some(format!("{root}{collection}{}", rest.split('/').next()?))
        })
    };
    let left = scope_id((a, am));
    let right = scope_id((b, bm));
    if let (Some(a), Some(b)) = (&left, &right) {
        if a != b {
            return false;
        }
    }
    let name = |values, field: &str, scope: Option<String>| {
        if field.ends_with("_id") {
            return scope;
        }
        text(values, field)
            .map(str::to_ascii_lowercase)
            .or_else(|| scope?.rsplit('/').next().map(str::to_owned))
    };
    let named_runbook_group_matches = path != "script_name"
        || right.is_some()
        || left.as_deref().is_none_or(|id| {
            id.split_once("/resourcegroups/")
                .and_then(|(_, tail)| tail.split('/').next())
                .zip(text((b, bm), "resource_group_name"))
                .is_some_and(|(expected, actual)| expected.eq_ignore_ascii_case(actual))
        });
    if let (Some(a), Some(b)) = (
        name((a, am), left_name, left),
        name((b, bm), right_name, right),
    ) {
        if a != b {
            return false;
        }
        if named_runbook_group_matches {
            return true;
        }
    }
    let owner = |idx, field| {
        let r = references.iter().find(|r| {
            r.target == idx
                && (r.attribute == field
                    || (owner_type == "azurerm_automation_account"
                        && r.attribute == "automation_account_id")
                    || (owner_type == "azurerm_storage_account"
                        && r.attribute == "storage_account_id")
                    || (owner_type == "azurerm_eventhub_namespace"
                        && r.attribute == "namespace_id"))
                && r.complete
                && r.issues.is_empty()
                && r.source_attributes
                    .iter()
                    .eq([if r.attribute.ends_with("_id") {
                        "id"
                    } else {
                        "name"
                    }])
        })?;
        let [p] = r.sources.as_slice() else {
            return None;
        };
        if nodes[*p].resource_type != owner_type
            || nodes[*p].mode != EntityMode::Managed
            || nodes[*p].provider.source() != Some(PROVIDER)
            || nodes[*p].action == Action::Delete
        {
            return None;
        }
        let (v, m) = values(idx);
        let source = values(*p);
        let attr = if r.attribute.ends_with("_id") {
            "id"
        } else {
            "name"
        };
        if [m[0], m[2]]
            .iter()
            .any(|mask| super::sensitive_path(mask, &r.attribute))
            || [source.1[0], source.1[2]]
                .iter()
                .any(|mask| super::sensitive_path(mask, attr))
            || known_null(Some(v), m[1], &r.attribute, !m[1].is_null())
            || text((v, m), &r.attribute).is_some_and(|expected| {
                text(source, attr).is_none_or(|actual| !actual.eq_ignore_ascii_case(expected))
            })
            || scope_id((v, m)).is_some_and(|expected| {
                text(source, "id").and_then(arm).as_ref() != Some(&expected)
            })
        {
            return None;
        }
        Some(*p)
    };
    owner(child_index, left_name)
        .zip(owner(parent_index, right_name))
        .is_some_and(|(a, b)| a == b)
}
