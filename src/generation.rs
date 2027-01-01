use crate::generation::budget::{Failure, Limit};
use crate::{html, layout::Layout, plan, semantic, svg, view};
pub(crate) mod budget;
pub(crate) mod memory;
pub(crate) mod progress;

#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutputFormat {
    #[default]
    Svg,
    Html,
    Mermaid,
}

#[derive(serde::Deserialize)]
#[serde(from = "InputOptions")]
pub struct Options {
    pub anonymize: bool,
    pub cloudflare_groups: bool,
    pub cloudflare_value_matches: bool,
    pub cloudflare_accounts: Vec<String>,
    pub cloudflare_zones: Vec<String>,
    pub memory_budget_mib: Option<u32>,
    pub spatial_types: Vec<String>,
    pub format: OutputFormat,
    pub address_format: svg::AddressFormat,
    pub icon_mode: crate::icons::IconMode,
    pub hide_relationship_legend: bool,
    pub omit_relationship_legend: bool,
    pub html_diagnostics: bool,
    pub html_semantic_diagnostics: bool,
    pub view: view::Purpose,
    pub context_depth: Option<usize>,
    pub changed_only: bool,
    pub focus: Option<String>,
    pub focus_depth: Option<usize>,
    pub modules: Vec<String>,
    pub remote_state_mappings: Vec<crate::RemoteStateMapping>,
}

#[derive(Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct InputOptions {
    anonymize: bool,
    cloudflare_groups: bool,
    cloudflare_value_matches: bool,
    cloudflare_accounts: Vec<String>,
    cloudflare_zones: Vec<String>,
    #[serde(deserialize_with = "memory::deserialize")]
    memory_budget_mib: Option<u32>,
    spatial_types: Vec<String>,
    format: OutputFormat,
    address_format: svg::AddressFormat,
    icon_mode: crate::icons::IconMode,
    #[serde(deserialize_with = "explicit_bool")]
    hide_relationship_legend: Option<bool>,
    #[serde(deserialize_with = "explicit_bool")]
    omit_relationship_legend: Option<bool>,
    html_diagnostics: bool,
    html_semantic_diagnostics: bool,
    view: view::Purpose,
    context_depth: Option<usize>,
    changed_only: bool,
    focus: Option<String>,
    focus_depth: Option<usize>,
    modules: Vec<String>,
    remote_state_mappings: Vec<crate::RemoteStateMapping>,
}

fn explicit_bool<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    serde::Deserialize::deserialize(d).map(Some)
}

impl From<InputOptions> for Options {
    fn from(input: InputOptions) -> Self {
        Self {
            anonymize: input.anonymize,
            cloudflare_groups: input.cloudflare_groups,
            cloudflare_value_matches: input.cloudflare_value_matches,
            cloudflare_accounts: input.cloudflare_accounts,
            cloudflare_zones: input.cloudflare_zones,
            memory_budget_mib: input.memory_budget_mib,
            spatial_types: input.spatial_types,
            format: input.format,
            address_format: input.address_format,
            icon_mode: input.icon_mode,
            hide_relationship_legend: input.hide_relationship_legend.unwrap_or(false),
            omit_relationship_legend: input
                .omit_relationship_legend
                .unwrap_or(input.hide_relationship_legend.is_none()),
            html_diagnostics: input.html_diagnostics,
            html_semantic_diagnostics: input.html_semantic_diagnostics,
            view: input.view,
            context_depth: input.context_depth,
            changed_only: input.changed_only,
            focus: input.focus,
            focus_depth: input.focus_depth,
            modules: input.modules,
            remote_state_mappings: input.remote_state_mappings,
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        InputOptions::default().into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Error {
    InputTooLarge,
    InvalidJson,
    UnsupportedInput,
    InvalidOptions,
    InvalidStateName,
    DuplicateStateName,
    EmptyInputs,
    InvalidRemoteStateMapping,
    UnknownRemoteStateMapping,
    AmbiguousRemoteStateMapping,
    SelectionFailed,
    GenerationFailed,
    GenerationClosed,
    ResourceLimit,
    MemoryLimit,
    MemoryBudgetMismatch,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::InputTooLarge => "Input exceeds the 32 MiB limit.",
            Self::InvalidJson => "Input is not valid plan JSON.",
            Self::UnsupportedInput => "Expected one terraform show -json saved plan (format 1.x).",
            Self::InvalidOptions => "Unsupported or invalid generation options.",
            Self::InvalidStateName => "State names must contain 1–64 ASCII letters, digits, '.', '_' or '-'.",
            Self::DuplicateStateName => "Each input must have a unique state name.",
            Self::EmptyInputs => "Select at least one named input (at most 64).",
            Self::InvalidRemoteStateMapping => "Expected an exact, unique Terraform remote-state data source in the consumer state.",
            Self::UnknownRemoteStateMapping => "Both mapped states must be loaded named inputs.",
            Self::AmbiguousRemoteStateMapping => "A remote-state data source cannot map to different producer states.",
            Self::SelectionFailed => "The requested selection could not be resolved.",
            Self::GenerationFailed => "Diagram generation failed.",
            Self::GenerationClosed => "Generation has completed or was cancelled.",
            Self::ResourceLimit => "The browser generation budget was exceeded. Reduce the input or select fewer modules or a narrower focus.",
            Self::MemoryLimit => "The generation memory budget was exceeded. Retry in a new Worker with a larger memory budget or smaller input.",
            Self::MemoryBudgetMismatch => "The generation memory budget must match initialization. Use a new Worker to change it.",
        })
    }
}

