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
        if self.nodes[i].mode == EntityMode::Data {
            if super::drawing(&self.nodes[i]) == Some("Read") {
                if let Some(p) = self.resolve(
                    i,
                    "object_id",
                    "object_id",
                    |p, explicit| {
                        self.nodes[p].provider.source() == Some(AZUREAD)
                            && self.nodes[p].mode == EntityMode::Managed
                            && (tenant.is_some() && tenant == self.tenant(p)
                                || explicit && (tenant.is_none() || self.tenant(p).is_none()))
                            && (self.nodes[i].resource_type == "azuread_directory_object"
                                && matches!(
                                    self.nodes[p].resource_type.as_str(),
                                    "azuread_user"
                                        | "azuread_group"
                                        | "azuread_group_without_members"
                                        | "azuread_service_principal"
                                        | "azuread_application"
                                        | "azuread_application_registration"
                                        | "azuread_administrative_unit"
                                        | "azuread_directory_role"
                                )
                                || self.nodes[i].resource_type == self.nodes[p].resource_type
                                || self.nodes[i].resource_type == "azuread_group"
                                    && self.nodes[p].resource_type
                                        == "azuread_group_without_members")
                    },
                    uuid,
                ) {
                    facts.links.insert((i, p, EdgeKind::Association));
                }
            }
            return;
        }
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
        let schedule = matches!(
            self.nodes[i].resource_type.as_str(),
            "azuread_privileged_access_group_assignment_schedule"
                | "azuread_privileged_access_group_eligibility_schedule"
        );
        for (key, field, types) in [
            (
                "group_id",
                "object_id",
                &["azuread_group", "azuread_group_without_members"][..],
            ),
            ("principal_id", "object_id", &[][..]),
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
            (
                "role_id",
                "object_id",
                &["azuread_directory_role", "azuread_custom_directory_role"],
            ),
            ("member_object_id", "object_id", &[]),
            ("owner_object_id", "object_id", &[]),
            ("principal_object_id", "object_id", &[]),
            ("user_object_id", "object_id", &["azuread_user"]),
        ] {
            if key == "role_id"
                && self.nodes[i].resource_type != "azuread_directory_role_assignment"
            {
                continue;
            }
            if matches!(key, "group_id" | "principal_id")
                && !schedule
                && self.nodes[i].resource_type
                    != "azuread_directory_role_eligibility_schedule_request"
            {
                continue;
            }
            if let Some(p) = self.resolve(
                i,
                key,
                field,
                |p, explicit| {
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
        if self.nodes[i].resource_type == "azuread_app_role_assignment" {
            if let Some(role) = self.resolve(
                i,
                "app_role_id",
                "role_id",
                |p, explicit| {
                    let t = self.tenant(p);
                    self.nodes[p].provider.source() == Some(AZUREAD)
                        && self.nodes[p].mode == EntityMode::Managed
                        && self.nodes[p].resource_type == "azuread_application_app_role"
                        && (tenant.is_some() && tenant == t
                            || explicit && (tenant.is_none() || t.is_none()))
                },
                uuid,
            ) {
                let owner = text(self.snapshot(i, role), "application_id");
                let sp_id = text(snap, "resource_object_id");
                let service = sp_id.and_then(uuid).and_then(|id| {
                    let mut services = (0..self.nodes.len()).filter(|&p| {
                        directory_target(p)
                            && self.live(i, p)
                            && same_tenant(p)
                            && self.nodes[p].resource_type == "azuread_service_principal"
                            && text(self.snapshot(i, p), "object_id")
                                .and_then(uuid)
                                .as_ref()
                                == Some(&id)
                    });
                    let first = services.next()?;
                    services.next().is_none().then_some(first)
                });
                if owner.zip(service).is_some_and(|(owner, sp)| {
                    let application_client = text(self.snapshot(i, sp), "client_id").and_then(uuid);
                    application_client.is_some()
                        && (0..self.nodes.len()).any(|p| {
                            directory_target(p)
                                && self.live(i, p)
                                && same_tenant(p)
                                && matches!(
                                    self.nodes[p].resource_type.as_str(),
                                    "azuread_application" | "azuread_application_registration"
                                )
                                && text(self.snapshot(i, p), "id")
                                    .is_some_and(|id| id.eq_ignore_ascii_case(owner))
                                && text(self.snapshot(i, p), "client_id").and_then(uuid)
                                    == application_client
                        })
                }) {
                    facts.links.insert((i, role, EdgeKind::Association));
                }
            }
        }
        self.application(i, facts);
        for key in ["members", "owners"] {
            let dynamic = key == "members"
                && (snap
                    .0
                    .get("dynamic_membership")
                    .and_then(|v| v.as_array())
                    .is_some_and(|v| !v.is_empty())
                    || snap
                        .1
                        .iter()
                        .any(|m| sensitive_path(m, "dynamic_membership")));
            if !dynamic
                && self.nodes[i].action != crate::model::Action::Delete
                && ![snap.1[0], snap.1[2]]
                    .iter()
                    .any(|m| sensitive_path(m, key))
                && snap.1[1][key] == true
                && snap.0[key].is_null()
            {
                for r in self.references.iter().filter(|r| {
                    r.target == i
                        && r.attribute == key
                        && r.complete
                        && !r.sources.is_empty()
                        && r.source_attributes.iter().eq(["object_id"])
                }) {
                    for &p in &r.sources {
                        let (_, m) = self.snapshot(i, p);
                        if directory_target(p)
                            && principal(p)
                            && p != i
                            && self.live(i, p)
                            && same_tenant(p)
                            && ![m[0], m[2]].iter().any(|m| sensitive_path(m, "object_id"))
                        {
                            facts.links.insert((i, p, EdgeKind::Association));
                        }
                    }
                }
            }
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

    fn application(&self, i: usize, facts: &mut Facts) {
        let snap = self.snapshot(i, i);
        let ty = self.nodes[i].resource_type.as_str();
        let home = self.tenant(i);
        for (key, field, eligible, prefix) in [
            (
                "application_id",
                "id",
                &["azuread_application", "azuread_application_registration"][..],
                "/applications/",
            ),
            (
                "service_principal_id",
                "id",
                &["azuread_service_principal"],
                "/serviceprincipals/",
            ),
            (
                "resource_object_id",
                "object_id",
                &["azuread_service_principal"],
                "",
            ),
            (
                "resource_service_principal_object_id",
                "object_id",
                &["azuread_service_principal"],
                "",
            ),
            (
                "service_principal_object_id",
                "object_id",
                &["azuread_service_principal"],
                "",
            ),
            (
                "client_id",
                "client_id",
                &["azuread_application", "azuread_application_registration"],
                "",
            ),
        ] {
            if key == "client_id" && ty != "azuread_service_principal" {
                continue;
            }
            let tenant = if key == "client_id" && snap.0.get("application_tenant_id").is_some() {
                text(snap, "application_tenant_id").and_then(uuid)
            } else {
                home.clone()
            };
            let normalize = |s: &str| {
                if prefix.is_empty() {
                    uuid(s)
                } else {
                    s.to_ascii_lowercase().strip_prefix(prefix).and_then(uuid)
                }
            };
            let ordinary = self.resolve(
                i,
                key,
                field,
                |p, explicit| {
                    let other = self.tenant(p);
                    self.nodes[p].provider.source() == Some(AZUREAD)
                        && self.nodes[p].mode == EntityMode::Managed
                        && eligible.contains(&self.nodes[p].resource_type.as_str())
                        && (tenant.is_some() && tenant == other
                            || explicit && (tenant.is_none() || other.is_none()))
                },
                normalize,
            );
            let template = if matches!(key, "application_id" | "service_principal_id")
                && self.nodes[i].resource_type != "azuread_application_from_template"
            {
                self.resolve(
                    i,
                    key,
                    key,
                    |p, explicit| {
                        let other = self.tenant(p);
                        self.nodes[p].mode == EntityMode::Managed
                            && self.nodes[p].provider.source() == Some(AZUREAD)
                            && self.nodes[p].resource_type == "azuread_application_from_template"
                            && (tenant.is_some() && tenant == other
                                || explicit && (tenant.is_none() || other.is_none()))
                    },
                    normalize,
                )
            } else {
                None
            };
            if let Some(p) = ordinary.xor(template) {
                facts.links.insert((i, p, EdgeKind::Association));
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
