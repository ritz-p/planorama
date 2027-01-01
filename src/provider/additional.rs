use crate::model::{AttributeReference, EntityMode, ProviderIdentity, TerraformPlan};

pub(crate) mod containment;
mod infrastructure;
mod platforms;

struct Provider {
    source: &'static str,
    service: &'static str,
    types: &'static [&'static str],
    roles: &'static [(&'static str, &'static str, &'static str, &'static str)],
}

fn registered(source: &str) -> Option<&'static Provider> {
    let canonical = match source {
        "registry.terraform.io/hashicorp/vsphere" => "registry.terraform.io/vmware/vsphere",
        other => other,
    };
    platforms::PROVIDERS
        .iter()
        .chain(infrastructure::PROVIDERS)
        .find(|entry| entry.source == canonical)
}

pub(crate) fn reference_role(plan: &TerraformPlan, r: &AttributeReference) -> Option<&'static str> {
    let consumer = &plan.nodes[r.target];
    if consumer.mode != EntityMode::Managed
        || !r.complete
        || !r.issues.is_empty()
        || r.sources.is_empty()
    {
        return None;
    }
    let source = consumer.provider.source()?;
    if r.sources.iter().all(|&i| {
        let target = &plan.nodes[i];
        let Some(other) = target.provider.source() else {
            return false;
        };
        let added = |node: &crate::model::TerraformEntity| {
            service(&node.provider, node.mode, &node.resource_type).is_some()
        };
        let known = |node: &crate::model::TerraformEntity| {
            added(node)
                || node.provider.is_cloudflare()
                || node.provider.is_aws()
                || matches!(
                    node.provider.source(),
                    Some(
                        "registry.terraform.io/hashicorp/google"
                            | "registry.terraform.io/hashicorp/google-beta"
                            | "registry.terraform.io/hashicorp/azurerm"
                    )
                )
        };
        source != other
            && target.mode == EntityMode::Managed
            && ((added(target) && known(consumer)) || (added(consumer) && known(target)))
    }) {
        return Some("Cross-provider ref");
    }
    let provider = registered(source)?;
    provider
        .roles
        .iter()
        .find_map(|&(ty, attribute, expected, role)| {
            if ty != consumer.resource_type || attribute != r.attribute {
                return None;
            }
            let (mode, expected) = match expected.strip_prefix("data.") {
                Some(ty) => (EntityMode::Data, ty),
                None => (EntityMode::Managed, expected),
            };
            r.sources
                .iter()
                .all(|&index| {
                    let target = &plan.nodes[index];
                    target.mode == mode
                        && target.provider == consumer.provider
                        && target.resource_type == expected
                })
                .then_some(role)
        })
}

pub(crate) fn service(
    provider: &ProviderIdentity,
    mode: EntityMode,
    ty: &str,
) -> Option<&'static str> {
    if mode != EntityMode::Managed {
        return None;
    }
    let source = provider.source()?;
    if let Some(entry) = registered(source) {
        return entry
            .types
            .binary_search(&ty)
            .is_ok()
            .then_some(entry.service);
    }
    match source {
        "registry.terraform.io/hashicorp/helm" => match ty {
            "helm_release" => Some("Helm"),
            _ => None,
        },
        "registry.terraform.io/sacloud/sakura" => include_str!("additional/sakura-v3.txt")
            .lines()
            .any(|name| name == ty)
            .then_some("Sakura Cloud"),
        "registry.terraform.io/sacloud/sakuracloud" => include_str!("additional/sakura-v2.txt")
            .lines()
            .any(|name| name == ty)
            .then_some("Sakura Cloud"),
        "registry.terraform.io/okta/okta" => match ty {
            "okta_group" | "okta_user" | "okta_app_oauth" | "okta_auth_server" => Some("Okta"),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/additional.rs"]
mod tests;
