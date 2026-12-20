use super::address::{parts, static_address};
use crate::model::{TerraformEntity, TerraformReference};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct State {
    changes: Vec<Value>,
    dependencies: BTreeMap<String, Vec<String>>,
    expanded: usize,
}

fn text<'a>(row: &'a Value, field: &str) -> Result<&'a str, String> {
    row[field]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("missing state resource {field}"))
}

fn list<'a>(row: &'a Value, field: &str) -> Result<&'a [Value], String> {
    match row.get(field) {
        None => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        _ => Err(format!("invalid state {field}")),
    }
}

impl State {
    pub(super) fn normalize(plan: &mut Value) -> Result<Option<Self>, String> {
        if ["planned_values", "resource_changes", "resource_drift"]
            .iter()
            .any(|key| plan.get(*key).is_some())
        {
            return Ok(None);
        }
        let mut state = Self::default();
        if plan["format_version"] == "1.0"
            && plan.as_object().is_some_and(|fields| fields.len() == 1)
        {
            plan["resource_changes"] = json!([]);
            return Ok(Some(state));
        }
        if plan.get("version").is_some() && plan.get("resources").is_some() {
            if plan["version"].as_u64() != Some(4) {
                return Err("unsupported raw Terraform state version, expected 4".into());
            }
            for row in list(plan, "resources")? {
                state.raw(row)?;
            }
        } else if plan.get("values").is_some() {
            if plan["format_version"]
                .as_str()
                .and_then(|v| v.split('.').next())
                != Some("1")
            {
                return Err("unsupported Terraform state format_version, expected 1.x".into());
            }
            let values = &plan["values"];
            if let Some(root) = values.get("root_module") {
                state.module(root)?;
            } else if !values["outputs"].is_object() {
                return Err("missing Terraform state root module".into());
            }
        } else {
            return Ok(None);
        }
        *plan = json!({"format_version":"1.0","resource_changes":[]});
        plan["resource_changes"] = Value::Array(std::mem::take(&mut state.changes));
        Ok(Some(state))
    }

    fn module(&mut self, module: &Value) -> Result<(), String> {
        if !module.is_object() {
            return Err("invalid Terraform state module".into());
        }
        for row in list(module, "resources")? {
            self.add(
                row,
                text(row, "address")?.to_owned(),
                row["provider_name"].as_str(),
                row,
                "depends_on",
            )?;
        }
        for child in list(module, "child_modules")? {
            self.module(child)?;
        }
        Ok(())
    }

    fn raw(&mut self, row: &Value) -> Result<(), String> {
        let module = match row.get("module") {
            None => String::new(),
            Some(Value::String(name)) if name.starts_with("module.") => format!("{name}."),
            _ => return Err("invalid state module address".into()),
        };
        let prefix = if row["mode"] == "data" { "data." } else { "" };
        let ty = text(row, "type")?;
        let name = text(row, "name")?;
        let provider = row["provider"]
            .as_str()
            .and_then(|s| s.rsplit_once("provider[\""))
            .and_then(|(_, s)| s.split_once("\"]"))
            .map(|(s, _)| s);
        if !row["instances"].is_array() {
            return Err("missing state instances".into());
        }
        for instance in list(row, "instances")? {
            let index = match &instance["index_key"] {
                Value::Null => String::new(),
                Value::String(_) => format!(
                    "[{}]",
                    instance["index_key"]
                        .to_string()
                        .replace("${", "$${")
                        .replace("%{", "%%{")
                ),
                v if v.is_u64() => format!("[{v}]"),
                _ => return Err("invalid state instance key".into()),
            };
            let address = format!("{module}{prefix}{ty}.{name}{index}");
            self.add(row, address, provider, instance, "dependencies")?;
        }
        Ok(())
    }

    fn add(
        &mut self,
        row: &Value,
        address: String,
        provider: Option<&str>,
        instance: &Value,
        field: &str,
    ) -> Result<(), String> {
        let ty = text(row, "type")?;
        let mode = text(row, "mode")?;
        if !instance.is_object() || !matches!(mode, "managed" | "data") {
            return Err("invalid state resource instance or mode".into());
        }
        self.expanded = self
            .expanded
            .saturating_add(address.len() + ty.len() + provider.map_or(0, str::len));
        if self.expanded > 64 * 1024 * 1024 {
            return Err("state identity data exceeds 64 MiB".into());
        }
        let deposed = match &instance["deposed"] {
            Value::Null => None,
            Value::String(key) if !key.is_empty() => Some(key),
            _ => return Err("invalid state deposed key".into()),
        };
        let deps = list(instance, field)?;
        if deposed.is_none() && !deps.is_empty() {
            let values = deps
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .ok_or("invalid state dependency")
                })
                .collect::<Result<Vec<_>, _>>()?;
            self.dependencies.insert(address.clone(), values);
        }
        self.changes.push(
            json!({"address":address,"mode":mode,"type":ty,"provider_name":provider,
            "deposed":deposed,"change":{"actions":["no-op"]}}),
        );
        Ok(())
    }

    pub(super) fn resolve(
        self,
        nodes: &[TerraformEntity],
    ) -> (Vec<TerraformReference>, Vec<DependencyIssue>) {
        let mut index = Index::default();
        for (i, node) in nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.deposed_key.is_none())
        {
            index.exact.insert(&node.address, i);
            index
                .groups
                .entry(static_address(&node.address))
                .or_default()
                .push(i);
        }
        let mut links = BTreeSet::new();
        let mut issues = Vec::new();
        let mut cache = BTreeMap::new();
        for (consumer, deps) in &self.dependencies {
            let Some(&target) = index.exact.get(consumer.as_str()) else {
                continue;
            };
            for dep in deps {
                let matched = *cache.entry(dep).or_insert_with(|| index.lookup(nodes, dep));
                let reason = match matched {
                    Ok(source) if source != target => {
                        links.insert((source, target));
                        continue;
                    }
                    Ok(_) => "self reference",
                    Err(reason) => reason,
                };
                issues.push(DependencyIssue {
                    target,
                    dependency: dep.clone(),
                    reason,
                });
            }
        }
        (
            links.into_iter().map(TerraformReference::from).collect(),
            issues,
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DependencyIssue {
    pub target: usize,
    pub dependency: String,
    pub reason: &'static str,
}

#[derive(Default)]
struct Index<'a> {
    exact: BTreeMap<&'a str, usize>,
    groups: BTreeMap<String, Vec<usize>>,
}

pub(crate) fn matches(dep: &str, addr: &str) -> bool {
    let wanted = parts(dep);
    let actual = parts(addr);
    wanted.len() == actual.len()
        && wanted.iter().zip(actual).all(|(&a, b)| {
            a == b || (!a.contains('[') && b.split_once('[').is_some_and(|(name, _)| a == name))
        })
}

impl Index<'_> {
    fn lookup(&self, nodes: &[TerraformEntity], dep: &str) -> Result<usize, &'static str> {
        if let Some(&id) = self.exact.get(dep) {
            return Ok(id);
        }
        let candidates = self
            .groups
            .get(&static_address(dep))
            .ok_or("missing target")?;
        if !dep.contains('[') {
            return match candidates.as_slice() {
                [i] => Ok(*i),
                _ => Err("ambiguous target"),
            };
        }
        let mut possible = candidates
            .iter()
            .copied()
            .filter(|&i| matches(dep, &nodes[i].address));
        match (possible.next(), possible.next()) {
            (Some(i), None) => Ok(i),
            (None, _) => Err("unresolved instance"),
            _ => Err("ambiguous target"),
        }
    }
}
