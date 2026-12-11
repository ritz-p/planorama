use super::{Facts, arm, sensitive_path};
use crate::model::{Action, AttributeReference, EdgeKind, EntityMode, TerraformEntity};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

pub(crate) const AZAPI: &str = "registry.terraform.io/azure/azapi";
pub(crate) const AZUREAD: &str = "registry.terraform.io/hashicorp/azuread";

pub(crate) fn drawing(node: &TerraformEntity) -> Option<&'static str> {
    type Catalog = BTreeMap<(&'static str, &'static str, &'static str), &'static str>;
    static TYPES: OnceLock<Catalog> = OnceLock::new();
    let source = node
        .provider
        .source()?
        .strip_prefix("registry.terraform.io/")?;
    let mode = if node.mode == EntityMode::Data {
        "data"
    } else {
        "managed"
    };
    TYPES
        .get_or_init(|| {
            include_str!("../azure/types.tsv")
                .lines()
                .skip(1)
                .filter_map(|line| {
                    let f: Vec<_> = line.split('\t').collect();
                    (f[8] == "implemented").then_some(((f[0], f[1], f[2]), f[6]))
                })
                .collect()
        })
        .get(&(source, mode, node.resource_type.as_str()))
        .copied()
}

pub(crate) const MSGRAPH: &str = "registry.terraform.io/microsoft/msgraph";

mod directory;
mod msgraph;
mod workload;

type Snapshot<'a> = (&'a Value, [&'a Value; 3]);

fn at_path<'a>(mut v: &'a Value, path: &str) -> Option<&'a Value> {
    for part in path.split('.') {
        v = if v.is_array() {
            v.get(part.parse::<usize>().ok()?)?
        } else {
            v.get(part)?
        };
    }
    Some(v)
}

fn text<'a>((v, m): Snapshot<'a>, key: &str) -> Option<&'a str> {
    (!m.iter().any(|mask| sensitive_path(mask, key)))
        .then(|| at_path(v, key)?.as_str())
        .flatten()
}

fn arm_type(snapshot: Snapshot<'_>) -> Option<(&str, &str)> {
    let (kind, version) = text(snapshot, "type")?.split_once('@')?;
    let mut parts = kind.split('/');
    if !parts.next()?.contains('.')
        || parts.clone().next().is_none()
        || !parts.all(|s| !s.is_empty())
        || !kind
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"./_-".contains(&b))
        || version.is_empty()
        || !version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return None;
    }
    Some((kind, version))
}

struct Context<'a, F> {
    providers: &'a Value,
    nodes: &'a [TerraformEntity],
    references: &'a [AttributeReference],
    values: F,
}

