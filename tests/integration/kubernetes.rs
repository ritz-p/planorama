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
        json!({"address":r["address"],"type":r["type"],"mode":r["mode"].as_str().unwrap_or("managed"),"provider_config_key":key})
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
fn ingress_service_routes_only_to_complete_label_matches() {
    let input: Value =
        serde_json::from_str(include_str!("../fixtures/kubernetes/ingress.json")).unwrap();
    assert_eq!(
        edges(&input, "association"),
        [
            (
                "kubernetes_ingress_v1.entry".into(),
                "kubernetes_secret_v1.tls".into()
            ),
            (
                "kubernetes_ingress_v1.entry".into(),
                "kubernetes_service_v1.api".into()
            ),
            (
                "kubernetes_service_v1.api".into(),
                "kubernetes_deployment_v1.api".into()
            )
        ]
        .into()
    );
    for format in ["svg", "html"] {
        let text = render(&input, format);
        for label in [
            "api.example.test /api → api-service port http",
            "app=api",
            "tier=web",
        ] {
            assert!(text.contains(label));
        }
    }
}

#[test]
fn manifest_identity_and_partial_management_share_the_target_card() {
    let input = plan(vec![
        resource(
            "manifest",
            "custom",
            "unused",
            None,
            json!({"manifest":{"apiVersion":"example.org/v1","kind":"Cache","metadata":{"name":"shared","namespace":"app"}}}),
        ),
        resource(
            "labels",
            "managed",
            "shared",
            Some("app"),
            json!({"api_version":"example.org/v1","kind":"Cache"}),
        ),
        resource(
            "annotations",
            "missing",
            "shared",
            Some("app"),
            json!({"api_version":"other.org/v1","kind":"Cache"}),
        ),
        resource(
            "manifest",
            "unknown",
            "unused",
            None,
            json!({"manifest":{"apiVersion":"example.org/v1"}}),
        ),
        resource(
            "manifest",
            "known",
            "unused",
            None,
            json!({"manifest":{"apiVersion":"v1","kind":"ConfigMap","metadata":{"name":"settings","namespace":"app"}}}),
        ),
        resource(
            "config_map_v1_data",
            "keys",
            "settings",
            Some("app"),
            json!({}),
        ),
    ]);
    for format in ["svg", "html"] {
        let text = render(&input, format);
        for value in [
            "example.org/v1",
            "Cache",
            "kubernetes_manifest.unknown",
            "kubernetes_annotations.missing",
            "kubernetes_labels.managed",
        ] {
            assert!(text.contains(value), "{value}");
        }
        let diagram = text.split("</svg>").next().unwrap();
        assert_eq!(diagram.matches(" data-member-owner=\"").count(), 2);
    }
}

