use super::{EdgeKind, Facts, Object, Objects, Value, workloads::matches_selector};

mod input;
use input::{Input, Shape};

fn backend(
    object: &Object,
    inventory: &Objects,
    facts: &mut Facts,
    shape: Shape,
    backend: &Value,
    path: Option<&str>,
) {
    let name = shape.block(&backend["service"])["name"]
        .as_str()
        .or_else(|| shape.field(backend, "service_name", "serviceName").as_str());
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
    let Some(Input { kind, shape, spec }) = Input::read(object) else {
        return;
    };
    match kind {
        "Ingress" if object.namespace.is_some() => {
            facts.named(
                object,
                inventory,
                "IngressClass",
                None,
                shape.field(spec, "ingress_class_name", "ingressClassName"),
            );
            for value in [
                &spec["backend"],
                shape.field(spec, "default_backend", "defaultBackend"),
            ] {
                backend(
                    object,
                    inventory,
                    facts,
                    shape,
                    shape.block(value),
                    Some("default"),
                );
            }
            for rule in shape
                .field(spec, "rule", "rules")
                .as_array()
                .into_iter()
                .flatten()
            {
                for path in shape
                    .field(shape.block(&rule["http"]), "path", "paths")
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    backend(
                        object,
                        inventory,
                        facts,
                        shape,
                        shape.block(&path["backend"]),
                        path["path"].as_str(),
                    );
                }
            }
        }
        "Service" | "NetworkPolicy" if object.namespace.is_some() => {
            let service = kind == "Service";
            let selector = &spec["selector"];
            for candidate in &inventory.objects {
                if candidate.cluster != object.cluster || candidate.namespace != object.namespace {
                    continue;
                }
                let Some(input) = Input::read(candidate) else {
                    continue;
                };
                if candidate.name.is_some_and(|name| {
                    inventory
                        .names
                        .get(&(candidate.cluster, input.kind, candidate.namespace, name))
                        == Some(&None)
                }) {
                    continue;
                }
                let Some(labels) = input.labels(candidate) else {
                    continue;
                };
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
                facts.endpoint_services.insert((object.index, target));
            }
        }
        _ => {}
    }
}
