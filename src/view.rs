mod anonymize;
pub(crate) mod card;
mod filter;
pub(crate) mod geometry;
pub(crate) mod heading;
pub(crate) mod presentation;
pub(crate) mod purpose;
pub(crate) mod references;
pub(crate) mod routes;
pub(crate) mod scope;
pub(crate) mod service_label;
pub(crate) mod spatial;
pub(crate) mod text;
use crate::model::architecture::{Architecture, ArchitectureGraph, Graph};
pub use filter::{Options, Purpose};
use std::ops::Deref;

pub struct ViewGraph(ArchitectureGraph);
impl Deref for ViewGraph {
    type Target = Graph;
    fn deref(&self) -> &Graph {
        &self.0
    }
}

pub struct ViewArchitecture(Architecture);
impl ViewArchitecture {
    pub fn relationships(&self) -> &[crate::model::architecture::CrossStateEdge] {
        &self.0.relationships
    }
}
impl Deref for ViewArchitecture {
    type Target = Architecture;
    fn deref(&self) -> &Architecture {
        &self.0
    }
}

pub fn single(graph: &ArchitectureGraph, options: &Options) -> Result<ViewGraph, String> {
    let _timing = crate::timing::span(
        "selection_projection",
        &[("nodes", graph.nodes.len()), ("edges", graph.edges.len())],
    );
    let mut graph = filter::single(graph, options)?;
    if options.anonymize {
        anonymize::single(&mut graph.0)?;
    }
    Ok(ViewGraph(graph))
}
pub fn apply(architecture: &Architecture, options: &Options) -> Result<ViewArchitecture, String> {
    let _timing = crate::timing::span(
        "selection_projection",
        &[("states", architecture.states.len())],
    );
    let mut architecture = filter::apply(architecture, options)?;
    if options.anonymize {
        anonymize::named(&mut architecture)?;
    }
    Ok(ViewArchitecture(architecture))
}

#[cfg(test)]
#[path = "../tests/unit/view.rs"]
mod tests;
