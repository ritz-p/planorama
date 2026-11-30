use super::{EdgeKind, Facts, Object, Objects, Value};

fn template_path(kind: &str) -> Option<&'static str> {
    match kind {
        "Pod" => Some(""),
        "CronJob" => Some("/spec/0/job_template/0/spec/0/template/0"),
        "Deployment" | "DaemonSet" | "StatefulSet" | "Job" | "ReplicationController" => {
            Some("/spec/0/template/0")
        }
        _ => None,
    }
}

pub(super) fn normalize_labels(data: &mut Value, kind: &str) {
    if let Some(metadata) = template_path(kind)
        .and_then(|path| data.pointer_mut(path))
        .and_then(|template| template.pointer_mut("/metadata/0"))
        .and_then(Value::as_object_mut)
    {
        if metadata.get("labels").is_none_or(Value::is_null) {
            metadata.insert("labels".into(), Value::Object(Default::default()));
        }
    }
    let selector = match kind {
        "PodDisruptionBudget" => "/spec/0/selector/0",
        "NetworkPolicy" => "/spec/0/pod_selector/0",
        _ => return,
    };
    if let Some(selector) = data.pointer_mut(selector).and_then(Value::as_object_mut) {
        for (key, empty) in [
            ("match_labels", Value::Object(Default::default())),
            ("match_expressions", Value::Array(Vec::new())),
        ] {
            if selector.get(key).is_some_and(Value::is_null) {
                selector.insert(key.into(), empty);
            }
        }
    }
}

impl Object<'_> {
    pub(super) fn pod_template(&self) -> Option<&Value> {
        let template = self.data.pointer(template_path(self.kind)?)?;
        template.as_object().map(|_| template)
    }
}

impl Facts {
    pub(super) fn named(
        &mut self,
        object: &Object,
        inventory: &Objects,
        kind: &str,
        namespace: Option<&str>,
        name: &Value,
    ) {
        if let Some(target) = name
            .as_str()
            .and_then(|n| inventory.named(object.cluster, kind, namespace, n))
        {
            if object.index != target {
                self.links
                    .insert((object.index, target, EdgeKind::Association));
            }
        }
    }
}

pub(super) fn matches_selector(selector: &Value, labels: &Value, empty_matches: bool) -> bool {
    let Some(selector) = selector.as_object() else {
        return false;
    };
    let labels = labels.as_object();
    let mut requirements = 0;
    if let Some(map) = selector.get("match_labels") {
        let Some(map) = map.as_object() else {
            return false;
        };
        for (key, value) in map {
            requirements += 1;
            if value.as_str().is_none() || labels.and_then(|m| m.get(key)) != Some(value) {
                return false;
            }
        }
    }
    if let Some(expressions) = selector.get("match_expressions") {
        let Some(expressions) = expressions.as_array() else {
            return false;
        };
        for expr in expressions {
            requirements += 1;
            let Some(key) = expr["key"].as_str() else {
                return false;
            };
            let Some(known) = labels else { return false };
            let value = known.get(key);
            if value.is_some_and(|v| !v.is_string()) {
                return false;
            }
            let matches = match expr["operator"].as_str() {
                Some("Exists") => value.is_some(),
                Some("DoesNotExist") => value.is_none(),
                Some(op @ ("In" | "NotIn")) => {
                    let Some(values) = expr["values"].as_array() else {
                        return false;
                    };
                    if values.is_empty() || !values.iter().all(Value::is_string) {
                        return false;
                    }
                    let listed = value.is_some_and(|v| values.contains(v));
                    if op == "In" { listed } else { !listed }
                }
                _ => false,
            };
            if !matches {
                return false;
            }
        }
    }
    requirements > 0 || empty_matches
}

pub(super) fn relations(object: &Object, inventory: &Objects, facts: &mut Facts) {
    let spec = &object.data["spec"][0];
    match object.kind {
        "HorizontalPodAutoscaler" => {
            let target = &spec["scale_target_ref"][0];
            let Some(kind) = target["kind"].as_str() else {
                return;
            };
            let group = target["api_version"].as_str().unwrap_or("");
            if matches!(
                (kind, group),
                (
                    "Deployment" | "StatefulSet",
                    "apps/v1" | "apps/v1beta1" | "apps/v1beta2"
                ) | ("Deployment", "extensions/v1beta1")
                    | ("ReplicationController", "v1")
            ) {
                facts.named(object, inventory, kind, object.namespace, &target["name"]);
            }
        }
        "PodDisruptionBudget" if object.namespace.is_some() => {
            for workload in &inventory.objects {
                if workload.cluster != object.cluster || workload.namespace != object.namespace {
                    continue;
                }
                if let Some(template) = workload.pod_template() {
                    if matches_selector(
                        &spec["selector"][0],
                        &template["metadata"][0]["labels"],
                        object.ty.ends_with("_v1"),
                    ) {
                        facts
                            .links
                            .insert((object.index, workload.index, EdgeKind::Association));
                    }
                }
            }
        }
        _ => {}
    }
    if let Some(template) = object.pod_template() {
        facts.named(
            object,
            inventory,
            "PriorityClass",
            None,
            &template["spec"][0]["priority_class_name"],
        );
        facts.named(
            object,
            inventory,
            "RuntimeClass",
            None,
            &template["spec"][0]["runtime_class_name"],
        );
    }
}
