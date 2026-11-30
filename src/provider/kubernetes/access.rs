use super::{Facts, Object, Objects, Value};

pub(super) fn relations(object: &Object, inventory: &Objects, facts: &mut Facts) {
    let data = object.data;
    if matches!(object.kind, "RoleBinding" | "ClusterRoleBinding") {
        let role = &data["role_ref"][0];
        if role["api_group"] == "rbac.authorization.k8s.io" {
            match role["kind"].as_str() {
                Some("ClusterRole") => {
                    facts.named(object, inventory, "ClusterRole", None, &role["name"])
                }
                Some("Role") if object.kind == "RoleBinding" => {
                    facts.named(object, inventory, "Role", object.namespace, &role["name"])
                }
                _ => {}
            }
        }
        for subject in data["subject"].as_array().into_iter().flatten() {
            if subject["kind"] != "ServiceAccount"
                || subject["api_group"]
                    .as_str()
                    .is_some_and(|group| !group.is_empty())
            {
                continue;
            }
            let namespace = match subject.get("namespace") {
                Some(Value::String(ns)) if !ns.is_empty() => Some(ns.as_str()),
                None | Some(Value::String(_)) if object.kind == "RoleBinding" => object.namespace,
                _ => None,
            };
            facts.named(
                object,
                inventory,
                "ServiceAccount",
                namespace,
                &subject["name"],
            );
        }
    }
    let mut service = |reference: &Value| {
        facts.named(
            object,
            inventory,
            "Service",
            reference["namespace"].as_str(),
            &reference["name"],
        )
    };
    match object.kind {
        "APIService" => service(&data["spec"][0]["service"][0]),
        "MutatingWebhookConfiguration" | "ValidatingWebhookConfiguration" => {
            for webhook in data["webhook"].as_array().into_iter().flatten() {
                service(&webhook["client_config"][0]["service"][0]);
            }
        }
        "TokenRequest" => facts.named(
            object,
            inventory,
            "ServiceAccount",
            object.namespace,
            &data["metadata"][0]["name"],
        ),
        _ => {}
    }
    if let Some(template) = object.pod_template() {
        facts.named(
            object,
            inventory,
            "ServiceAccount",
            object.namespace,
            &template["spec"][0]["service_account_name"],
        );
    }
}