impl<'a, F: Fn(usize, bool) -> Snapshot<'a>> Context<'a, F> {
    fn snapshot(&self, i: usize, p: usize) -> Snapshot<'a> {
        (self.values)(
            p,
            self.nodes[i].action == Action::Delete && self.nodes[p].action != Action::Unchanged,
        )
    }

    fn resolve(
        &self,
        i: usize,
        key: &str,
        field: &str,
        accept: impl Fn(usize, bool) -> bool,
        normalize: impl Fn(&str) -> Option<String>,
    ) -> Option<usize> {
        let (v, m) = self.snapshot(i, i);
        if [m[0], m[2]].iter().any(|mask| sensitive_path(mask, key)) {
            return None;
        }
        let eligible = |p: usize, explicit: bool| p != i && self.live(i, p) && accept(p, explicit);
        let raw = text((v, m), key);
        let known = raw.and_then(&normalize);
        if raw.is_some() && known.is_none() {
            return None;
        }
        if let Some(id) = &known {
            let mut candidates = (0..self.nodes.len()).filter(|&p| {
                eligible(p, false)
                    && text(self.snapshot(i, p), field)
                        .and_then(&normalize)
                        .as_ref()
                        == Some(id)
            });
            if let Some(first) = candidates.next() {
                return candidates.next().is_none().then_some(first);
            }
        }
        if self.nodes[i].action == Action::Delete
            || (known.is_none() && at_path(v, key).is_some() && !sensitive_path(m[1], key))
        {
            return None;
        }
        let mut sources = BTreeSet::new();
        for r in self
            .references
            .iter()
            .filter(|r| r.target == i && r.attribute == key)
        {
            super::links::reference_value(v, key, &r.indexed_block_lengths)?;
            if !r.complete || r.sources.len() != 1 || !r.source_attributes.iter().eq([field]) {
                return None;
            }
            let p = r.sources[0];
            let (_, m) = self.snapshot(i, p);
            if !eligible(p, true) || [m[0], m[2]].iter().any(|s| sensitive_path(s, field)) {
                return None;
            }
            if let Some(id) = &known {
                if text(self.snapshot(i, p), field)
                    .and_then(&normalize)
                    .as_ref()
                    != Some(id)
                {
                    return None;
                }
            }
            sources.insert(p);
        }
        (sources.len() == 1).then(|| *sources.first().unwrap())
    }

    fn arm_value_target(
        &self,
        i: usize,
        id: &str,
        accept: impl Fn(usize) -> bool,
    ) -> Option<usize> {
        let mut candidates = (0..self.nodes.len()).filter(|&p| {
            p != i
                && self.live(i, p)
                && self.arm_resource(p)
                && text(self.snapshot(i, p), "id").and_then(arm).as_deref() == Some(id)
        });
        let first = candidates.next()?;
        (candidates.next().is_none() && accept(first)).then_some(first)
    }

    fn known_parent(&self, i: usize) -> Option<usize> {
        let snap = self.snapshot(i, i);
        if snap.0.get("parent_id").is_some()
            || snap.1.iter().any(|m| sensitive_path(m, "parent_id"))
        {
            return None;
        }
        let id = arm(text(snap, "id")?)?;
        let (head, _) = id.rsplit_once('/')?;
        let (scope, _) = head.rsplit_once('/')?;
        let parent = if let Some((prefix, ns)) = scope.rsplit_once("/providers/") {
            if ns.contains('/') { scope } else { prefix }
        } else {
            scope
        };
        self.arm_value_target(i, &arm(parent)?, |_| true)
    }

    fn azurerm_read(&self, i: usize, facts: &mut Facts) {
        let n = &self.nodes[i];
        if drawing(n) != Some("Read") {
            return;
        }
        if let Some(id) = text(self.snapshot(i, i), "id").and_then(arm) {
            if let Some(p) = self.arm_value_target(i, &id, |p| {
                let other = &self.nodes[p];
                if other.provider.source() == Some(AZAPI) {
                    let Some((kind, _)) = arm_type(self.snapshot(i, p)) else {
                        return false;
                    };
                    return include_str!("../azure/arm-types.tsv")
                        .lines()
                        .skip(1)
                        .filter_map(|line| line.split_once('\t'))
                        .any(|(k, t)| k.eq_ignore_ascii_case(kind) && t == n.resource_type);
                }
                other.resource_type == n.resource_type
                    || n.resource_type == "azurerm_virtual_machine"
                        && matches!(
                            other.resource_type.as_str(),
                            "azurerm_linux_virtual_machine" | "azurerm_windows_virtual_machine"
                        )
            }) {
                facts.links.insert((i, p, EdgeKind::Association));
            }
            return;
        }
        if let Some(p) = self.resolve(
            i,
            "id",
            "id",
            |p, _| {
                self.nodes[p].provider.source() == Some(super::PROVIDER)
                    && self.nodes[p].mode == EntityMode::Managed
                    && (self.nodes[p].resource_type == n.resource_type
                        || n.resource_type == "azurerm_virtual_machine"
                            && matches!(
                                self.nodes[p].resource_type.as_str(),
                                "azurerm_linux_virtual_machine" | "azurerm_windows_virtual_machine"
                            ))
            },
            arm,
        ) {
            facts.links.insert((i, p, EdgeKind::Association));
        }
    }

    fn arm_resource(&self, p: usize) -> bool {
        let n = &self.nodes[p];
        n.mode == EntityMode::Managed
            && ((n.provider.source() == Some(AZAPI) && n.resource_type == "azapi_resource")
                || (n.provider.source() == Some(super::PROVIDER) && super::role(n).is_some()))
    }

    fn compatible_arm_type(&self, i: usize, p: usize) -> bool {
        let Some((kind, _)) = arm_type(self.snapshot(i, i)) else {
            return false;
        };
        if self.nodes[p].provider.source() == Some(AZAPI) {
            return arm_type(self.snapshot(i, p))
                .is_some_and(|(other, _)| other.eq_ignore_ascii_case(kind));
        }
        include_str!("../azure/arm-types.tsv")
            .lines()
            .skip(1)
            .filter_map(|line| line.split_once('\t'))
            .any(|(a, r)| a.eq_ignore_ascii_case(kind) && r == self.nodes[p].resource_type)
    }

    fn rbac(&self, i: usize, facts: &mut Facts) {
        let n = &self.nodes[i];
        let api = n.provider.source() == Some(AZAPI);
        let snap = self.snapshot(i, i);
        if api
            && !arm_type(snap).is_some_and(|(kind, _)| {
                kind.eq_ignore_ascii_case("Microsoft.Authorization/roleAssignments")
            })
        {
            return;
        }
        let path = if api {
            "body.properties.principalId"
        } else {
            "principal_id"
        };
        let scope = if api { "parent_id" } else { "scope" };
        let tenant = self.tenant(i);
        let eligible = |p: usize, explicit: bool| {
            let other = self.tenant(p);
            let n = &self.nodes[p];
            n.provider.source() == Some(AZUREAD)
                && matches!(
                    n.resource_type.as_str(),
                    "azuread_user"
                        | "azuread_group"
                        | "azuread_group_without_members"
                        | "azuread_service_principal"
                )
                && (tenant.is_some() && tenant == other
                    || explicit && (tenant.is_none() || other.is_none()))
        };
        if let Some(p) = self.resolve(i, path, "object_id", eligible, directory::uuid) {
            facts.links.insert((i, p, EdgeKind::Association));
        }
        if !api {
            if let Some(p) = self.resolve(i, scope, "id", |p, _| self.arm_resource(p), arm) {
                if self.nodes[p].provider.source() == Some(AZAPI) {
                    facts.links.insert((i, p, EdgeKind::Association));
                }
            }
        }
        if api {
            if let Some(role) = self.resolve(
                i,
                "body.properties.roleDefinitionId",
                "role_definition_resource_id",
                |p, _| {
                    self.nodes[p].provider.source() == Some(super::PROVIDER)
                        && self.nodes[p].resource_type == "azurerm_role_definition"
                        && self.nodes[p].mode == EntityMode::Managed
                },
                super::role_definition_arm,
            ) {
                facts.links.insert((i, role, EdgeKind::Association));
            }
        }
    }

    fn networking(&self, i: usize, facts: &mut Facts) {
        let snapshot = self.snapshot(i, i);
        let count = snapshot.0["ip_configuration"]
            .as_array()
            .map_or(0, Vec::len);
        for slot in 0..count {
            let path = format!("ip_configuration.{slot}.subnet_id");
            let subnet = |p: usize| {
                self.arm_resource(p)
                    && (self.nodes[p].resource_type == "azurerm_subnet"
                        || arm_type(self.snapshot(i, p)).is_some_and(|(k, _)| {
                            k.eq_ignore_ascii_case("Microsoft.Network/virtualNetworks/subnets")
                        }))
            };
            if let Some(parent) = self.resolve(i, &path, "id", |p, _| subnet(p), arm) {
                if self.nodes[parent].provider.source() == Some(AZAPI) {
                    facts.links.insert((parent, i, EdgeKind::Connection));
                }
            } else if let Some(id) = text(snapshot, &path).and_then(arm) {
                let competing = (0..self.nodes.len())
                    .filter(|&p| {
                        self.live(i, p)
                            && subnet(p)
                            && text(self.snapshot(i, p), "id").and_then(arm).as_ref() == Some(&id)
                    })
                    .collect::<Vec<_>>();
                if competing.len() > 1 {
                    for parent in competing {
                        facts.links.remove(&(parent, i, EdgeKind::Connection));
                    }
                }
            }
        }
    }
    fn private_dns_zone_group(&self, i: usize, facts: &mut Facts) {
        let snap = self.snapshot(i, i);
        let Some(configs) = snap
            .0
            .pointer("/body/properties/privateDnsZoneConfigs")
            .and_then(Value::as_array)
        else {
            return;
        };
        for slot in 0..configs.len() {
            let key =
                format!("body.properties.privateDnsZoneConfigs.{slot}.properties.privateDnsZoneId");
            if let Some(zone) = self.resolve(
                i,
                &key,
                "id",
                |p, _| {
                    self.arm_resource(p)
                        && (self.nodes[p].resource_type == "azurerm_private_dns_zone"
                            || arm_type(self.snapshot(i, p)).is_some_and(|(kind, _)| {
                                kind.eq_ignore_ascii_case("Microsoft.Network/privateDnsZones")
                            }))
                },
                arm,
            ) {
                facts.links.insert((i, zone, EdgeKind::Association));
            }
        }
    }
    fn azapi(&self, i: usize, facts: &mut Facts) {
        let snapshot = self.snapshot(i, i);
        if let Some((kind, version)) = arm_type(snapshot) {
            if let Some((_, resource)) = include_str!("../azure/arm-types.tsv")
                .lines()
                .skip(1)
                .filter_map(|row| row.split_once('\t'))
                .find(|(name, _)| name.eq_ignore_ascii_case(kind))
            {
                if let Some(service) = super::service_name(resource) {
                    facts
                        .notes
                        .push((i, "service", "Azure service", service.into()));
                }
            }
            if let Some(name) = text(snapshot, "name") {
                facts.notes.push((i, "name", "Azure name", name.into()));
            }
            facts.notes.push((i, "type", "ARM type", kind.to_owned()));
            facts
                .notes
                .push((i, "api_version", "API version", version.to_owned()));
        }
        if self.nodes[i].mode == EntityMode::Managed
            && self.nodes[i].resource_type == "azapi_resource"
            && arm_type(snapshot).is_some_and(|(kind, _)| {
                kind.eq_ignore_ascii_case("Microsoft.Network/privateEndpoints/privateDnsZoneGroups")
            })
        {
            self.private_dns_zone_group(i, facts);
        }
        if self.nodes[i].mode == EntityMode::Data {
            let ty = self.nodes[i].resource_type.as_str();
            let key = match ty {
                "azapi_resource"
                    if snapshot.0.get("resource_id").is_none()
                        && !snapshot.1.iter().any(|m| sensitive_path(m, "resource_id")) =>
                {
                    "id"
                }
                "azapi_resource" | "azapi_resource_action" => "resource_id",
                "azapi_resource_list" => "parent_id",
                _ => return,
            };
            if let Some(target) = self.resolve(
                i,
                key,
                "id",
                |p, _| {
                    self.arm_resource(p)
                        && (ty == "azapi_resource_list" || self.compatible_arm_type(i, p))
                },
                arm,
            ) {
                facts.links.insert((i, target, EdgeKind::Association));
            }
            return;
        }
        match self.nodes[i].resource_type.as_str() {
            "azapi_data_plane_resource" => return,
            "azapi_resource_action" | "azapi_update_resource" => {
                if let Some(target) =
                    self.resolve(i, "resource_id", "id", |p, _| self.arm_resource(p), arm)
                {
                    facts.links.insert((i, target, EdgeKind::Association));
                }
                return;
            }
            _ => {}
        }
        if let Some(parent) = self
            .resolve(i, "parent_id", "id", |p, _| self.arm_resource(p), arm)
            .or_else(|| self.known_parent(i))
        {
            facts.links.insert((parent, i, EdgeKind::Containment));
        }
    }
}

