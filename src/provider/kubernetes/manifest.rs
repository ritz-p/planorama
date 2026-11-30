use super::{Facts, Object, Objects, Value};
use std::collections::BTreeMap;

pub(super) fn api_group(version: &str) -> Option<&str> {
    if version == "v1" {
        Some("")
    } else {
        version
            .split_once('/')
            .filter(|(g, v)| !g.is_empty() && !v.is_empty())
            .map(|(g, _)| g)
    }
}

pub(super) fn native_group(kind: &str) -> Option<&'static str> {
    match kind {
        "Node"
        | "Namespace"
        | "ConfigMap"
        | "Secret"
        | "Pod"
        | "ReplicationController"
        | "ServiceAccount"
        | "Service"
        | "Endpoints"
        | "PersistentVolume"
        | "PersistentVolumeClaim"
        | "ResourceQuota"
        | "LimitRange" => Some(""),
        "Deployment" | "DaemonSet" | "StatefulSet" => Some("apps"),
        "Job" | "CronJob" => Some("batch"),
        "Role" | "ClusterRole" | "RoleBinding" | "ClusterRoleBinding" => {
            Some("rbac.authorization.k8s.io")
        }
        "Ingress" | "IngressClass" | "NetworkPolicy" => Some("networking.k8s.io"),
        "EndpointSlice" => Some("discovery.k8s.io"),
        "HorizontalPodAutoscaler" => Some("autoscaling"),
        "PodDisruptionBudget" | "PodSecurityPolicy" => Some("policy"),
        "PriorityClass" => Some("scheduling.k8s.io"),
        "StorageClass" | "CSIDriver" => Some("storage.k8s.io"),
        "RuntimeClass" => Some("node.k8s.io"),
        "APIService" => Some("apiregistration.k8s.io"),
        "CertificateSigningRequest" => Some("certificates.k8s.io"),
        "MutatingWebhookConfiguration"
        | "ValidatingWebhookConfiguration"
        | "ValidatingAdmissionPolicy" => Some("admissionregistration.k8s.io"),
        _ => None,
    }
}

pub(super) fn describe(index: usize, data: &Value, facts: &mut Facts) {
    let manifest = &data["manifest"];
    for (label, value) in [
        ("API version", &manifest["apiVersion"]),
        ("Kind", &manifest["kind"]),
        ("Name", &manifest["metadata"]["name"]),
        ("Namespace", &manifest["metadata"]["namespace"]),
    ] {
        if let Some(value) = value.as_str().filter(|v| !v.is_empty()) {
            facts.notes.insert((index, label, value.to_owned()));
        }
    }
}

pub(super) type Key<'a> = (&'a str, &'a str, &'a str, Option<&'a str>, &'a str);

pub(super) fn key<'a>(
    cluster: &'a str,
    group: &'a str,
    kind: &'a str,
    namespace: Option<&'a str>,
    name: &'a str,
) -> Option<Key<'a>> {
    let cluster_scoped = native_group(kind) == Some(group) && cluster_kind(kind);
    if kind.is_empty() || name.is_empty() || cluster_scoped != namespace.is_none() {
        return None;
    }
    Some((cluster, group, kind, namespace, name))
}

fn identity<'a>(object: &'a Object, partial: bool) -> Option<Key<'a>> {
    let data = object.data;
    let (group, kind) = match (object.kind, partial) {
        ("Labels" | "Annotations" | "Env", true) => (
            api_group(data["api_version"].as_str()?)?,
            data["kind"].as_str()?,
        ),
        ("NodeTaint", true) => ("", "Node"),
        ("ConfigMapV1Data", true) => ("", "ConfigMap"),
        ("SecretV1Data", true) => ("", "Secret"),
        ("Manifest", false) => (
            api_group(data["manifest"]["apiVersion"].as_str()?)?,
            data["manifest"]["kind"].as_str()?,
        ),
        (kind, false) => (native_group(kind)?, kind),
        _ => return None,
    };
    key(object.cluster, group, kind, object.namespace, object.name?)
}

pub(super) fn resolve_identities(
    inventory: &Objects,
    reads: &[(usize, Key<'_>)],
    facts: &mut Facts,
) {
    let mut targets = BTreeMap::new();
    for object in &inventory.objects {
        if let Some(key) = identity(object, false) {
            targets
                .entry(key)
                .and_modify(|id| *id = None)
                .or_insert(Some(object.index));
        }
    }
    for (index, key) in reads {
        if let Some(Some(target)) = targets.get(key) {
            facts
                .links
                .insert((*index, *target, super::EdgeKind::Association));
        }
    }
    for object in &inventory.objects {
        if let Some(owner) = identity(object, true)
            .and_then(|key| targets.get(&key))
            .copied()
            .flatten()
        {
            facts.members.insert(object.index, owner);
        }
    }
}

pub(super) fn native(data: &Value) -> Option<&str> {
    let kind = data["manifest"]["kind"].as_str()?;
    (native_group(kind)? == api_group(data["manifest"]["apiVersion"].as_str()?)?).then_some(kind)
}

pub(super) fn cluster_kind(kind: &str) -> bool {
    matches!(
        kind,
        "Node"
            | "Namespace"
            | "ClusterRole"
            | "ClusterRoleBinding"
            | "StorageClass"
            | "PersistentVolume"
            | "CSIDriver"
            | "APIService"
            | "IngressClass"
            | "PriorityClass"
            | "RuntimeClass"
            | "MutatingWebhookConfiguration"
            | "ValidatingWebhookConfiguration"
            | "ValidatingAdmissionPolicy"
            | "CertificateSigningRequest"
            | "PodSecurityPolicy"
    )
}
