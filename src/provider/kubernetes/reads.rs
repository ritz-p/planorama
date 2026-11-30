use super::{Value, manifest, resource_type};

fn masked_identity(mask: &Value, dynamic: bool) -> bool {
    let masked = |path| mask.pointer(path).and_then(Value::as_bool) == Some(true);
    [
        "",
        "/metadata",
        "/metadata/0",
        "/metadata/0/name",
        "/metadata/0/namespace",
    ]
    .into_iter()
    .any(masked)
        || dynamic && (masked("/api_version") || masked("/kind"))
}

pub(super) fn identity<'a>(
    ty: &str,
    cluster: &'a str,
    change: Option<&'a Value>,
    planned: Option<&'a Value>,
) -> Option<manifest::Key<'a>> {
    let dynamic = ty == "kubernetes_resource";
    if change.is_some_and(|v| {
        masked_identity(&v["after_unknown"], dynamic)
            || masked_identity(&v["after_sensitive"], dynamic)
    }) || planned.is_some_and(|v| masked_identity(&v["sensitive_values"], dynamic))
    {
        return None;
    }
    let values = match change {
        Some(change) => &change["after"],
        None => &planned?["values"],
    };
    let (group, kind) = if dynamic {
        (
            manifest::api_group(values["api_version"].as_str()?)?,
            values["kind"].as_str()?,
        )
    } else {
        let kind = resource_type(ty)?.kind;
        match kind {
            "ConfigMap"
            | "EndpointSlice"
            | "Endpoints"
            | "Ingress"
            | "MutatingWebhookConfiguration"
            | "Namespace"
            | "PersistentVolumeClaim"
            | "PersistentVolume"
            | "Pod"
            | "Secret"
            | "Service"
            | "ServiceAccount"
            | "StorageClass" => (manifest::native_group(kind)?, kind),
            _ => return None,
        }
    };
    let metadata = &values["metadata"][0];
    let namespace = match &metadata["namespace"] {
        Value::Null => None,
        Value::String(value) => Some(value.as_str()).filter(|s| !s.is_empty()),
        _ => return None,
    };
    manifest::key(cluster, group, kind, namespace, metadata["name"].as_str()?)
}
