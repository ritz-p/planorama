use super::{Context, Facts, Snapshot, arm, directory::uuid, sensitive_path, text};
use crate::model::{Action, EdgeKind, EntityMode};
use crate::provider::kubernetes;

fn entry<'a>(snapshot: Snapshot<'a>, path: &str, key: &str) -> Option<&'a str> {
    if snapshot.1.iter().any(|mask| sensitive_path(mask, path)) {
        return None;
    }
    super::at_path(snapshot.0, path)?.get(key)?.as_str()
}

impl<'a, F: Fn(usize, bool) -> Snapshot<'a>> Context<'a, F> {
    fn azure_managed(&self, i: usize, ty: &str) -> bool {
        let n = &self.nodes[i];
        n.mode == EntityMode::Managed
            && n.provider.source() == Some(super::super::PROVIDER)
            && n.resource_type == ty
            && n.action != Action::Delete
            && n.deposed_key.is_none()
    }

    fn aks_for_account(&self, account: usize) -> Option<usize> {
        let config = self.nodes[account].provider_configuration.as_ref()?;
        let provider = &self.providers[&config.key];
        let host = &provider["expressions"]["host"];
        let mut matches = (0..self.nodes.len()).filter(|&i| {
            if !self.azure_managed(i, "azurerm_kubernetes_cluster") {
                return false;
            }
            let snap = self.snapshot(i, i);
            if let Some(url) = host["constant_value"].as_str() {
                return ["fqdn", "private_fqdn"]
                    .iter()
                    .filter_map(|key| text(snap, key))
                    .any(|dns| {
                        url.trim_end_matches('/')
                            .eq_ignore_ascii_case(&format!("https://{dns}"))
                    });
            }
            let Some(refs) = host["references"].as_array() else {
                return false;
            };
            let address = &self.nodes[i].address;
            let prefix = provider["module_address"]
                .as_str()
                .map(|m| format!("{m}."))
                .unwrap_or_default();
            let Some(address) = address.strip_prefix(&prefix) else {
                return false;
            };
            let hosts = [
                format!("{address}.kube_config.0.host"),
                format!("{address}.kube_config[0].host"),
            ];
            let is_host = |v: &serde_json::Value| hosts.iter().any(|host| v == host);
            let local = crate::model::address_parts(address)
                .last()
                .unwrap_or(address);
            let declaration = local
                .find('[')
                .map_or(address, |key| &address[..address.len() - local.len() + key]);
            refs.iter().any(is_host)
                && refs
                    .iter()
                    .all(|v| is_host(v) || v == address || v == declaration)
        });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }

    fn account_subject(&self, pod: usize, account: usize) -> Option<(usize, String, String)> {
        if !matches!(
            self.nodes[pod].resource_type.as_str(),
            "kubernetes_deployment" | "kubernetes_deployment_v1"
        ) || !matches!(
            self.nodes[account].resource_type.as_str(),
            "kubernetes_service_account"
                | "kubernetes_service_account_v1"
                | "kubernetes_default_service_account"
                | "kubernetes_default_service_account_v1"
        ) || entry(
            self.snapshot(pod, pod),
            "spec.0.template.0.metadata.0.labels",
            "azure.workload.identity/use",
        ) != Some("true")
        {
            return None;
        }
        let sa = self.snapshot(account, account);
        let client = uuid(entry(
            sa,
            "metadata.0.annotations",
            "azure.workload.identity/client-id",
        )?)?;
        let ns = text(sa, "metadata.0.namespace")?;
        let name = text(sa, "metadata.0.name")?;
        Some((
            self.aks_for_account(account)?,
            format!("system:serviceaccount:{ns}:{name}"),
            client,
        ))
    }

    pub(super) fn workload_identity(&self, kube: &kubernetes::Facts, facts: &mut Facts) {
        let accounts: std::collections::BTreeMap<_, _> = kube
            .associations()
            .filter_map(|(pod, account)| Some((account, self.account_subject(pod, account)?)))
            .collect();
        for i in (0..self.nodes.len())
            .filter(|&i| self.azure_managed(i, "azurerm_federated_identity_credential"))
        {
            let fic = self.snapshot(i, i);
            let parent_key = if fic.0.get("user_assigned_identity_id").is_some()
                || fic
                    .1
                    .iter()
                    .any(|m| sensitive_path(m, "user_assigned_identity_id"))
            {
                "user_assigned_identity_id"
            } else {
                "parent_id"
            };
            let parent = self.resolve(
                i,
                parent_key,
                "id",
                |p, _| self.azure_managed(p, "azurerm_user_assigned_identity"),
                arm,
            );
            if let Some(parent) = parent {
                facts.links.insert((parent, i, EdgeKind::Containment));
            }
            let Some(issuer) =
                text(fic, "issuer").filter(|s| s.starts_with("https://") && s.len() > 8)
            else {
                continue;
            };
            let mut issuers = (0..self.nodes.len()).filter(|&p| {
                self.azure_managed(p, "azurerm_kubernetes_cluster")
                    && text(self.snapshot(i, p), "oidc_issuer_url") == Some(issuer)
            });
            let Some(cluster) = issuers.next() else {
                continue;
            };
            let aks = self.snapshot(i, cluster);
            let enabled =
                |key: &str| aks.0[key] == true && !aks.1.iter().any(|m| sensitive_path(m, key));
            if issuers.next().is_some() || !enabled("oidc_issuer_enabled") {
                continue;
            }
            facts.links.insert((cluster, i, EdgeKind::Association));
            if !enabled("workload_identity_enabled")
                || fic.1.iter().any(|m| sensitive_path(m, "audience"))
                || !fic.0["audience"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v == "api://AzureADTokenExchange"))
            {
                continue;
            }
            let Some(client) = parent
                .and_then(|p| text(self.snapshot(i, p), "client_id"))
                .and_then(uuid)
            else {
                continue;
            };
            for (&account, (bound, subject, annotation)) in &accounts {
                if *bound == cluster
                    && annotation == &client
                    && text(fic, "subject") == Some(subject)
                {
                    facts.links.insert((account, i, EdgeKind::Association));
                }
            }
        }
        for (i, n) in self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.resource_type == "azurerm_role_assignment")
        {
            if n.provider.source() == Some(super::super::PROVIDER) && n.mode == EntityMode::Managed
            {
                if let Some(name) = text(self.snapshot(i, i), "role_definition_name") {
                    facts
                        .notes
                        .push((i, "role_definition_name", "Azure role", name.to_owned()));
                }
            }
        }
    }
}
