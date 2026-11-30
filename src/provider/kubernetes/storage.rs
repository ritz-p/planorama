use super::{Facts, Object, Objects, Value};

fn items<'a>(value: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    value[key].as_array().into_iter().flatten()
}

pub(super) fn relations(object: &Object, inventory: &Objects, facts: &mut Facts) {
    let spec = &object.data["spec"][0];
    let mut link = |kind, ns, value: &Value| facts.named(object, inventory, kind, ns, value);
    match object.kind {
        "PersistentVolumeClaim" => {
            link("StorageClass", None, &spec["storage_class_name"]);
            link("PersistentVolume", None, &spec["volume_name"]);
        }
        "PersistentVolume" => {
            link("StorageClass", None, &spec["storage_class_name"]);
            let claim = &spec["claim_ref"][0];
            link(
                "PersistentVolumeClaim",
                claim["namespace"].as_str(),
                &claim["name"],
            );
            link(
                "CSIDriver",
                None,
                &spec["persistent_volume_source"][0]["csi"][0]["driver"],
            );
        }
        _ => {}
    }
    let Some(template) = object.pod_template() else {
        return;
    };
    let spec = &template["spec"][0];
    let ns = object.namespace;
    for secret in items(spec, "image_pull_secrets") {
        link("Secret", ns, &secret["name"]);
    }
    for container in items(spec, "init_container").chain(items(spec, "container")) {
        for env in items(container, "env") {
            let source = &env["value_from"][0];
            link("ConfigMap", ns, &source["config_map_key_ref"][0]["name"]);
            link("Secret", ns, &source["secret_key_ref"][0]["name"]);
        }
        for source in items(container, "env_from") {
            link("ConfigMap", ns, &source["config_map_ref"][0]["name"]);
            link("Secret", ns, &source["secret_ref"][0]["name"]);
        }
    }
    for volume in items(spec, "volume") {
        link("ConfigMap", ns, &volume["config_map"][0]["name"]);
        link("Secret", ns, &volume["secret"][0]["secret_name"]);
        link(
            "PersistentVolumeClaim",
            ns,
            &volume["persistent_volume_claim"][0]["claim_name"],
        );
        for source in items(&volume["projected"][0], "sources") {
            link("ConfigMap", ns, &source["config_map"][0]["name"]);
            link("Secret", ns, &source["secret"][0]["name"]);
        }
    }
}
