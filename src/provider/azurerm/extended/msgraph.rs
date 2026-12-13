use super::{AZUREAD, Context, Facts, MSGRAPH, Snapshot, directory::uuid, sensitive_path, text};
use crate::model::{Action, EntityMode};
use std::collections::BTreeSet;

fn collection(snapshot: Snapshot<'_>) -> Option<&str> {
    let url = text(snapshot, "url")?;
    let name = url.strip_prefix('/').unwrap_or(url);
    (!name.is_empty()
        && name.len() <= 80
        && name.bytes().all(|c| c.is_ascii_alphanumeric())
        && name.as_bytes()[0].is_ascii_alphabetic())
    .then_some(name)
}

impl<'a, F: Fn(usize, bool) -> Snapshot<'a>> Context<'a, F> {
    pub(super) fn graph_object(&self, i: usize, facts: &mut Facts) {
        if self.nodes[i].resource_type != "msgraph_resource" {
            return;
        }
        let Some(name) = collection(self.snapshot(i, i)) else {
            return;
        };
        let label = match (self.nodes[i].mode, name) {
            (EntityMode::Managed, "groups") => "Entra group",
            (EntityMode::Managed, "applications") => "Entra application",
            _ => name,
        };
        facts
            .notes
            .push((i, "url", "Graph collection", label.to_owned()));
    }

    fn read_candidate(&self, i: usize, p: usize) -> Option<&'static str> {
        let read = self.nodes[i].resource_type.as_str();
        let node = &self.nodes[p];
        if node.mode != EntityMode::Managed || !self.live(i, p) {
            return None;
        }
        let ty = node.resource_type.as_str();
        match node.provider.source()? {
            AZUREAD => {
                let eligible = read == ty
                    || read == "azuread_group" && ty == "azuread_group_without_members"
                    || read == "azuread_application" && ty == "azuread_application_registration"
                    || read == "azuread_directory_object"
                        && matches!(
                            ty,
                            "azuread_user"
                                | "azuread_group"
                                | "azuread_group_without_members"
                                | "azuread_service_principal"
                                | "azuread_application"
                                | "azuread_application_registration"
                                | "azuread_administrative_unit"
                                | "azuread_directory_role"
                        );
                eligible.then_some("object_id")
            }
            MSGRAPH if ty == "msgraph_resource" => match (read, collection(self.snapshot(i, p))?) {
                ("azuread_group", "groups") | ("azuread_application", "applications") => Some("id"),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn directory_read(&self, i: usize) -> Option<usize> {
        let snap = self.snapshot(i, i);
        let key = "object_id";
        if [snap.1[0], snap.1[2]]
            .iter()
            .any(|m| sensitive_path(m, key))
        {
            return None;
        }
        let tenant = self.tenant(i);
        let raw = text(snap, key);
        let expected = raw.and_then(uuid);
        if raw.is_some() && expected.is_none() {
            return None;
        }
        let mut refs = self
            .references
            .iter()
            .filter(|r| r.target == i && r.attribute == key)
            .peekable();
        if self.nodes[i].action != Action::Delete && refs.peek().is_some() {
            if expected.is_none() && snap.0.get(key).is_some() && !sensitive_path(snap.1[1], key) {
                return None;
            }
            let mut sources = BTreeSet::new();
            for r in refs {
                let [p] = r.sources.as_slice() else {
                    return None;
                };
                let field = self.read_candidate(i, *p)?;
                let source = self.snapshot(i, *p);
                if !r.complete
                    || !r.issues.is_empty()
                    || !r.source_attributes.iter().eq([field])
                    || tenant
                        .as_ref()
                        .zip(self.tenant(*p).as_ref())
                        .is_some_and(|(a, b)| a != b)
                    || [source.1[0], source.1[2]]
                        .iter()
                        .any(|m| sensitive_path(m, field))
                    || expected
                        .as_ref()
                        .is_some_and(|id| text(source, field).and_then(uuid).as_ref() != Some(id))
                {
                    return None;
                }
                sources.insert(*p);
            }
            return (sources.len() == 1).then(|| *sources.first().unwrap());
        }
        let id = expected?;
        let tenant = tenant?;
        let mut matches = (0..self.nodes.len()).filter(|&p| {
            self.read_candidate(i, p).is_some_and(|field| {
                self.tenant(p).as_ref() == Some(&tenant)
                    && text(self.snapshot(i, p), field).and_then(uuid).as_ref() == Some(&id)
            })
        });
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    }
}