impl std::error::Error for Error {}

#[derive(serde::Serialize)]
pub struct Generated {
    pub content: String,
    pub diagnostics: Vec<String>,
}

pub const MAX_INPUT_BYTES: usize = 32 * 1024 * 1024;
pub(crate) const MAX_BROWSER_NODES: usize = 256;
pub(crate) const MAX_BROWSER_EDGES: usize = 1024;
pub const MAX_BROWSER_INPUT_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_BROWSER_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
pub(crate) const MAX_BROWSER_OPTIONS_BYTES: usize = 64 * 1024;

pub fn generate(json: &str, options: &Options) -> Result<Generated, Error> {
    generate_detailed(json, options).map_err(Failure::code)
}

pub(crate) fn generate_detailed(json: &str, options: &Options) -> Result<Generated, Failure> {
    if options.memory_budget_mib.is_some() {
        return Err(Error::InvalidOptions.into());
    }
    crate::work::complete(generate_step(json, options))
}

pub(crate) fn selection(options: &Options) -> Result<view::Options, Error> {
    if matches!(options.format, OutputFormat::Mermaid) && options.view == view::Purpose::Overview {
        return Err(Error::InvalidOptions);
    }
    if (options.html_diagnostics || options.html_semantic_diagnostics)
        && (!matches!(options.format, OutputFormat::Html)
            || options.view == view::Purpose::Overview)
    {
        return Err(Error::InvalidOptions);
    }
    let filter = view::Options {
        anonymize: options.anonymize,
        cloudflare_value_matches: options.cloudflare_value_matches,
        cloudflare_accounts: options.cloudflare_accounts.clone(),
        cloudflare_zones: options.cloudflare_zones.clone(),
        spatial_types: options.spatial_types.clone(),
        view: options.view,
        changed_only: options.changed_only || options.view == view::Purpose::Changes,
        context_depth: options
            .context_depth
            .or((options.view == view::Purpose::Changes).then_some(1)),
        focus: options.focus.clone(),
        depth: options.focus_depth,
        modules: options.modules.clone(),
        icon_mode: options.icon_mode,
        html_semantic_diagnostics: options.html_semantic_diagnostics,
        ..Default::default()
    };
    filter.validate().map_err(|_| Error::InvalidOptions)?;
    Ok(filter)
}

