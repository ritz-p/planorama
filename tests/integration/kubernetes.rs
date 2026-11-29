use serde_json::{Value, json};
use std::collections::BTreeSet;

fn resource(ty: &str, local: &str, name: &str, namespace: Option<&str>, fields: Value) -> Value {
    let mut after = fields;
    after["metadata"] = json!([{"name":name,"namespace":namespace}]);
    json!({"address":format!("kubernetes_{ty}.{local}"),"type":format!("kubernetes_{ty}"),"provider_name":"registry.terraform.io/hashicorp/kubernetes","change":{"actions":["create"],"after":after}})
}

fn plan(resources: Vec<Value>) -> Value {
    let bindings: Vec<_> = resources.iter().map(|r| {
        let key = if r["address"].as_str().unwrap().ends_with(".other_cluster") {"other"} else {"primary"};
        json!({"address":r["address"],"type":r["type"],"mode":"managed","provider_config_key":key})
    }).collect();
    let provider = json!({"full_name":"registry.terraform.io/hashicorp/kubernetes"});
    json!({"format_version":"1.2","resource_changes":resources,"configuration":{"provider_config":{"primary":provider,"other":provider},"root_module":{"resources":bindings}}})
}

fn render(plan: &Value, format: &str) -> String {
    let output =
        super::support::run_with_args(&serde_json::to_vec(plan).unwrap(), &["--format", format]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn edges(plan: &Value, kind: &str) -> BTreeSet<(String, String)> {
    let exported: Value = serde_json::from_str(&render(plan, "json")).unwrap();
    let address = |id: &Value| {
        exported["resources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["identity"] == *id)
            .unwrap()["address"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    exported["relationships"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["kind"] == kind)
        .map(|r| (address(&r["from"]), address(&r["to"])))
        .collect()
}

#[test]
fn namespace_containment_is_provider_scoped() {
    let input = plan(vec![
        resource("namespace_v1", "app", "app", None, json!({})),
        resource("pod_v1", "app", "api", Some("app"), json!({})),
        resource("pod", "other_cluster", "api", Some("app"), json!({})),
        resource("cluster_role_v1", "global", "app", None, json!({})),
    ]);
    assert_eq!(
        edges(&input, "containment"),
        [(
            "kubernetes_namespace_v1.app".into(),
            "kubernetes_pod_v1.app".into()
        )]
        .into()
    );
    for format in ["svg", "html"] {
        assert!(render(&input, format).contains("data-container="));
    }
}

#[test]
fn scale_and_budget_select_the_matching_template() {
    let input = plan(vec![
        resource(
            "deployment_v1",
            "api",
            "api",
            Some("app"),
            json!({"spec":[{"template":[{"metadata":[{"labels":{"app":"api"}}]}]}]}),
        ),
        resource(
            "deployment",
            "worker",
            "worker",
            Some("app"),
            json!({"spec":[{"template":[{"metadata":[{"labels":{"app":"worker"}}]}]}]}),
        ),
        resource(
            "horizontal_pod_autoscaler_v2",
            "scale",
            "scale",
            Some("app"),
            json!({"spec":[{"scale_target_ref":[{"api_version":"apps/v1","kind":"Deployment","name":"api"}]}]}),
        ),
        resource(
            "pod_disruption_budget_v1",
            "pdb",
            "pdb",
            Some("app"),
            json!({"spec":[{"selector":[{"match_labels":{"app":"api"}}]}]}),
        ),
    ]);
    let found = edges(&input, "association");
    assert_eq!(found.len(), 2);
    assert!(
        found
            .iter()
            .all(|(_, to)| to == "kubernetes_deployment_v1.api")
    );
    for format in ["svg", "html"] {
        assert!(render(&input, format).contains("data-edge-kind=\"association\""));
    }
}

#[test]
fn bindings_observe_role_and_subject_scopes() {
    let input = plan(vec![
        resource(
            "role_binding_v1",
            "binding",
            "binding",
            Some("app"),
            json!({"role_ref":[{"api_group":"rbac.authorization.k8s.io","kind":"ClusterRole","name":"read"}],"subject":[{"kind":"ServiceAccount","name":"agent","namespace":"system"},{"kind":"User","name":"agent"}]}),
        ),
        resource(
            "role_binding",
            "missing",
            "missing",
            Some("app"),
            json!({"role_ref":[{"api_group":"rbac.authorization.k8s.io","kind":"Role","name":"read"}]}),
        ),
        resource("cluster_role_v1", "read", "read", None, json!({})),
        resource("role", "other", "read", Some("other"), json!({})),
        resource(
            "service_account_v1",
            "agent",
            "agent",
            Some("system"),
            json!({}),
        ),
        resource(
            "api_service_v1",
            "extension",
            "ext",
            None,
            json!({"spec":[{"service":[{"name":"web","namespace":"system"}]}]}),
        ),
        resource("service_v1", "web", "web", Some("system"), json!({})),
    ]);
    let found = edges(&input, "association");
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|(_, to)| !to.ends_with(".other")));
    for format in ["svg", "html"] {
        assert!(render(&input, format).contains("data-edge-kind=\"association\""));
    }
}

#[test]
fn nullable_selectors_distinguish_absent_and_unknown_labels() {
    let mut pod = resource("pod", "unknown", "unknown", Some("app"), json!({}));
    pod["change"]["after_unknown"] = json!({"metadata":[{"labels":true}]});
    let mut pdb = resource(
        "pod_disruption_budget_v1",
        "unknown",
        "unknown",
        Some("app"),
        json!({"spec":[{"selector":[{"match_labels":null}]}]}),
    );
    pdb["change"]["after_unknown"] = json!({"spec":[{"selector":[{"match_labels":true}]}]});
    let input = plan(vec![
        pod,
        pdb,
        resource("pod_v1", "empty", "empty", Some("app"), json!({})),
        resource(
            "pod_disruption_budget_v1",
            "all",
            "all",
            Some("app"),
            json!({"spec":[{"selector":[{"match_labels":null,"match_expressions":null}]}]}),
        ),
        resource(
            "pod_disruption_budget_v1",
            "negative",
            "negative",
            Some("app"),
            json!({"spec":[{"selector":[{"match_labels":null,"match_expressions":[{"key":"app","operator":"NotIn","values":["web"]},{"key":"zone","operator":"DoesNotExist"}]}]}]}),
        ),
    ]);
    assert_eq!(
        edges(&input, "association"),
        [
            (
                "kubernetes_pod_disruption_budget_v1.all".into(),
                "kubernetes_pod.unknown".into()
            ),
            (
                "kubernetes_pod_disruption_budget_v1.all".into(),
                "kubernetes_pod_v1.empty".into()
            ),
            (
                "kubernetes_pod_disruption_budget_v1.negative".into(),
                "kubernetes_pod_v1.empty".into()
            ),
        ]
        .into()
    );
}
