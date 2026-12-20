use crate::model::{PlanInput, StateId};
use crate::{plan, semantic, svg};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::Path;

pub(super) fn run(
    inputs: (BTreeMap<StateId, String>, &super::provider_plan::Options),
    output: &Path,
    format: svg::Options,
    output_options: (super::OutputFormat, Option<&str>),
    diagnostics: (
        bool,
        &super::layout_diagnostics::Options,
        &super::coverage_report::Options,
    ),
    mappings: &[crate::model::cross_state::Mapping],
    filter: &crate::view::Options,
) -> Result<(), String> {
    let (output_format, svg_prefix) = output_options;
    let (inputs, provider_plan) = inputs;
    let (diagnostics, layout_diagnostics, coverage_report) = diagnostics;
    let inputs = read_inputs(inputs, output)?;
    let plans = plan::parse_inputs_with(inputs, |id, json| {
        let evidence = provider_plan.load(Some(id), json)?;
        plan::parse_with_provider_bindings(json, filter.cloudflare_value_matches, |nodes| {
            if let Some(evidence) = evidence {
                evidence.apply(nodes);
            }
        })
    })?;
    let cross = semantic::cross_state::resolve(&plans, mappings);
    if diagnostics {
        let mut stderr = io::stderr().lock();
        for diagnostic in &cross.diagnostics {
            writeln!(
                stderr,
                "state={:?}: {}: address={:?}, remote={:?}, output={:?}",
                diagnostic.consumer.state.as_str(),
                diagnostic.reason.description(),
                diagnostic.consumer.address,
                diagnostic.remote,
                diagnostic.output
            )
            .map_err(|e| format!("cannot write diagnostics: {e}"))?;
        }
        for edge in &cross.edges {
            let crate::model::cross_state::CrossStateProvenance::TerraformRemoteState {
                remote,
                output,
                ..
            } = &edge.provenance;
            writeln!(
                stderr,
                "cross-state: {:?}:{:?} -> {:?}:{:?} via {:?}.outputs.{:?}",
                edge.from.state.as_str(),
                edge.from.address,
                edge.to.state.as_str(),
                edge.to.address,
                remote,
                output
            )
            .map_err(|e| format!("cannot write diagnostics: {e}"))?;
        }
    }
    let mut graphs = BTreeMap::new();
    for (id, raw) in &plans.states {
        if diagnostics {
            let mut stderr = io::stderr().lock();
            super::state_warnings(&mut stderr, raw, Some(id.as_str()))?;
            for relevant in &raw.relevant_attributes {
                writeln!(
                    stderr,
                    "state={:?}: relevance: resource={:?}, matched={}, path={:?}",
                    id.as_str(),
                    relevant.resource,
                    relevant.matched,
                    relevant.path
                )
                .map_err(|e| format!("cannot write diagnostics: {e}"))?;
            }
            for diagnostic in semantic::diagnostics::collect(raw) {
                writeln!(
                    stderr,
                    "state={:?}: warning: {}: address={:?}, attribute={:?}",
                    id.as_str(),
                    diagnostic.reason.description(),
                    diagnostic.address,
                    diagnostic.attribute
                )
                .map_err(|e| format!("cannot write diagnostics: {e}"))?;
            }
        }
        graphs.insert(id.clone(), semantic::transform(raw));
    }
    let architecture = crate::model::cross_state::Architecture {
        states: graphs,
        relationships: cross.edges,
    };
    let architecture = crate::view::apply(&architecture, filter)?;
    let mut report = serde_json::Value::Null;
    let composition_timing = crate::timing::span(
        "composition_serialization",
        &[("states", architecture.states.len())],
    );
    let image = match output_format {
        super::OutputFormat::Json | super::OutputFormat::Mermaid => {
            super::architecture_json::export(
                architecture
                    .states
                    .iter()
                    .map(|(id, graph)| (Some(id.as_str()), &**graph)),
                architecture.relationships(),
                matches!(output_format, super::OutputFormat::Mermaid),
            )?
        }
        output if filter.view == crate::view::Purpose::Overview => crate::overview::render(
            architecture
                .states
                .iter()
                .map(|(id, g)| (id.as_str(), &**g)),
            architecture.relationships().len(),
            matches!(output, super::OutputFormat::Html),
        ),
        super::OutputFormat::Svg if layout_diagnostics.enabled() => svg::render_states_report(
            &architecture,
            format,
            svg::Content::Standard,
            Some(&mut report),
        ),
        super::OutputFormat::Html if layout_diagnostics.enabled() => {
            crate::html::render_states_report(
                &architecture,
                format,
                &mut report,
                layout_diagnostics.html,
            )
        }
        super::OutputFormat::Svg => svg::render_states(&architecture, format),
        super::OutputFormat::Html => crate::html::render_states(&architecture, format),
    };
    drop(composition_timing);
    let image = crate::html::generation::attach(
        image,
        filter,
        format,
        layout_diagnostics.html,
        architecture.states.keys().map(|id| id.as_str()).collect(),
        mappings
            .iter()
            .map(|mapping| {
                serde_json::json!({
                    "consumer": mapping.consumer.as_str(), "remote": mapping.remote,
                    "producer": mapping.producer.as_str(),
                })
            })
            .collect(),
    );
    let image = super::svg_ids::apply(image, svg_prefix)?;
    let _timing = crate::timing::span("output_io", &[("output_bytes", image.len())]);
    layout_diagnostics.write(&report, output)?;
    coverage_report.write(
        architecture
            .states
            .iter()
            .map(|(id, graph)| (id.as_str(), &graph.coverage)),
        filter,
    )?;
    if output == Path::new("-") {
        io::stdout()
            .write_all(image.as_bytes())
            .map_err(|e| format!("cannot write stdout: {e}"))?;
    } else {
        std::fs::write(output, image)
            .map_err(|e| format!("cannot write {}: {e}", output.display()))?;
        eprintln!(
            "Wrote {} ({} states)",
            output.display(),
            architecture.states.len()
        );
    }
    Ok(())
}

