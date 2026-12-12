use crate::model::{
    Action, AttributeReference, Edge, EdgeKind, EntityMode, Graph, ResourceRole, TerraformEntity,
    TerraformPlan,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

mod analytics;
pub(crate) mod extended;
mod gateway;
mod links;
mod network;
mod rules;

pub(crate) const PROVIDER: &str = "registry.terraform.io/hashicorp/azurerm";

pub(crate) fn service_name(name: &str) -> Option<&'static str> {
    match name {
        "azurerm_management_group" => Some("Management Group"),
        "azurerm_resource_group" => Some("Resource Group"),
        "azurerm_subscription" => Some("Subscription"),
        "azurerm_management_group_subscription_association" => Some("Subscription Association"),
        _ => catalog().get(name).map(|ty| ty.service),
    }
}

pub(crate) fn role(entity: &TerraformEntity) -> Option<ResourceRole> {
    if entity.mode != EntityMode::Managed || entity.provider.source() != Some(PROVIDER) {
        return None;
    }
    catalog()
        .get(entity.resource_type.as_str())
        .map(|ty| ty.role)
}
struct ResourceType {
    service: &'static str,
    owner: &'static str,
    fields: &'static str,
    role: ResourceRole,
}
fn catalog() -> &'static BTreeMap<&'static str, ResourceType> {
    static TYPES: OnceLock<BTreeMap<&str, ResourceType>> = OnceLock::new();
    TYPES.get_or_init(|| {
        include_str!("azurerm/resources.tsv")
            .lines()
            .skip(1)
            .filter_map(|row| {
                let fields: Vec<_> = row.split('\t').collect();
                if fields[6] != "implemented" {
                    return None;
                }
                Some((
                    fields[0],
                    ResourceType {
                        service: fields[1],
                        owner: fields[2],
                        fields: fields[5],
                        role: match fields[4] {
                            "container" => ResourceRole::Container,
                            "connection" => ResourceRole::Connector,
                            "individual" => ResourceRole::Node,
                            _ => return None,
                        },
                    },
                ))
            })
            .collect()
    })
}

fn subscription(value: &str) -> Option<String> {
    let parts: Vec<_> = value.split('-').collect();
    (parts.iter().map(|p| p.len()).eq([8, 4, 4, 4, 12])
        && parts
            .iter()
            .all(|p| p.bytes().all(|b| b.is_ascii_hexdigit())))
    .then(|| format!("/subscriptions/{}", value.to_ascii_lowercase()))
}

fn arm(value: &str) -> Option<String> {
    let path = value
        .strip_prefix('/')?
        .trim_end_matches('/')
        .to_ascii_lowercase();
    let parts: Vec<_> = path.split('/').collect();
    if parts
        .iter()
        .any(|s| s.is_empty() || matches!(*s, "." | "..") || s.contains(['?', '#', '%', '\\']))
    {
        return None;
    }
    let mut rest = parts.as_slice();
    if let ["subscriptions", id, tail @ ..] = rest {
        subscription(id)?;
        rest = tail;
        if let ["resourcegroups", _, tail @ ..] = rest {
            rest = tail;
        }
    } else if rest.first() != Some(&"providers") {
        return None;
    }
    while !rest.is_empty() {
        let ["providers", namespace, _, _, tail @ ..] = rest else {
            return None;
        };
        if !namespace.contains('.') {
            return None;
        }
        rest = tail;
        while !rest.is_empty() && rest[0] != "providers" {
            let [_, _, tail @ ..] = rest else {
                return None;
            };
            rest = tail;
        }
    }
    Some(format!("/{path}"))
}

fn role_definition_arm(raw: &str) -> Option<String> {
    if raw.contains('|') {
        return None;
    }
    let id = arm(raw)?;
    let (_, name) = id.rsplit_once("/providers/microsoft.authorization/roledefinitions/")?;
    (!name.contains('/')).then_some(id)
}

