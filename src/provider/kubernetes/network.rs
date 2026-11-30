use super::{EdgeKind, Facts, Object, Objects, Value, workloads::matches_selector};

mod input;
use input::{Input, Shape};

enum Route<'a> {
    Default,
    Rule {
        host: Option<&'a str>,
        path: Option<&'a str>,
    },
}

impl Route<'_> {
    fn description(&self) -> String {
        match self {
            Self::Default => "default".to_owned(),
            Self::Rule { host, path } => ["rule"]
                .into_iter()
                .chain(host.iter().chain(path).copied().filter(|s| !s.is_empty()))
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
}

fn backend(
    object: &Object,
    inventory: &Objects,
    facts: &mut Facts,
    shape: Shape,
    backend: &Value,
    route: Route,
) {
    if !backend.is_object() {
        return;
    }
    let service = shape.block(&backend["service"]);
    let name = service["name"]
        .as_str()
        .or_else(|| shape.field(backend, "service_name", "serviceName").as_str())
        .filter(|name| !name.is_empty());
    let modern = shape.block(&service["port"]);
    let legacy = shape.field(backend, "service_port", "servicePort");
    let port = modern["name"]
        .as_str()
        .or_else(|| legacy.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            modern["number"]
                .as_u64()
                .or_else(|| legacy.as_u64())
                .filter(|n| *n > 0)
                .map(|n| n.to_string())
        });
    if let Some(name) = name {
        if let Some(target) = inventory.named(object.cluster, "Service", object.namespace, name) {
            facts
                .links
                .insert((object.index, target, EdgeKind::Association));
        }
    }
    if service.is_object()
        || !shape
            .field(backend, "service_name", "serviceName")
            .is_null()
    {
        let mut note = route.description();
        if let Some(name) = name {
            note.push_str(" → ");
            note.push_str(name);
        }
        if let Some(port) = port {
            note.push_str(" port ");
            note.push_str(&port);
        }
        facts.notes.insert((object.index, "Backend", note));
    }
}

pub(super) fn relations(object: &Object, inventory: &Objects, facts: &mut Facts) {
    let Some(Input { kind, shape, spec }) = Input::read(object) else {
        return;
    };
    match kind {
        "Ingress" if object.namespace.is_some() => {
            for tls in spec["tls"].as_array().into_iter().flatten() {
                facts.named(
                    object,
                    inventory,
                    "Secret",
                    object.namespace,
                    shape.field(tls, "secret_name", "secretName"),
                );
            }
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
                    Route::Default,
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
                        Route::Rule {
                            host: rule["host"].as_str(),
                            path: path["path"].as_str(),
                        },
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
