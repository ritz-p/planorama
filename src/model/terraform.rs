use super::{Action, ChangeMetadata, EntityMode, ProviderConfiguration, ProviderIdentity};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WafScope {
    Regional,
    CloudFront,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerraformEntity {
    pub pool_origins: Vec<super::architecture::PoolOrigin>,
    pub configurable_search_namespace: bool,
    pub cloudflare_scope: Option<super::architecture::CloudflareScope>,
    pub configured_scopes: Vec<(&'static str, &'static str, String)>,
    pub encryption: Option<&'static str>,
    pub represented_account: Option<super::AwsAccountScope>,
    pub organization_policy_type: Option<&'static str>,
    pub organization_roots: Vec<usize>,
    pub waf_scope: Option<WafScope>,
    pub route_entries: Vec<super::RouteEntry>,
    pub address: String,
    pub deposed_key: Option<String>,
    pub previous_address: Option<String>,
    pub metadata: ChangeMetadata,
    pub resource_type: String,
    pub provider: ProviderIdentity,
    pub provider_configuration: Option<ProviderConfiguration>,
    pub has_region_override: bool,
    pub region_override: Option<super::RegionScope>,
    pub module: String,
    pub action: Action,
    pub mode: EntityMode,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TerraformReference {
    pub from: usize,
    pub to: usize,
}

impl From<(usize, usize)> for TerraformReference {
    fn from((from, to): (usize, usize)) -> Self {
        Self { from, to }
    }
}

impl TerraformReference {
    pub fn endpoints(&self) -> (usize, usize) {
        (self.from, self.to)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerraformPlan {
    pub(crate) state_issues: Option<Vec<crate::plan::state::DependencyIssue>>,
    pub(crate) google: crate::provider::google::Facts,
    pub(crate) kubernetes: crate::provider::kubernetes::Facts,
    pub(crate) azurerm: crate::provider::azurerm::Facts,
    pub configured_value_matches: Vec<ConfiguredValueMatch>,
    pub modules: super::modules::Inventory,
    pub nodes: Vec<TerraformEntity>,
    pub edges: Vec<TerraformReference>,
    pub checks: Vec<super::CheckResult>,
    pub status: super::PlanStatus,
    pub remote_references: Vec<super::cross_state::RemoteReference>,
    pub outputs: Vec<super::StateOutput>,
    pub attributes: Vec<super::AttributeReference>,
    pub graph_references: Vec<super::AttributeReference>,
    pub drift: Vec<super::DriftRecord>,
    pub relevant_attributes: Vec<super::RelevantAttribute>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfiguredValueMatch {
    pub consumer: usize,
    pub source: usize,
    pub attribute: &'static str,
}

#[cfg(test)]
#[path = "../../tests/unit/model/terraform.rs"]
mod tests;