fn modules<'a>(module: &'a Value, values: &mut BTreeMap<&'a str, &'a Value>) {
    for r in module["resources"].as_array().into_iter().flatten() {
        if let Some(address) = r["address"].as_str() {
            values.insert(address, r);
        }
    }
    for child in module["child_modules"].as_array().into_iter().flatten() {
        modules(child, values);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    links: BTreeSet<(usize, usize, EdgeKind)>,
    notes: Vec<(usize, &'static str, &'static str, String)>,
}

fn credential_subscription(resource: &str, field: &str) -> bool {
    field == "subscription_id"
        && matches!(
            resource,
            "azurerm_automation_connection_certificate"
                | "azurerm_automation_connection_classic_certificate"
                | "azurerm_automation_connection_service_principal"
        )
}

fn sensitive_path(mask: &Value, path: &str) -> bool {
    if mask == true {
        return true;
    }
    if path.is_empty() {
        return match mask {
            Value::Array(items) => items.iter().any(|m| sensitive_path(m, "")),
            Value::Object(fields) => fields.values().any(|m| sensitive_path(m, "")),
            _ => false,
        };
    }
    let (key, rest) = path.split_once('.').unwrap_or((path, ""));
    if let Some(rows) = mask.as_array() {
        return match key.parse::<usize>() {
            Ok(index) => rows.get(index).is_some_and(|m| sensitive_path(m, rest)),
            Err(_) => rows.iter().any(|m| sensitive_path(m, path)),
        };
    }
    mask.get(key).is_some_and(|m| sensitive_path(m, rest))
}

fn unique_matching(candidates: &[usize], mut accepts: impl FnMut(usize) -> bool) -> Option<usize> {
    let mut matches = candidates.iter().copied().filter(|p| accepts(*p));
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

pub(crate) fn collect(
    plan: &Value,
    nodes: &[TerraformEntity],
    references: &[AttributeReference],
    kubernetes: &super::kubernetes::Facts,
) -> Facts {
    let mut facts = Facts::default();
    if !nodes
        .iter()
        .any(|n| role(n).is_some() || extended::drawing(n).is_some())
    {
        return facts;
    }
    let mut planned = BTreeMap::new();
    modules(&plan["planned_values"]["root_module"], &mut planned);
    let changes: BTreeMap<_, _> = plan["resource_changes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some((
                (r["address"].as_str()?, r["deposed"].as_str()),
                &r["change"],
            ))
        })
        .collect();
    let values_at = |i: usize, before: bool| {
        let n = &nodes[i];
        let r = planned
            .get(n.address.as_str())
            .copied()
            .unwrap_or(&Value::Null);
        if let Some(c) = changes.get(&(n.address.as_str(), n.deposed_key.as_deref())) {
            if before {
                (
                    &c["before"],
                    [&c["before_sensitive"], &Value::Null, &Value::Null],
                )
            } else {
                (
                    &c["after"],
                    [
                        &c["after_sensitive"],
                        &c["after_unknown"],
                        &r["sensitive_values"],
                    ],
                )
            }
        } else {
            (
                &r["values"],
                [&r["sensitive_values"], &Value::Null, &Value::Null],
            )
        }
    };
    let value_at = |i, key: &str, before| {
        let (v, masks) = values_at(i, before);
        if masks
            .iter()
            .any(|mask| mask == &&Value::Bool(true) || mask[key] == true)
        {
            None
        } else {
            v[key].as_str()
        }
    };
    let value = |i: usize, key: &str| value_at(i, key, nodes[i].action == Action::Delete);
    for (i, _) in nodes.iter().enumerate().filter(|(_, n)| role(n).is_some()) {
        if let Some(location) = value(i, "location").filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'-')
        }) {
            facts
                .notes
                .push((i, "location", "Azure location", location.to_owned()));
        }
    }
    let mut ids: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    let mut own = BTreeMap::new();
    for (i, n) in nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| n.mode == EntityMode::Managed && n.provider.source() == Some(PROVIDER))
    {
        let identity = |before| {
            if n.resource_type == "azurerm_role_definition" {
                return value_at(i, "role_definition_resource_id", before)
                    .and_then(role_definition_arm)
                    .or_else(|| value_at(i, "id", before).and_then(role_definition_arm));
            }
            let id = value_at(i, "id", before).and_then(arm);
            if n.resource_type == "azurerm_storage_container" {
                value_at(i, "resource_manager_id", before)
                    .and_then(arm)
                    .or(id)
            } else if n.resource_type == "azurerm_subscription" {
                value_at(i, "subscription_id", before)
                    .and_then(subscription)
                    .or(id)
            } else {
                id
            }
        };
        if matches!(n.action, Action::Update | Action::Replace) {
            if let Some(previous) = identity(true) {
                ids.entry((previous, true)).or_default().push(i);
            }
        }
        if let Some(id) = identity(n.action == Action::Delete) {
            ids.entry((id.clone(), n.action == Action::Delete))
                .or_default()
                .push(i);
            if n.action == Action::Unchanged {
                ids.entry((id.clone(), true)).or_default().push(i);
            }
            own.insert(i, id);
        }
    }
    for (i, id) in &own {
        let mut path = id.as_str();
        while let Some((prefix, _)) = path.rsplit_once('/') {
            path = prefix;
            if let Some(parent) = ids.get(&(prefix.to_owned(), nodes[*i].action == Action::Delete))
            {
                let mut containers = parent
                    .iter()
                    .copied()
                    .filter(|p| role(&nodes[*p]) == Some(ResourceRole::Container));
                if let Some(parent) = containers.next() {
                    if containers.next().is_none() {
                        facts.links.insert((parent, *i, EdgeKind::Containment));
                    }
                    break;
                }
            }
        }
    }
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| role(n).is_some()) {
        for (field, ty) in [
            ("management_group_id", "azurerm_management_group"),
            ("parent_management_group_id", "azurerm_management_group"),
            ("subscription_id", "azurerm_subscription"),
        ] {
            if credential_subscription(&n.resource_type, field) {
                continue;
            }
            if let Some(id) = value(i, field).and_then(|s| arm(s).or_else(|| subscription(s))) {
                if let Some(p) = ids
                    .get(&(id, n.action == Action::Delete))
                    .and_then(|candidates| {
                        unique_matching(candidates, |p| nodes[p].resource_type == ty)
                    })
                {
                    if p != i {
                        let kind = if n.resource_type.ends_with("_association") {
                            EdgeKind::Connection
                        } else {
                            EdgeKind::Containment
                        };
                        facts.links.insert((p, i, kind));
                    }
                }
            }
        }
    }
    for r in references
        .iter()
        .filter(|r| r.complete && r.issues.is_empty())
    {
        let [p] = r.sources.as_slice() else {
            continue;
        };
        let n = &nodes[r.target];
        if n.provider.source() != Some(PROVIDER)
            || n.mode != EntityMode::Managed
            || n.action == Action::Delete
            || nodes[*p].action == Action::Delete
            || *p == r.target
            || role(&nodes[*p]) != Some(ResourceRole::Container)
        {
            continue;
        }
        if credential_subscription(&n.resource_type, &r.attribute) {
            continue;
        }
        let (ty, attr) = match r.attribute.as_str() {
            "resource_group_name" => ("azurerm_resource_group", "name"),
            "parent_management_group_id" | "management_group_id" => {
                ("azurerm_management_group", "id")
            }
            "subscription_id" => ("azurerm_subscription", "subscription_id"),
            _ => continue,
        };
        let (_, target_masks) = values_at(r.target, false);
        let (_, source_masks) = values_at(*p, false);
        if [target_masks[0], target_masks[2]]
            .iter()
            .any(|m| sensitive_path(m, &r.attribute))
            || [source_masks[0], source_masks[2]]
                .iter()
                .any(|m| sensitive_path(m, attr))
        {
            continue;
        }
        if nodes[*p].resource_type != ty
            || !r.source_attributes.iter().eq([attr])
            || value(r.target, &r.attribute).is_some_and(|a| match value(*p, attr) {
                Some(b) => !a.eq_ignore_ascii_case(b),
                None => attr == "name",
            })
        {
            continue;
        }
        if attr == "name"
            && (n.provider_configuration.is_none()
                || n.provider_configuration != nodes[*p].provider_configuration)
        {
            continue;
        }
        let kind = if n.resource_type.ends_with("_association") {
            EdgeKind::Connection
        } else {
            EdgeKind::Containment
        };
        if kind == EdgeKind::Containment
            && ((own.contains_key(&r.target) && r.attribute != "parent_management_group_id")
                || facts
                    .links
                    .iter()
                    .any(|(_, c, k)| *c == r.target && *k == kind))
        {
            continue;
        }
        facts.links.insert((*p, r.target, kind));
    }
    links::collect(nodes, references, &ids, values_at, &mut facts);
    extended::collect(
        &plan["configuration"]["provider_config"],
        nodes,
        references,
        values_at,
        kubernetes,
        &mut facts,
    );
    facts
}

