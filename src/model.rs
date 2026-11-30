#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Unchanged,
    Create,
    Update,
    Delete,
    Replace,
    Read,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub member_owner: Option<PresentationOwner>,
    pub service_name: Option<&'static str>,
    pub routes: RoutePresentation,
    pub placement: Placement,
    pub references: Vec<ResourceReference>,
    pub entity: ArchitectureEntity,
    pub address: String,
    pub deposed_key: Option<String>,
    pub previous_address: Option<String>,
    pub metadata: ChangeMetadata,
    pub resource_type: String,
    pub provider: ProviderIdentity,
    pub provider_configuration: Option<ProviderConfiguration>,
    pub module: String,
    pub action: Action,
    pub mode: EntityMode,
    pub role: ResourceRole,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresentationOwner {
    pub target: TerraformEntityId,
    pub attribute: &'static str,
    pub label: &'static str,
    pub section: &'static str,
}

impl Node {
    pub(crate) fn presentation_scope_matches(&self, owner: &Node) -> bool {
        if self.provider.source() == Some(crate::provider::kubernetes::PROVIDER) {
            return self.provider == owner.provider
                && self.provider_configuration.is_some()
                && self.provider_configuration == owner.provider_configuration;
        }
        self.provider.source() == owner.provider.source()
            && self.entity.scope == owner.entity.scope
            && self.entity.scope.as_ref().is_some_and(|scope| {
                (scope.region.is_some() || scope.global)
                    && (scope.account.is_some()
                        || owner
                            .provider_configuration
                            .as_ref()
                            .is_some_and(|configuration| {
                                !configuration.account_conflict
                                    && self.provider_configuration.as_ref() == Some(configuration)
                            }))
            })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoutePresentation {
    pub inline: bool,
    pub owner: Option<TerraformEntityId>,
    pub entries: Vec<RouteEntry>,
    pub reserved_height: usize,
    pub reserved_width: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct RouteEntry {
    pub destination: Option<String>,
    pub target: Option<TerraformEntityId>,
    pub target_kind: Option<String>,
    pub target_attribute: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Placement {
    Spatial,
    Logical,
    #[default]
    Unresolved,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ResourceReference {
    pub preserve_spatial: bool,
    pub kind: ReferenceKind,
    pub show_spatial: bool,
    pub label: &'static str,
    pub attribute: String,
    pub targets: Vec<ReferenceTarget>,
    pub complete: bool,
    pub dependency: bool,
    pub issues: std::collections::BTreeSet<DiagnosticReason>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReferenceKind {
    DeploymentScope,
    DeploymentMember,
    Information,
    ConfiguredScope(String),
    PolicyAttachment,
    Configured,
    Membership,
    OrganizationParent,
    OrganizationRoot(usize),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReferenceTarget {
    pub account_scope: Option<AwsAccountScope>,
    pub state: Option<StateId>,
    pub id: TerraformEntityId,
    pub placement: Placement,
    pub configured_percentage: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityMode {
    Managed,
    Data,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResourceRole {
    Container,
    Node,
    Connector,
    Association,
    Identity,
    Policy,
    Controller,
    #[default]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Graph {
    pub coverage: crate::coverage::Coverage,
    pub relationships: Vec<ArchitectureRelationship>,
    pub components: Vec<SyntheticComponent>,
    pub checks: Vec<CheckResult>,
    pub status: PlanStatus,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlanStatus {
    pub applyable: Option<bool>,
    pub complete: Option<bool>,
    pub errored: Option<bool>,
}

mod address;
pub(crate) mod architecture;
pub(crate) mod modules;
pub use architecture::{ArchitectureEntity, ArchitectureId, TerraformEntityId};
mod checks;
mod components;
pub(crate) use address::{ResourceAddress, address_parts, module_of};
pub use checks::{CheckInstance, CheckResult};
pub use components::{ComponentLabelReference, SyntheticComponent};
pub mod cross_state;
mod diagnostics;
mod graphs;
mod relationships;
pub use relationships::{
    ArchitectureRelationship, RelationshipEvidence, RelationshipProvenance, ResourceDeployment,
};
mod operations;
mod provider;
mod states;
mod terraform;
pub(crate) use diagnostics::Resolution;
pub use diagnostics::{CloudflareFailure, Diagnostic, DiagnosticReason};
pub use graphs::{
    ArchitectureGraph, AttributeReference, DirectConnectProof, PeeringProof, StateOutput,
};
pub use operations::{
    AttributePathStep, ChangeMetadata, ChangedPaths, DriftRecord, ImportMetadata,
    RelevantAttribute, StateRemoval,
};
pub use provider::{AwsAccountScope, ProviderConfiguration, ProviderIdentity, RegionScope};
pub use states::{MultiPlan, PlanInput, StateId};
pub use terraform::{
    ConfiguredValueMatch, TerraformEntity, TerraformPlan, TerraformReference, WafScope,
};

#[allow(
    dead_code,
    reason = "Semantic transformations will introduce non-dependency edge kinds"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EdgeKind {
    Dependency,
    Subscription,
    EventSource,
    EventTarget,
    Association,
    Connection,
    Containment,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub kind: EdgeKind,
    pub change: Option<EdgeChange>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct EdgeChange {
    pub directionality: Directionality,
    pub address: String,
    pub previous_address: Option<String>,
    pub metadata: ChangeMetadata,
    pub action: Action,
}

impl Edge {
    pub fn directionality(&self) -> Directionality {
        if self.kind == EdgeKind::Association {
            self.change
                .as_ref()
                .map_or(Directionality::Undirected, |c| c.directionality)
        } else if self.kind == EdgeKind::Connection {
            Directionality::Undirected
        } else {
            Directionality::Directed
        }
    }
    pub fn endpoints(&self) -> (usize, usize) {
        (self.from, self.to)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Directionality {
    Directed,
    Undirected,
}

impl Directionality {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Directed => "directed",
            Self::Undirected => "undirected",
        }
    }
}

impl From<(usize, usize)> for Edge {
    fn from((from, to): (usize, usize)) -> Self {
        Self {
            from,
            to,
            kind: EdgeKind::Dependency,
            change: None,
        }
    }
}
