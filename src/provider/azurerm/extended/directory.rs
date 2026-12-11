use super::{AZUREAD, Context, Facts, Snapshot, sensitive_path, text};
use crate::model::{EdgeKind, EntityMode};

pub(super) fn uuid(value: &str) -> Option<String> {
    super::super::subscription(value).map(|s| s["/subscriptions/".len()..].to_owned())
}

impl<'a, F: Fn(usize, bool) -> Snapshot<'a>> Context<'a, F> {
    pub(super) fn tenant(&self, p: usize) -> Option<String> {
        let key = &self.nodes[p].provider_configuration.as_ref()?.key;
        self.providers[key]["expressions"]["tenant_id"]["constant_value"]
            .as_str()
            .and_then(uuid)
    }

    pub(super) fn directory(&self, i: usize, facts: &mut Facts) {
        let tenant = self.tenant(i);
        let directory_target = |p: usize| {
            self.nodes[p].provider.source() == Some(AZUREAD)
                && self.nodes[p].mode == EntityMode::Managed
        };
        let same_tenant = |p| tenant.is_some() && tenant == self.tenant(p);
        let principal = |p: usize| {
            matches!(
                self.nodes[p].resource_type.as_str(),
                "azuread_user"
                    | "azuread_group"
                    | "azuread_group_without_members"
                    | "azuread_service_principal"
            )
        };
        let snap = self.snapshot(i, i);
        for (key, field, types) in [
            (
                "group_object_id",
                "object_id",
                &["azuread_group", "azuread_group_without_members"][..],
            ),
            (
                "role_object_id",
                "object_id",
                &["azuread_directory_role", "azuread_custom_directory_role"],
            ),
            (
                "administrative_unit_object_id",
                "object_id",
                &["azuread_administrative_unit"],
            ),
            ("member_object_id", "object_id", &[]),
            ("owner_object_id", "object_id", &[]),
            ("principal_object_id", "object_id", &[]),
            ("user_object_id", "object_id", &["azuread_user"]),
        ] {
            let explicit = text(snap, key).is_none();
            if let Some(p) = self.resolve(
                i,
                key,
                field,
                |p| {
                    directory_target(p)
                        && (same_tenant(p)
                            || explicit && (tenant.is_none() || self.tenant(p).is_none()))
                        && if types.is_empty() {
                            principal(p)
                        } else {
                            types.contains(&self.nodes[p].resource_type.as_str())
                        }
                },
                uuid,
            ) {
                facts.links.insert((i, p, EdgeKind::Association));
            }
        }
        for key in ["members", "owners"] {
            if snap.1.iter().any(|m| sensitive_path(m, key))
                || (key == "members"
                    && (snap
                        .0
                        .get("dynamic_membership")
                        .is_some_and(|v| v.as_array().is_some_and(|rows| !rows.is_empty()))
                        || snap
                            .1
                            .iter()
                            .any(|m| sensitive_path(m, "dynamic_membership"))))
            {
                continue;
            }
            for id in snap.0[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().and_then(uuid))
            {
                let mut targets = (0..self.nodes.len()).filter(|&p| {
                    p != i
                        && directory_target(p)
                        && principal(p)
                        && same_tenant(p)
                        && self.live(i, p)
                        && text(self.snapshot(i, p), "object_id")
                            .and_then(uuid)
                            .as_ref()
                            == Some(&id)
                });
                if let Some(p) = targets.next().filter(|_| targets.next().is_none()) {
                    facts.links.insert((i, p, EdgeKind::Association));
                }
            }
        }
    }

    pub(super) fn live(&self, i: usize, p: usize) -> bool {
        use crate::model::Action;
        if self.nodes[i].action == Action::Delete {
            self.nodes[p].action != Action::Create
        } else {
            self.nodes[p].action != Action::Delete
        }
    }
}