#[test]
fn pod_storage_resolves_explicit_names_without_secret_contents() {
    let input = plan(vec![
        resource(
            "pod_v1",
            "api",
            "api",
            Some("app"),
            json!({"spec":[{"image_pull_secrets":[{"name":"creds"}],"container":[{"env_from":[{"config_map_ref":[{"name":"settings"}]}]}],"volume":[{"persistent_volume_claim":[{"claim_name":"disk"}]}]}]}),
        ),
        resource(
            "secret_v1",
            "creds",
            "creds",
            Some("app"),
            json!({"data":{"password":"NEVER_SHOW_THIS_VALUE"}}),
        ),
        resource("secret", "other", "creds", Some("other"), json!({})),
        resource(
            "config_map_v1",
            "settings",
            "settings",
            Some("app"),
            json!({}),
        ),
        resource(
            "persistent_volume_claim_v1",
            "disk",
            "disk",
            Some("app"),
            json!({"spec":[{"volume_name":"missing","storage_class_name":"fast"}]}),
        ),
        resource("storage_class_v1", "fast", "fast", None, json!({})),
    ]);
    let found = edges(&input, "association");
    assert_eq!(found.len(), 4);
    assert!(found.iter().all(|(_, to)| !to.ends_with(".other")));
    for format in ["svg", "html"] {
        assert!(!render(&input, format).contains("NEVER_SHOW_THIS_VALUE"));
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
fn pinned_schema_types_have_individual_svg_and_html_identities() {
    let schemas = [
        include_str!("../fixtures/kubernetes/2.38.0-types.json"),
        include_str!("../fixtures/kubernetes/3.5.0-types.json"),
    ];
    let inventory: BTreeSet<_> = include_str!("../../src/provider/kubernetes/resources.tsv")
        .lines()
        .map(|line| {
            let columns: Vec<_> = line.split('\t').collect();
            assert_eq!(columns.len(), 5);
            assert!(matches!(columns[2], "cluster" | "namespaced" | "dynamic"));
            assert!(matches!(columns[3], "Container" | "Node" | "Connector"));
            columns[0].to_owned()
        })
        .collect();
    let mut types = BTreeSet::new();
    for schema in schemas {
        let version: BTreeSet<String> = serde_json::from_str(schema).unwrap();
        assert!(
            version.is_subset(&inventory),
            "Missing types: {:?}",
            version.difference(&inventory).collect::<Vec<_>>()
        );
        types.extend(version);
    }
    assert_eq!(inventory, types);
    for ty in types {
        let input = plan(vec![resource(
            ty.strip_prefix("kubernetes_").unwrap(),
            "sample",
            "sample",
            None,
            json!({}),
        )]);
        let attr = format!("data-terraform-address=\"{ty}.sample\"");
        for format in ["svg", "html"] {
            assert!(render(&input, format).contains(&attr), "{ty} in {format}");
        }
    }
}

#[test]
fn combined_workload_has_routing_storage_and_access_relations() {
    let sample: Value =
        serde_json::from_str(include_str!("../fixtures/kubernetes/ingress.json")).unwrap();
    let mut resources = sample["resource_changes"].as_array().unwrap().clone();
    let api = resources
        .iter_mut()
        .find(|r| r["address"] == "kubernetes_deployment_v1.api")
        .unwrap();
    api["change"]["after"]["spec"][0]["template"][0]["spec"] =
        json!([{"service_account_name":"api","image_pull_secrets":[{"name":"creds"}]}]);
    resources.extend([
        resource("service_account_v1", "api", "api", Some("app"), json!({})),
        resource(
            "secret_v1",
            "creds",
            "creds",
            Some("app"),
            json!({"data":{"key":"PRIVATE_PAYLOAD"}}),
        ),
        resource(
            "labels",
            "managed",
            "api",
            Some("app"),
            json!({"api_version":"apps/v1","kind":"Deployment"}),
        ),
    ]);
    let input = plan(resources);
    let found = edges(&input, "association");
    assert_eq!(found.len(), 5);
    for format in ["svg", "html"] {
        let text = render(&input, format);
        for expected in [
            "data-member-owner=\"kubernetes_deployment_v1.api\"",
            "app=api",
            "/api",
            "data-container=",
        ] {
            assert!(text.contains(expected), "{expected}");
        }
        assert!(!text.contains("PRIVATE_PAYLOAD"));
    }
}

#[test]
fn unknown_manifest_namespace_cannot_match_unknown_hpa_namespace() {
    let input = plan(vec![
        resource(
            "manifest",
            "deployment",
            "unused",
            None,
            json!({"manifest":{"apiVersion":"apps/v1","kind":"Deployment","metadata":{"name":"api"}}}),
        ),
        resource(
            "horizontal_pod_autoscaler_v2",
            "scale",
            "scale",
            None,
            json!({"spec":[{"scale_target_ref":[{"kind":"Deployment","api_version":"apps/v1","name":"api"}]}]}),
        ),
    ]);
    assert!(edges(&input, "association").is_empty());
}

#[test]
fn endpoint_membership_uses_endpoint_change_and_null_policy_matches() {
    let mut slice = resource("endpoint_slice_v1", "api", "slice", Some("app"), json!({}));
    slice["change"]["after"]["metadata"][0]["labels"] = json!({"kubernetes.io/service-name":"web"});
    let mut service = resource("service_v1", "web", "web", Some("app"), json!({}));
    service["change"]["actions"] = json!(["no-op"]);
    let input = plan(vec![
        slice,
        service,
        resource("pod_v1", "pod", "pod", Some("app"), json!({})),
        resource(
            "network_policy_v1",
            "policy",
            "all",
            Some("app"),
            json!({"spec":[{"pod_selector":[{"match_labels":null,"match_expressions":null}]}]}),
        ),
    ]);
    assert_eq!(edges(&input, "association").len(), 2);
    let svg = render(&input, "svg");
    let doc = roxmltree::Document::parse(&svg).unwrap();
    let metadata = doc
        .descendants()
        .find(|n| n.attribute("id") == Some("architecture-relationships"))
        .unwrap();
    let relations: Value = serde_json::from_str(metadata.text().unwrap()).unwrap();
    assert!(
        relations
            .as_array()
            .unwrap()
            .iter()
            .any(
                |r| r["provenance"][0]["address"] == "kubernetes_endpoint_slice_v1.api"
                    && r["provenance"][0]["action"] == "create"
            )
    );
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

fn diagram_edges(text: &str, kind: &str) -> BTreeSet<(String, String)> {
    let svg = &text[text.find("<svg").unwrap()..text.find("</svg>").unwrap() + 6];
    let doc = roxmltree::Document::parse(svg).unwrap();
    let metadata = doc
        .descendants()
        .find(|node| node.attribute("id") == Some("architecture-relationships"))
        .unwrap();
    let relations: Value = serde_json::from_str(metadata.text().unwrap()).unwrap();
    let address = |id: &Value| {
        doc.descendants()
            .find(|node| node.attribute("data-architecture-id") == id.as_str())
            .unwrap()
            .attribute("data-terraform-address")
            .unwrap()
            .to_owned()
    };
    relations
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["kind"] == kind)
        .map(|r| {
            assert_eq!(r["directionality"], "directed");
            (address(&r["from"]), address(&r["to"]))
        })
        .collect()
}

fn manifest(local: &str, version: &str, kind: &str, name: &str, spec: Value) -> Value {
    resource(
        "manifest",
        local,
        "",
        None,
        json!({"manifest":{"apiVersion":version,"kind":kind,"metadata":{"name":name,"namespace":"app"},"spec":spec}}),
    )
}

#[test]
fn manifest_and_typed_ingress_routes_share_scoped_endpoints() {
    let sample: Value =
        serde_json::from_str(include_str!("../fixtures/kubernetes/ingress.json")).unwrap();
    let typed = |address: &str| {
        sample["resource_changes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["address"] == address)
            .unwrap()
            .clone()
    };
    let ingress = manifest(
        "entry",
        "networking.k8s.io/v1",
        "Ingress",
        "entry",
        json!({"rules":[{"http":{"paths":[{"path":"/api","backend":{"service":{"name":"api-service"}}}]}}]}),
    );
    let service = manifest(
        "service",
        "v1",
        "Service",
        "api-service",
        json!({"selector":{"app":"api","tier":"web"}}),
    );
    let deployment = manifest(
        "deployment",
        "apps/v1",
        "Deployment",
        "api",
        json!({"template":{"metadata":{"labels":{"app":"api","tier":"web"}}}}),
    );
    let mut hidden = deployment.clone();
    hidden["address"] = json!("kubernetes_manifest.hidden");
    hidden["change"]["after"]["manifest"]["metadata"]["name"] = json!("hidden");
    hidden["change"]["after_sensitive"] =
        json!({"manifest":{"spec":{"template":{"metadata":{"labels":{"tier":true}}}}}});
    let mut unknown = hidden.clone();
    unknown["address"] = json!("kubernetes_manifest.unknown");
    unknown["change"]["after"]["manifest"]["metadata"]["name"] = json!("unknown");
    unknown["change"]["after_sensitive"] = json!({});
    unknown["change"]["after_unknown"] = json!({"manifest":{"metadata":{"namespace":true}}});
    for mask in 0..8 {
        let entry = if mask & 1 == 0 {
            typed("kubernetes_ingress_v1.entry")
        } else {
            ingress.clone()
        };
        let svc = if mask & 2 == 0 {
            typed("kubernetes_service_v1.api")
        } else {
            service.clone()
        };
        let pod = if mask & 4 == 0 {
            typed("kubernetes_deployment_v1.api")
        } else {
            deployment.clone()
        };
        let address = |r: &Value| r["address"].as_str().unwrap().to_owned();
        let expected = [
            (address(&entry), address(&svc)),
            (address(&svc), address(&pod)),
        ]
        .into();
        let input = plan(vec![
            entry,
            svc,
            pod,
            hidden.clone(),
            unknown.clone(),
            typed("kubernetes_deployment_v1.worker"),
            manifest(
                "custom",
                "custom.example/v1",
                "Deployment",
                "custom",
                deployment["change"]["after"]["manifest"]["spec"].clone(),
            ),
            manifest("other_cluster", "v1", "Service", "api-service", json!({})),
        ]);
        for format in ["svg", "html"] {
            assert_eq!(
                diagram_edges(&render(&input, format), "association"),
                expected,
                "{mask} in {format}"
            );
        }
    }
    let ambiguous = plan(vec![ingress, service, typed("kubernetes_service_v1.api")]);
    assert!(edges(&ambiguous, "association").is_empty());
}

fn anonymized(input: &Value, format: &str) -> String {
    let output = super::support::run_with_args(
        &serde_json::to_vec(input).unwrap(),
        &["--format", format, "--anonymize"],
    );
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn ingress_notes_distinguish_hosts_ports_and_default_backend() {
    let backend = |port: Value| json!({"service":{"name":"private-backend","port":port}});
    let rule = |host: Value, port: Value| json!({"host":host,"http":{"paths":[{"path":"/private-route","backend":backend(port)}]}});
    let ingress = manifest(
        "entry",
        "networking.k8s.io/v1",
        "Ingress",
        "entry",
        json!({
            "defaultBackend":backend(json!({"number":8443})),
            "rules":[rule(json!("first.private"),json!({"name":"private-port"})),rule(json!("second.private"),json!({"number":8443})),rule(Value::Null,json!({"number":8081}))]
        }),
    );
    let mut typed = resource(
        "ingress_v1",
        "typed",
        "typed",
        Some("app"),
        json!({"spec":[{"rule":[{"host":"hidden.private","http":[{"path":[{"path":"/private-route","backend":[{"service":[{"name":"private-backend","port":[{"name":"private-port"}]}]}]}]}]}]}]}),
    );
    typed["change"]["after_unknown"] = json!({"spec":[{"rule":[{"host":true}]}]});
    let input = plan(vec![
        ingress,
        typed,
        resource(
            "service_v1",
            "svc",
            "private-backend",
            Some("app"),
            json!({}),
        ),
    ]);
    for format in ["svg", "html"] {
        let text = render(&input, format);
        assert_eq!(diagram_edges(&text, "association").len(), 2);
        for note in [
            "default → private-backend port 8443",
            "first.private /private-route → private-backend port private-port",
            "second.private /private-route → private-backend port 8443",
            "rule /private-route → private-backend port 8081",
            "rule /private-route → private-backend port private-port",
        ] {
            assert!(text.contains(note), "{note} in {format}");
        }
        assert!(!text.contains("hidden.private"));
        let anonymous = anonymized(&input, format);
        for private in [
            "first.private",
            "second.private",
            "hidden.private",
            "private-route",
            "private-backend",
            "private-port",
            "8443",
        ] {
            assert!(
                !anonymous.contains(private),
                "{private} in anonymous {format}"
            );
        }
    }
}

#[test]
fn ingress_tls_resolves_only_unique_scoped_secrets() {
    let ingress = resource(
        "ingress_v1",
        "entry",
        "route",
        Some("app"),
        json!({"spec":[{"tls":[{"secret_name":"private-tls"},{"secret_name":"private-tls"},{},{"secret_name":"wrong-namespace"},{"secret_name":"wrong-provider"},{"secret_name":"masked-tls"},{"secret_name":"ambiguous"}]}]}),
    );
    let mut native = manifest(
        "native",
        "networking.k8s.io/v1",
        "Ingress",
        "native",
        json!({"tls":[{"secretName":"private-tls"},{"secretName":"masked-tls"}]}),
    );
    native["change"]["after_unknown"] =
        json!({"manifest":{"spec":{"tls":[{},{"secretName":true}]}}});
    let mut typed = ingress;
    typed["change"]["after_sensitive"] =
        json!({"spec":[{"tls":[{},{},{},{},{},{"secret_name":true},{}]}]});
    let secret = |local, name, ns| {
        resource(
            "secret_v1",
            local,
            name,
            Some(ns),
            json!({"data":{"tls.key":"PRIVATE_KEY_SENTINEL","tls.crt":"PRIVATE_CERT_SENTINEL"}}),
        )
    };
    let input = plan(vec![
        typed,
        native,
        secret("cert", "private-tls", "app"),
        secret("other", "wrong-namespace", "other"),
        secret("other_cluster", "wrong-provider", "app"),
        secret("masked", "masked-tls", "app"),
        secret("duplicate", "ambiguous", "app"),
        manifest("duplicate", "v1", "Secret", "ambiguous", json!({})),
    ]);
    let expected = ["kubernetes_ingress_v1.entry", "kubernetes_manifest.native"]
        .map(|source| (source.to_owned(), "kubernetes_secret_v1.cert".to_owned()))
        .into();
    for format in ["svg", "html"] {
        let text = render(&input, format);
        assert_eq!(diagram_edges(&text, "association"), expected);
        let anonymous = anonymized(&input, format);
        for value in ["PRIVATE_KEY_SENTINEL", "PRIVATE_CERT_SENTINEL"] {
            assert!(!text.contains(value) && !anonymous.contains(value));
        }
        for value in ["private-tls", "kubernetes_secret_v1.cert", "masked-tls"] {
            assert!(!anonymous.contains(value));
        }
    }
}

#[test]
fn pinned_data_sources_preserve_mode_and_explicit_references() {
    let versions = [
        include_str!("../fixtures/kubernetes/data-sources/2.38.0.json"),
        include_str!("../fixtures/kubernetes/data-sources/3.5.0.json"),
    ];
    for version in versions {
        let types: Vec<String> = serde_json::from_str(version).unwrap();
        let mut resources = Vec::new();
        for ty in &types {
            let values = match ty.as_str() {
                "kubernetes_namespace_v1" => json!({"metadata":[{"name":"shared"}]}),
                "kubernetes_all_namespaces" => json!({"namespaces":["shared","another"]}),
                "kubernetes_resources" => {
                    json!({"kind":"Namespace","api_version":"v1","objects":[{"metadata":{"name":"shared"}}]})
                }
                _ => json!({}),
            };
            resources.push(json!({"address":format!("data.{ty}.read"),"type":ty,"mode":"data","provider_name":"registry.terraform.io/hashicorp/kubernetes","change":{"actions":["read"],"after":values}}));
        }
        resources.push(resource("namespace_v1", "read", "shared", None, json!({})));
        let foreign = "registry.terraform.io/example/other";
        let foreign_address = "data.kubernetes_namespace_v1.foreign";
        resources.push(json!({"address":foreign_address,"type":"kubernetes_namespace_v1","mode":"data","provider_name":foreign,"change":{"actions":["read"],"after":{"metadata":[{"name":"shared"}]}}}));
        let mut input = plan(resources);
        input["configuration"]["provider_config"]["foreign"] = json!({"full_name":foreign});
        for binding in input["configuration"]["root_module"]["resources"]
            .as_array_mut()
            .unwrap()
        {
            let address = binding["address"].as_str().unwrap().to_owned();
            if address == foreign_address {
                binding["provider_config_key"] = json!("foreign");
            }
            if address == "kubernetes_namespace_v1.read" {
                binding["expressions"] = json!({"metadata":{"references":["data.kubernetes_namespace_v1.read.id","data.kubernetes_all_namespaces.read.namespaces"]}});
            }
        }
        let expected = [
            "data.kubernetes_namespace_v1.read",
            "data.kubernetes_all_namespaces.read",
        ]
        .map(|source| (source.to_owned(), "kubernetes_namespace_v1.read".to_owned()))
        .into();
        for format in ["svg", "html"] {
            let text = render(&input, format);
            assert_eq!(diagram_edges(&text, "dependency"), expected);
            assert_eq!(
                diagram_edges(&text, "association"),
                [(
                    "data.kubernetes_namespace_v1.read".into(),
                    "kubernetes_namespace_v1.read".into()
                )]
                .into()
            );
            for ty in &types {
                assert!(
                    text.contains(&format!("data-terraform-address=\"data.{ty}.read\"")),
                    "{ty} in {format}"
                );
            }
        }
        let graph: Value = serde_json::from_str(&render(&input, "json")).unwrap();
        let nodes = graph["resources"].as_array().unwrap();
        assert_eq!(nodes.len(), types.len() + 2);
        for node in nodes {
            let address = node["address"].as_str().unwrap();
            assert_eq!(
                node["mode"],
                if address.starts_with("data.") {
                    "data"
                } else {
                    "managed"
                }
            );
            assert_eq!(
                node["provider"],
                if address == foreign_address {
                    foreign
                } else {
                    "registry.terraform.io/hashicorp/kubernetes"
                }
            );
        }
    }
}

#[test]
fn admission_policy_is_a_card_outside_the_namespace() {
    let plan: Value =
        serde_json::from_str(include_str!("../fixtures/kubernetes/admission-policy.json")).unwrap();
    let policy = "kubernetes_validating_admission_policy_v1.replicas";
    let namespace = "kubernetes_namespace_v1.app";
    let member = "kubernetes_config_map_v1.settings";
    assert_eq!(
        edges(&plan, "containment"),
        [(namespace.to_owned(), member.to_owned())].into()
    );
    for format in ["svg", "html"] {
        let text = render(&plan, format);
        let svg = &text[text.find("<svg").unwrap()..text.find("</svg>").unwrap() + 6];
        let doc = roxmltree::Document::parse(svg).unwrap();
        let card = |address| {
            doc.descendants()
                .find(|n| n.attribute("data-terraform-address") == Some(address))
                .unwrap()
        };
        let frame = doc
            .descendants()
            .find(|n| {
                n.attribute("data-container").is_some()
                    && n.attribute("data-container") == card(namespace).attribute("id")
            })
            .unwrap();
        let rect = |node: roxmltree::Node| {
            let rect = node.children().find(|n| n.has_tag_name("rect")).unwrap();
            ["x", "y", "width", "height"]
                .map(|key| rect.attribute(key).unwrap().parse::<i32>().unwrap())
        };
        let [x, y, w, h] = rect(frame);
        let [px, py, pw, ph] = rect(card(policy));
        let [mx, my, mw, mh] = rect(card(member));
        assert!(px + pw <= x || x + w <= px || py + ph <= y || y + h <= py);
        assert!(mx >= x && my >= y && mx + mw <= x + w && my + mh <= y + h);
    }
}

fn data_read(ty: &str, local: &str, after: Value) -> Value {
    json!({"address":format!("data.kubernetes_{ty}.{local}"),"type":format!("kubernetes_{ty}"),"provider_name":"registry.terraform.io/hashicorp/kubernetes","mode":"data","change":{"actions":["read"],"after":after}})
}

#[test]
fn single_reads_match_only_complete_unique_managed_identities() {
    let query = |local, version, kind, name, namespace| {
        data_read(
            "resource",
            local,
            json!({"api_version":version,"kind":kind,"metadata":[{"name":name,"namespace":namespace}],"object":{"marker":"PRIVATE_RESPONSE_BODY","data":{"token":"PRIVATE_RETURNED_SECRET"}}}),
        )
    };
    let custom = manifest(
        "cache",
        "example.org/v1",
        "Cache",
        "shared",
        json!({"marker":"PRIVATE_MANIFEST_BODY"}),
    );
    let secret = resource(
        "secret_v1",
        "owned",
        "shared",
        Some("app"),
        json!({"data":{"key":"PRIVATE_MANAGED_SECRET"}}),
    );
    let mut masked = query("masked", "v1", "Secret", "shared", Some("app"));
    masked["change"]["after_sensitive"] = json!({"metadata":[{"name":true}]});
    let mut unknown = query("unknown", "example.org/v1", "Cache", "shared", Some("app"));
    unknown["change"]["after_unknown"] = json!({"api_version":true});
    let mut returned_only = query("returned_only", "v1", "Secret", "shared", Some("app"));
    returned_only["change"]["after"]["metadata"] = json!([]);
    returned_only["change"]["after"]["object"] =
        json!({"apiVersion":"v1","kind":"Secret","metadata":{"namespace":"app","name":"shared"}});
    let typed = data_read(
        "secret_v1",
        "lookup",
        json!({"metadata":[{"name":"shared","namespace":"app"}],"data":{"token":"PRIVATE_TYPED_SECRET"}}),
    );
    let mut plan = plan(vec![
        custom,
        secret,
        typed,
        masked,
        unknown,
        returned_only,
        query("custom", "example.org/v2", "Cache", "shared", Some("app")),
        query("secret", "v1", "Secret", "shared", Some("app")),
        query(
            "foreign_group",
            "other.org/v1",
            "Cache",
            "shared",
            Some("app"),
        ),
        query("other_cluster", "v1", "Secret", "shared", Some("app")),
        query("other_namespace", "v1", "Secret", "shared", Some("other")),
        query("no_namespace", "v1", "Secret", "shared", None),
        data_read(
            "resources",
            "list",
            json!({"api_version":"v1","kind":"Secret","objects":[{"metadata":{"name":"shared","namespace":"app"}}]}),
        ),
        resource(
            "config_map_v1",
            "first",
            "duplicate",
            Some("app"),
            json!({}),
        ),
        manifest("second", "v1", "ConfigMap", "duplicate", json!({})),
        query("ambiguous", "v1", "ConfigMap", "duplicate", Some("app")),
        resource(
            "validating_admission_policy_v1",
            "policy",
            "unused",
            None,
            json!({}),
        ),
        query(
            "policy",
            "admissionregistration.k8s.io/v1",
            "ValidatingAdmissionPolicy",
            "policy",
            Some(""),
        ),
    ]);
    let changes = plan["resource_changes"].as_array_mut().unwrap();
    changes
        .iter_mut()
        .find(|r| r["address"] == "kubernetes_validating_admission_policy_v1.policy")
        .unwrap()["change"]["after"]["metadata"] = json!({"name":"policy"});
    let expected = [
        (
            "data.kubernetes_resource.custom",
            "kubernetes_manifest.cache",
        ),
        (
            "data.kubernetes_resource.secret",
            "kubernetes_secret_v1.owned",
        ),
        (
            "data.kubernetes_secret_v1.lookup",
            "kubernetes_secret_v1.owned",
        ),
        (
            "data.kubernetes_resource.policy",
            "kubernetes_validating_admission_policy_v1.policy",
        ),
    ]
    .map(|(a, b)| (a.into(), b.into()))
    .into();
    for format in ["svg", "html"] {
        let text = render(&plan, format);
        assert_eq!(diagram_edges(&text, "association"), expected);
        let anonymous = anonymized(&plan, format);
        for secret in [
            "PRIVATE_RESPONSE_BODY",
            "PRIVATE_RETURNED_SECRET",
            "PRIVATE_MANAGED_SECRET",
            "PRIVATE_MANIFEST_BODY",
            "PRIVATE_TYPED_SECRET",
        ] {
            assert!(!text.contains(secret) && !anonymous.contains(secret));
        }
        assert!(!anonymous.contains("data.kubernetes_resource.custom"));
    }
}

#[test]
fn planned_reads_respect_masks_and_state_boundaries() {
    let read = data_read(
        "config_map_v1",
        "known",
        json!({"metadata":[{"name":"settings","namespace":"app"}]}),
    );
    let managed = resource(
        "config_map_v1",
        "managed",
        "settings",
        Some("app"),
        json!({}),
    );
    let mut masked = read.clone();
    masked["address"] = json!("data.kubernetes_config_map_v1.masked");
    let mut input = plan(vec![read.clone(), masked, managed.clone()]);
    let resources = input["resource_changes"].as_array().unwrap().iter().map(|r| {
        let mask = if r["address"]=="data.kubernetes_config_map_v1.masked" {json!({"metadata":[{"namespace":true}]})} else {json!({})};
        json!({"address":r["address"],"mode":r["mode"].as_str().unwrap_or("managed"),"type":r["type"],"provider_name":r["provider_name"],"values":r["change"]["after"],"sensitive_values":mask})
    }).collect::<Vec<_>>();
    input["resource_changes"] = json!([]);
    input["planned_values"] = json!({"root_module":{"resources":resources}});
    let expected = [(
        "data.kubernetes_config_map_v1.known".into(),
        "kubernetes_config_map_v1.managed".into(),
    )]
    .into();
    for format in ["svg", "html"] {
        assert_eq!(
            diagram_edges(&render(&input, format), "association"),
            expected
        );
    }
    input["prior_state"] = json!({"values":{"root_module":{"resources":resources}}});
    input["planned_values"]["root_module"]["resources"] = json!([resources[2]]);
    assert_eq!(edges(&input, "association"), expected);
    input["planned_values"]["root_module"]["resources"] = json!([resources[0], resources[2]]);
    input["planned_values"]["root_module"]["resources"][0]["sensitive_values"] =
        json!({"metadata":true});
    assert!(edges(&input, "association").is_empty());
    input["planned_values"]["root_module"]["resources"] = json!([resources[2]]);
    let mut deferred = read.clone();
    deferred["change"]["after_unknown"] = json!({"metadata":true});
    input["resource_changes"] = json!([deferred]);
    assert!(edges(&input, "association").is_empty());
    let dir = tempfile::tempdir().unwrap();
    let mut cli = std::process::Command::new(env!("CARGO_BIN_EXE_planorama"));
    for (state, value) in [("reader", read), ("owner", managed)] {
        let file = dir.path().join(state);
        std::fs::write(&file, serde_json::to_vec(&plan(vec![value])).unwrap()).unwrap();
        cli.args(["--state", &format!("{state}={}", file.display())]);
    }
    let output = cli.args(["--format", "json", "-o", "-"]).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let graph: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(graph["resources"].as_array().unwrap().len(), 2);
    assert!(graph["relationships"].as_array().unwrap().is_empty());
}
