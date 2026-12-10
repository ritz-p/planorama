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
        let (from, to) = if kind == EdgeKind::Association {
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
            Value::String(s) if path.ends_with("_id") || path.ends_with("_ids") => {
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
    for (i, n) in nodes.iter().enumerate().filter(|(_, n)| role(n).is_some()) {
        let (v, m) = values(i);
        resolver.walk(i, "", v, m);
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
            } else if r.attribute.ends_with("_id") || r.attribute.ends_with("_ids") {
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
}
