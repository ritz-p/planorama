#![cfg_attr(target_arch = "wasm32", allow(dead_code, unused_imports))]

#[path = "cli/architecture_json.rs"]
mod architecture_json;
#[cfg(test)]
#[path = "../tests/support/association_evidence.rs"]
mod association_evidence;
#[cfg(test)]
#[path = "../tests/benchmarks.rs"]
mod benchmarks;
mod classification;
#[cfg(not(target_arch = "wasm32"))]
mod cli;
#[cfg(test)]
#[path = "../tests/support/configured_service_links.rs"]
mod configured_service_links;
mod coverage;
mod html;
mod icons;
mod layout;
#[path = "cli/mermaid.rs"]
mod mermaid;
mod model;
mod plan;
mod provider;
#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "../tests/unit/reference_properties.rs"]
mod reference_properties;
mod semantic;
mod services;
mod svg;
#[cfg(not(target_arch = "wasm32"))]
mod timing;
#[cfg(target_arch = "wasm32")]
#[path = "timing_browser.rs"]
mod timing;
mod view;
mod work;

fn build_revision() -> Option<&'static str> {
    let revision = env!("PLANORAMA_REVISION");
    (!revision.is_empty()).then_some(revision)
}

#[cfg(test)]
#[path = "../tests/unit/artwork_free.rs"]
mod artwork_free;
mod diff;
pub use diff::compare_plans;
mod generation;
mod named_inputs;
mod overview;
pub use named_inputs::{NamedInput, RemoteStateMapping, generate_named, inspect_named_inputs};
pub use view::Purpose;
mod input_summary;
mod module_inventory;
mod resource_inventory;
pub use generation::{Error, Generated, Generator, Options, OutputFormat, generate};
pub use icons::IconMode;
pub use input_summary::{
    ActionCounts, InputSummary, InspectionError, NamedInputSummary, NamedSummaryEntry,
    ObjectCounts, ProviderEvidence, ProviderSummary, inspect_input_summary,
    inspect_named_input_summaries,
};
pub use module_inventory::{ModuleInventoryEntry, inspect_modules};
pub use resource_inventory::{
    InputInventory, ResourceInventoryEntry, inspect_input, inspect_resources,
};
pub use svg::AddressFormat;

#[cfg(not(target_arch = "wasm32"))]
pub fn run_cli() -> Result<(), String> {
    cli::run().map(|_| ())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run_cli_with_status() -> Result<u8, String> {
    cli::run()
}

#[cfg(target_arch = "wasm32")]
mod wasm;