async fn generate_step(json: &str, options: &Options) -> Result<Generated, Failure> {
    validate_option_sizes(options).map_err(|error| Limit::Options.classify(error))?;
    if !options.remote_state_mappings.is_empty() {
        return Err(Error::InvalidOptions.into());
    }
    let filter = selection(options)?;
    progress::report("parsing");
    if json.len() > MAX_INPUT_BYTES {
        return Err(Error::InputTooLarge.into());
    }
    crate::work::checkpoint().await;
    if crate::work::limited() {
        budget::validate(json).map_err(|error| Limit::Structure.classify(error))?;
        crate::work::checkpoint().await;
    }
    let raw = parse_input_with_value_matches(json, options.cloudflare_value_matches)?;
    Limit::Nodes.check(raw.nodes.len(), MAX_BROWSER_NODES).await;
    Limit::Edges.check(raw.edges.len(), MAX_BROWSER_EDGES).await;
    crate::work::checkpoint().await;
    progress::report("selection");
    let diagnostics = semantic::diagnostics::collect(&raw)
        .into_iter()
        .map(|diagnostic| diagnostic.reason.description().to_owned())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    let graph = project(&raw, &filter).map_err(|_| Error::SelectionFailed)?;
    drop(raw);
    crate::work::checkpoint().await;
    Limit::Nodes
        .check(graph.nodes.len(), MAX_BROWSER_NODES)
        .await;
    Limit::Edges
        .check(graph.edges.len(), MAX_BROWSER_EDGES)
        .await;
    if matches!(options.format, OutputFormat::Mermaid) {
        progress::report("output");
        let content = crate::architecture_json::export([(None, &*graph)], &[], true)
            .map_err(|_| Error::GenerationFailed)?;
        Limit::Output
            .check(content.len(), MAX_BROWSER_OUTPUT_BYTES)
            .await;
        return Ok(Generated {
            content,
            diagnostics,
        });
    }
    if filter.view == view::Purpose::Overview {
        progress::report("output");
        let content = crate::overview::render(
            [("Default state", &*graph)],
            0,
            matches!(options.format, OutputFormat::Html),
        );
        Limit::Output
            .check(content.len(), crate::generation::MAX_BROWSER_OUTPUT_BYTES)
            .await;
        return Ok(Generated {
            content,
            diagnostics,
        });
    }
    progress::report("placement");
    let layout = Layout::new_step(&graph).await;
    crate::work::checkpoint().await;
    progress::report("output");
    let mut report = serde_json::Value::Null;
    let content = render(
        &graph,
        &layout,
        matches!(options.format, OutputFormat::Html),
        svg::Options {
            address_format: options.address_format,
            hide_relationship_legend: options.hide_relationship_legend,
            omit_relationship_legend: options.omit_relationship_legend,
            cloudflare_groups: options.cloudflare_groups,
        },
        options.html_diagnostics.then_some(&mut report),
        options.html_diagnostics,
    );
    let content = html::generation::attach(
        content,
        &filter,
        svg::Options {
            address_format: options.address_format,
            hide_relationship_legend: options.hide_relationship_legend,
            omit_relationship_legend: options.omit_relationship_legend,
            cloudflare_groups: options.cloudflare_groups,
        },
        options.html_diagnostics,
        vec![],
        vec![],
    );
    Limit::Output
        .check(content.len(), MAX_BROWSER_OUTPUT_BYTES)
        .await;
    Ok(Generated {
        content,
        diagnostics,
    })
}

type GenerationFuture =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<Generated, Failure>>>>;

pub struct Generator {
    future: Option<GenerationFuture>,
    stage: std::rc::Rc<std::cell::Cell<&'static str>>,
    search_remaining: usize,
}

impl Generator {
    pub fn new(json: String, options: Options) -> Result<Self, Error> {
        Self::new_detailed(json, options).map_err(Failure::code)
    }

    pub(crate) fn new_detailed(json: String, options: Options) -> Result<Self, Failure> {
        Self::validate_options(&options).map_err(|error| Limit::Options.classify(error))?;
        if !options.remote_state_mappings.is_empty() {
            return Err(Error::InvalidOptions.into());
        }
        if json.len() > MAX_BROWSER_INPUT_BYTES {
            return Err(Failure::Limit(Limit::Input));
        }
        Ok(Self::from_future(Box::pin(async move {
            generate_step(&json, &options).await
        })))
    }

    pub fn new_named(inputs: Vec<crate::NamedInput>, options: Options) -> Result<Self, Error> {
        Self::new_named_detailed(inputs, options).map_err(Failure::code)
    }

    pub(crate) fn new_named_detailed(
        inputs: Vec<crate::NamedInput>,
        options: Options,
    ) -> Result<Self, Failure> {
        Self::validate_options(&options).map_err(|error| Limit::Options.classify(error))?;
        crate::named_inputs::validate(&inputs, MAX_BROWSER_INPUT_BYTES, Error::ResourceLimit)
            .map_err(|error| Limit::Input.classify(error))?;
        Ok(Self::from_future(Box::pin(async move {
            crate::named_inputs::generate_step(&inputs, &options).await
        })))
    }

    fn validate_options(options: &Options) -> Result<(), Error> {
        #[cfg(target_arch = "wasm32")]
        memory::check_options(options.memory_budget_mib)?;
        #[cfg(not(target_arch = "wasm32"))]
        if options.memory_budget_mib.is_some() {
            return Err(Error::InvalidOptions);
        }
        validate_option_sizes(options)
    }

