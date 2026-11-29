use super::{EdgeKind, Facts, Object, Objects, Value, workloads::matches_selector};

fn backend(
    object: &Object,
    inventory: &Objects,
    facts: &mut Facts,
    backend: &Value,
    path: Option<&str>,
) {
    let name = backend
        .pointer("/service/0/name")
        .or_else(|| backend.get("service_name"))
        .and_then(Value::as_str);
    if let Some(service) =
        name.and_then(|name| inventory.named(object.cluster, "Service", object.namespace, name))
    {
        facts
            .links
            .insert((object.index, service, EdgeKind::Association));
        if let Some(path) = path {
            facts.notes.insert((
                object.index,
                "Backend",
                format!("{path} → {}", name.unwrap_or_default()),
            ));
        }
    }
}

pub(super) fn relations(object: &Object, inventory: &Objects, facts: &mut Facts) {
    let spec = &object.data["spec"][0];
    match object.kind {
        "Ingress" => {
            facts.named(
                object,
                inventory,
                "IngressClass",
                None,
                &spec["ingress_class_name"],
            );
            for field in ["backend", "default_backend"] {
                backend(object, inventory, facts, &spec[field][0], Some("default"));
            }
            for rule in spec["rule"].as_array().into_iter().flatten() {
                for path in rule["http"][0]["path"].as_array().into_iter().flatten() {
                    backend(
                        object,
                        inventory,
                        facts,
                        &path["backend"][0],
                        path["path"].as_str(),
                    );
                }
            }
        }
        "Service" | "NetworkPolicy" if object.namespace.is_some() => {
            let service = object.kind == "Service";
            let selector = &spec["selector"];
            for candidate in &inventory.objects {
                if candidate.cluster != object.cluster || candidate.namespace != object.namespace {
                    continue;
                }
                let Some(template) = candidate.pod_template() else {
                    continue;
                };
                let labels = &template["metadata"][0]["labels"];
                let matches = if service {
                    selector.as_object().is_some_and(|entries| {
                        !entries.is_empty()
                            && entries
                                .iter()
                                .all(|(k, v)| v.is_string() && labels.get(k) == Some(v))
                    })
                } else {
                    matches_selector(&spec["pod_selector"][0], labels, true)
                };
                if matches {
                    facts
                        .links
                        .insert((object.index, candidate.index, EdgeKind::Association));
                }
            }
            if service {
                if let Some(entries) = selector.as_object() {
                    if !entries.is_empty() && entries.values().all(Value::is_string) {
                        let label = entries
                            .iter()
                            .filter_map(|(k, v)| Some(format!("{k}={}", v.as_str()?)))
                            .collect::<Vec<_>>()
                            .join(", ");
                        facts.notes.insert((object.index, "Selector", label));
                    }
                }
            }
        }
        "Endpoints" | "EndpointSlice" => {
            let service = if object.kind == "Endpoints" {
                object.name
            } else {
                object.data["metadata"][0]["labels"]["kubernetes.io/service-name"].as_str()
            };
            if let Some(target) = service
                .and_then(|name| inventory.named(object.cluster, "Service", object.namespace, name))
            {
                facts
                    .links
                    .insert((target, object.index, EdgeKind::Association));
            }
        }
        _ => {}
    }
}
