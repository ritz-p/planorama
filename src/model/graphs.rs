use super::Graph;
use std::ops::Deref;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateOutput {
    pub name: String,
    pub action: Option<super::Action>,
    pub sources: Vec<String>,
    pub complete: bool,
    pub issues: std::collections::BTreeSet<super::DiagnosticReason>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttributeReference {
    pub durable_object_scripts: std::collections::BTreeSet<usize>,
    pub cloudflare_percentages: std::collections::BTreeMap<usize, String>,
    pub cloudflare_failure: Option<super::CloudflareFailure>,
    pub indexed_block_lengths: Vec<usize>,
    pub target: usize,
    pub attribute: String,
    pub has_references: bool,
    pub root_constant_null: bool,
    pub sources: Vec<usize>,
    pub complete: bool,
    pub instances_explicit: bool,
    pub collection_ids_complete: bool,
    pub boundary_identifier_conflict: bool,
    pub scalar_id_matches: bool,
    pub scalar_name_matches: bool,
    pub arn_values_match: bool,
    pub messaging_endpoint_verified: bool,
    pub monitoring_verified: bool,
    pub source_attributes: std::collections::BTreeSet<String>,
    pub source_attributes_by_instance:
        std::collections::BTreeMap<usize, std::collections::BTreeSet<String>>,
    pub service_reference_verified: bool,
    pub service_reference_region: Option<super::RegionScope>,
    pub service_reference_owner_account: Option<super::AwsAccountScope>,
    pub service_reference_shared: bool,
    pub direct_connect_proof: Option<DirectConnectProof>,
    pub peering_proof: Option<PeeringProof>,
    pub endpoint_network_context: Vec<usize>,
    pub ids_only: bool,
    pub issues: std::collections::BTreeSet<super::DiagnosticReason>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirectConnectProof {
    pub accounts: std::collections::BTreeMap<usize, super::AwsAccountScope>,
    pub same_accounts: Vec<(usize, usize)>,
    pub participants: std::collections::BTreeSet<usize>,
    pub connection_region: Option<super::RegionScope>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PeeringProof {
    pub peer_account: Option<super::AwsAccountScope>,
    pub helper_peer_account: Option<super::AwsAccountScope>,
    pub requester_options: bool,
    pub accepter_options: bool,
    pub requester_orientation: bool,
    pub accepter_orientation: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchitectureGraph(pub Graph);

impl Deref for ArchitectureGraph {
    type Target = Graph;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