    fn from_future(future: GenerationFuture) -> Self {
        Self {
            future: Some(future),
            stage: std::rc::Rc::new(std::cell::Cell::new("parsing")),
            search_remaining: 64 * 1024 * 1024,
        }
    }

    pub fn stage(&self) -> &'static str {
        self.stage.get()
    }

    pub fn step(&mut self, units: usize) -> Result<Option<Generated>, Error> {
        self.step_with_progress(units, |_| {})
    }

    pub fn step_with_progress(
        &mut self,
        units: usize,
        observer: impl Fn(&'static str) + 'static,
    ) -> Result<Option<Generated>, Error> {
        self.step_detailed(units, observer).map_err(Failure::code)
    }

    pub(crate) fn step_detailed(
        &mut self,
        units: usize,
        observer: impl Fn(&'static str) + 'static,
    ) -> Result<Option<Generated>, Failure> {
        if units == 0 || units > 4096 {
            return Err(Error::InvalidOptions.into());
        }
        let future = self.future.as_mut().ok_or(Error::GenerationClosed)?;
        let stage = self.stage.clone();
        let result = progress::observe(
            std::rc::Rc::new(move |value| {
                stage.set(value);
                observer(value);
            }),
            || {
                crate::work::with_search_budget(&mut self.search_remaining, || {
                    crate::work::step(future.as_mut(), units, true)
                })
            },
        );
        match result {
            Ok(std::task::Poll::Pending) => Ok(None),
            Ok(std::task::Poll::Ready(result)) => {
                self.future = None;
                result.map(Some)
            }
            Err(error) => {
                self.future = None;
                Err(error)
            }
        }
    }

    pub fn cancel(&mut self) {
        self.future = None;
    }
}

pub(crate) fn validate_option_sizes(options: &Options) -> Result<(), Error> {
    if options.anonymize && (options.html_diagnostics || options.html_semantic_diagnostics) {
        return Err(Error::InvalidOptions);
    }
    if options.cloudflare_accounts.len() > 256
        || options.cloudflare_zones.len() > 256
        || options.modules.len() > 256
        || options.spatial_types.len() > 256
        || options.remote_state_mappings.len() > 256
    {
        return Err(Error::ResourceLimit);
    }
    let mut remaining = MAX_BROWSER_OPTIONS_BYTES;
    for value in options
        .modules
        .iter()
        .chain(&options.spatial_types)
        .chain(&options.cloudflare_accounts)
        .chain(&options.cloudflare_zones)
        .chain(options.focus.iter())
        .chain(
            options
                .remote_state_mappings
                .iter()
                .flat_map(|mapping| [&mapping.consumer, &mapping.remote, &mapping.producer]),
        )
    {
        remaining = remaining
            .checked_sub(value.len())
            .ok_or(Error::ResourceLimit)?;
    }
    for mapping in &options.remote_state_mappings {
        mapping.validate()?;
    }
    Ok(())
}

pub(crate) fn parse_input(json: &str) -> Result<crate::model::TerraformPlan, Error> {
    parse_input_with_value_matches(json, false)
}

pub(crate) fn parse_input_with_value_matches(
    json: &str,
    recover: bool,
) -> Result<crate::model::TerraformPlan, Error> {
    if json.len() > MAX_INPUT_BYTES {
        return Err(Error::InputTooLarge);
    }
    plan::parse_with_value_matches(json, recover).map_err(|error| {
        if error.starts_with("invalid JSON:") {
            Error::InvalidJson
        } else {
            Error::UnsupportedInput
        }
    })
}

pub(crate) fn project(
    raw: &crate::model::TerraformPlan,
    filter: &view::Options,
) -> Result<view::ViewGraph, String> {
    view::single(&semantic::transform(raw), filter)
}

pub(crate) fn render(
    graph: &view::ViewGraph,
    layout: &Layout<'_>,
    html_output: bool,
    options: svg::Options,
    report: Option<&mut serde_json::Value>,
    html_diagnostics: bool,
) -> String {
    let _timing = crate::timing::span("composition_serialization", &[]);
    match (html_output, report) {
        (true, Some(report)) => {
            html::render_report(graph, layout, options, report, html_diagnostics)
        }
        (false, Some(report)) => {
            svg::render_report(graph, layout, options, svg::Content::Standard, Some(report))
        }
        (true, None) => html::render(graph, layout, options),
        (false, None) => svg::render_with_format(graph, layout, options),
    }
}

#[cfg(test)]
#[path = "../tests/unit/generation.rs"]
mod tests;