pub(super) fn collect<'a>(
    providers: &'a Value,
    nodes: &'a [TerraformEntity],
    references: &'a [AttributeReference],
    values: impl Fn(usize, bool) -> Snapshot<'a>,
    kubernetes: &crate::provider::kubernetes::Facts,
    facts: &mut Facts,
) {
    let ctx = Context {
        providers,
        nodes,
        references,
        values,
    };
    ctx.workload_identity(kubernetes, facts);
    if !nodes.iter().any(|n| drawing(n).is_some()) {
        return;
    }
    for (i, node) in nodes.iter().enumerate() {
        if node.provider.source() == Some(super::PROVIDER)
            && node.mode == EntityMode::Managed
            && node.resource_type == "azurerm_network_interface"
        {
            ctx.networking(i, facts);
        }
        if node.mode == EntityMode::Managed
            && ((node.provider.source() == Some(super::PROVIDER)
                && node.resource_type == "azurerm_role_assignment")
                || (node.provider.source() == Some(AZAPI)
                    && node.resource_type == "azapi_resource"))
        {
            ctx.rbac(i, facts);
        }
        if let Some(label) = drawing(node) {
            facts
                .notes
                .push((i, "drawing", "Azure resource", label.into()));
            if node.provider.source() == Some(MSGRAPH) {
                ctx.graph_object(i, facts);
            } else if node.provider.source() == Some(AZAPI) {
                ctx.azapi(i, facts);
            } else if node.provider.source() == Some(AZUREAD) {
                ctx.directory(i, facts);
            } else if node.provider.source() == Some(super::PROVIDER) {
                ctx.azurerm_read(i, facts);
            }
        }
    }
}