pub(crate) fn apply(plan: &TerraformPlan, graph: &mut Graph) {
    if plan.azurerm.links.is_empty() && plan.azurerm.notes.is_empty() {
        return;
    }
    let index: BTreeMap<_, _> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| ((n.address.as_str(), n.deposed_key.as_deref()), i))
        .collect();
    let lookup = |i: usize| {
        index
            .get(&(
                plan.nodes[i].address.as_str(),
                plan.nodes[i].deposed_key.as_deref(),
            ))
            .copied()
    };
    let notes: Vec<_> = plan
        .azurerm
        .notes
        .iter()
        .filter_map(|(i, attribute, label, value)| Some((lookup(*i)?, *attribute, *label, value)))
        .collect();
    let mut represented = BTreeSet::new();
    let mut containers = BTreeSet::new();
    for &(p, c, kind) in &plan.azurerm.links {
        if let (Some(from), Some(to)) = (lookup(p), lookup(c)) {
            if kind == EdgeKind::Containment
                && plan.nodes[p].provider.source() == Some(extended::AZAPI)
                && plan.nodes[p].resource_type == "azapi_resource"
                && plan.nodes[p].mode == EntityMode::Managed
            {
                containers.insert(from);
            }
            if extended::drawing(&plan.nodes[p]).is_some()
                || extended::drawing(&plan.nodes[c]).is_some()
            {
                represented.insert((from.min(to), from.max(to)));
            }
            graph.edges.push(Edge {
                from,
                to,
                kind,
                change: (kind == EdgeKind::Association).then(|| crate::model::EdgeChange {
                    directionality: crate::model::Directionality::Directed,
                    address: plan.nodes[p].address.clone(),
                    previous_address: plan.nodes[p].previous_address.clone(),
                    metadata: plan.nodes[p].metadata.clone(),
                    action: plan.nodes[p].action,
                }),
            });
        }
    }
    graph.edges.retain(|edge| {
        edge.kind != EdgeKind::Dependency
            || !represented.contains(&(edge.from.min(edge.to), edge.from.max(edge.to)))
    });
    for parent in containers {
        graph.nodes[parent].role = ResourceRole::Container;
    }
    for (node, attribute, label, value) in notes {
        graph.nodes[node]
            .references
            .push(crate::model::ResourceReference {
                kind: crate::model::ReferenceKind::ConfiguredScope(value.clone()),
                preserve_spatial: false,
                show_spatial: true,
                attribute: attribute.into(),
                label,
                targets: Vec::new(),
                complete: true,
                dependency: false,
                issues: Default::default(),
            });
    }
}

