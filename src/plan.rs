mod address;
mod attributes;
mod changed_paths;
mod checks;
mod collections;
mod drift;
mod entity;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod evidence;
mod operations;
mod outputs;
mod providers;
mod references;
mod relevance;
mod remote;
mod routes;
pub(crate) mod state;
mod states;
#[cfg(test)]
pub use states::parse_inputs;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use states::parse_inputs_with;
#[cfg(test)]
#[path = "../tests/unit/plan.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/plan/compatibility.rs"]
mod compatibility_tests;

use crate::model::{Action, EntityMode, PlanStatus, TerraformEntity, TerraformPlan};
use address::static_address;
use references::{collect_config, resolve};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn parse(json: &str) -> Result<TerraformPlan, String> {
    parse_with_value_matches(json, false)
}

pub(crate) fn parse_with_value_matches(json: &str, recover: bool) -> Result<TerraformPlan, String> {
    parse_with_provider_bindings(json, recover, |_| {})
}

pub(crate) fn parse_with_provider_bindings(
    json: &str,
    recover: bool,
    bind: impl FnOnce(&mut [TerraformEntity]),
) -> Result<TerraformPlan, String> {
    let _timing = crate::timing::span("terraform_parse_resolve", &[("input_bytes", json.len())]);
    let mut plan: Value = serde_json::from_str(json.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("invalid JSON: {e}"))?;
    let state = state::State::normalize(&mut plan)?;
    let version = plan["format_version"]
        .as_str()
        .ok_or("missing format_version; expected terraform show -json output")?;
    match version.split('.').next() {
        Some("1") => {}
        _ => return Err(format!("unsupported plan format_version: {version}")),
    }
    if !plan["resource_changes"].is_array()
        && !plan["planned_values"].is_object()
        && !plan["resource_drift"].is_array()
    {
        return Err("expected plan JSON containing resource_changes or planned_values".into());
    }
    let mut nodes = BTreeMap::new();
    collect_values(&plan["planned_values"]["root_module"], &mut nodes, false);
    let planned_providers: BTreeMap<_, _> = nodes
        .iter()
        .filter(|(_, node)| node.provider.is_explicit())
        .map(|(key, node)| (key.clone(), node.provider.clone()))
        .collect();
    let mut changed_identities = BTreeSet::new();
    for change in plan["resource_changes"].as_array().into_iter().flatten() {
        let address = change["address"]
            .as_str()
            .ok_or("resource change is missing address")?;
        let mut node = entity::parse(change, address, parse_action(&change["change"]["actions"]));
        node.metadata = operations::parse(&change["change"]);
        node.metadata.action_reason = change["action_reason"].as_str().map(str::to_owned);
        if !node.provider.is_explicit() {
            if let Some(provider) = planned_providers.get(&(address.to_owned(), None)) {
                node.provider = provider.clone();
            }
        }
        let identity = (address.to_owned(), node.deposed_key.clone());
        if !changed_identities.insert(identity.clone()) {
            return Err("duplicate resource change identity".into());
        }
        nodes.insert(identity, node);
    }
    let mut symbols = BTreeMap::new();
    if let Some(variables) = plan["variables"].as_object() {
        for name in variables.keys() {
            symbols.insert(format!("var.{name}"), BTreeSet::new());
        }
    }
    collect_config(
        &plan["configuration"]["root_module"],
        "",
        &BTreeSet::new(),
        &mut symbols,
    );
    let mut prior_data = BTreeMap::new();
    collect_values(
        &plan["prior_state"]["values"]["root_module"],
        &mut prior_data,
        true,
    );
    for (address, node) in prior_data {
        if symbols.contains_key(&static_address(&address.0)) {
            nodes.entry(address).or_insert(node);
        }
    }
    let mut nodes: Vec<_> = nodes.into_values().collect();
    providers::enrich(&plan, &mut nodes);
    routes::enrich(&plan, &mut nodes);
    let mut drift = drift::collect(&plan, &mut nodes)?;
    let relevant_attributes = relevance::collect(&plan, &mut nodes, &mut drift);
    let (edges, state_issues) = match state {
        Some(state) => {
            let (edges, issues) = state.resolve(&nodes);
            (edges, Some(issues))
        }
        None => (resolve(&nodes, &symbols), None),
    };
    let mut attributes = attributes::collect(
        &plan["configuration"]["root_module"],
        &nodes,
        &symbols,
        false,
    );
    let mut configured_value_matches =
        collections::annotate(&plan, &mut nodes, &mut attributes, recover, bind);
    let google = crate::provider::google::resolve(
        &plan,
        &mut nodes,
        &attributes,
        &mut configured_value_matches,
    );
    let graph_references = attributes::collect(
        &plan["configuration"]["root_module"],
        &nodes,
        &symbols,
        true,
    );
    let kubernetes = crate::provider::kubernetes::collect(&plan, &nodes);
    Ok(TerraformPlan {
        state_issues,
        google,
        azurerm: crate::provider::azurerm::collect(&plan, &nodes, &attributes, &kubernetes),
        kubernetes,
        configured_value_matches,
        modules: crate::model::modules::Inventory::collect(&plan, &nodes)?,
        remote_references: remote::collect(&plan["configuration"]["root_module"], &nodes),
        outputs: outputs::collect(
            &plan["configuration"]["root_module"],
            &plan["output_changes"],
            &nodes,
            &symbols,
        ),
        checks: checks::parse(&plan["checks"], &nodes),
        status: PlanStatus {
            applyable: plan["applyable"].as_bool(),
            complete: plan["complete"].as_bool(),
            errored: plan["errored"].as_bool(),
        },
        nodes,
        edges,
        attributes,
        graph_references,
        drift,
        relevant_attributes,
    })
}

fn parse_action(actions: &Value) -> Action {
    let actions: Vec<_> = actions
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    match actions.as_slice() {
        actions if actions.contains(&"create") && actions.contains(&"delete") => Action::Replace,
        ["no-op"] => Action::Unchanged,
        ["create"] => Action::Create,
        ["update"] => Action::Update,
        ["delete"] => Action::Delete,
        ["read"] => Action::Read,
        _ => Action::Other,
    }
}

fn collect_values(
    module: &Value,
    nodes: &mut BTreeMap<(String, Option<String>), TerraformEntity>,
    data_only: bool,
) {
    for resource in module["resources"].as_array().into_iter().flatten() {
        if let Some(address) = resource["address"].as_str() {
            let node = entity::parse(resource, address, Action::Unchanged);
            if data_only && node.mode != EntityMode::Data {
                continue;
            }
            nodes.entry((address.into(), None)).or_insert(node);
        }
    }
    for child in module["child_modules"].as_array().into_iter().flatten() {
        collect_values(child, nodes, data_only);
    }
}