pub(crate) fn protect_input(input: &str, output: &Path) -> Result<(), String> {
    if input == "-" {
        return Ok(());
    }
    let resolved_input =
        std::fs::canonicalize(input).map_err(|e| format!("cannot read {input}: {e}"))?;
    if output == Path::new("-") {
        return Ok(());
    }
    super::files::reject_same_file(Path::new(input), output)?;
    let absolute = if output.is_absolute() {
        output.to_owned()
    } else {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(output)
    };
    let resolved_output = absolute
        .parent()
        .and_then(|p| p.canonicalize().ok())
        .zip(absolute.file_name())
        .map(|(p, name)| p.join(name));
    if output.canonicalize().ok().as_ref() == Some(&resolved_input)
        || resolved_output.as_ref() == Some(&resolved_input)
    {
        return Err("input and output must be different files".into());
    }
    Ok(())
}

fn read_inputs(inputs: BTreeMap<StateId, String>, output: &Path) -> Result<Vec<PlanInput>, String> {
    if inputs.values().filter(|path| path.as_str() == "-").count() > 1 {
        return Err("stdin may be used by only one state".into());
    }
    for (id, path) in &inputs {
        protect_input(path, output).map_err(|e| format!("state {:?}: {e}", id.as_str()))?;
    }
    inputs
        .into_iter()
        .map(|(state_id, path)| {
            let _timing = crate::timing::span("input_io", &[]);
            let mut plan_json = String::new();
            if path == "-" {
                io::stdin().read_to_string(&mut plan_json).map_err(|e| {
                    format!("state {:?}: cannot read stdin: {e}", state_id.as_str())
                })?;
            } else {
                plan_json = std::fs::read_to_string(&path).map_err(|e| {
                    format!("state {:?}: cannot read {path}: {e}", state_id.as_str())
                })?;
            }
            Ok(PlanInput {
                state_id,
                plan_json,
            })
        })
        .collect()
}

pub(super) fn overview(
    inputs: BTreeMap<StateId, String>,
    output: &Path,
    mappings: &[crate::model::cross_state::Mapping],
    anonymous: bool,
    svg_prefix: Option<&str>,
) -> Result<(), String> {
    let inputs = read_inputs(inputs, output)?;
    let plans = plan::parse_inputs_with(inputs, |_, json| plan::parse(json))?;
    let resolved = semantic::cross_state::resolve(&plans, mappings);
    let image = super::state_overview::render(&plans, &resolved, anonymous);
    let image = super::svg_ids::apply(image, svg_prefix)?;
    if output == Path::new("-") {
        io::stdout().lock().write_all(image.as_bytes())
    } else {
        std::fs::write(output, image)
    }
    .map_err(|e| format!("cannot write state overview: {e}"))
}