pub(super) fn repeated_paths(resource: &str) -> &'static [&'static str] {
    match resource {
        "azurerm_linux_virtual_machine_scale_set"
        | "azurerm_windows_virtual_machine_scale_set"
        | "azurerm_orchestrated_virtual_machine_scale_set" => {
            &["network_interface.ip_configuration.subnet_id"]
        }
        "azurerm_virtual_machine" => &["storage_data_disk.managed_disk_id"],
        "azurerm_virtual_machine_scale_set" => &["network_profile.ip_configuration.subnet_id"],
        "azurerm_network_interface" => &[
            "ip_configuration.subnet_id",
            "ip_configuration.public_ip_address_id",
        ],
        "azurerm_application_gateway" => &[
            "gateway_ip_configuration.subnet_id",
            "frontend_ip_configuration.public_ip_address_id",
            "frontend_ip_configuration.subnet_id",
        ],
        "azurerm_lb" => &[
            "frontend_ip_configuration.public_ip_address_id",
            "frontend_ip_configuration.subnet_id",
        ],
        "azurerm_eventgrid_event_subscription"
        | "azurerm_eventgrid_system_topic_event_subscription" => {
            &["azure_function_endpoint.function_id"]
        }
        "azurerm_container_app" => &["registry.identity"],
        "azurerm_monitor_alert_prometheus_rule_group" => &["rule.action.action_group_id"],
        "azurerm_monitor_metric_alert" | "azurerm_monitor_activity_log_alert" => {
            &["action.action_group_id"]
        }
        "azurerm_monitor_data_collection_rule" => {
            &["destinations.log_analytics.workspace_resource_id"]
        }
        "azurerm_policy_set_definition" | "azurerm_management_group_policy_set_definition" => {
            &["policy_definition_reference.policy_definition_id"]
        }
        _ => &[],
    }
}

pub(super) fn indexed_reference(resource: &str, path: &str) -> Option<&'static str> {
    repeated_paths(resource).iter().copied().find(|expected| {
        let mut actual = path.split('.');
        let mut fields = expected.split('.').peekable();
        while let Some(field) = fields.next() {
            if actual.next() != Some(field) {
                return false;
            }
            if fields.peek().is_some()
                && actual
                    .next()
                    .and_then(|index| index.parse::<usize>().ok())
                    .is_none()
            {
                return false;
            }
        }
        actual.next().is_none()
    })
}
