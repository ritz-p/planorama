use super::{cli, support::run_with_args};
use serde_json::{Value, json};
use std::fs;

fn export(value: &Value, format: &str) -> String {
    let result = run_with_args(value.to_string().as_bytes(), &["--format", format]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let out = String::from_utf8(result.stdout).unwrap();
    assert!(!out.contains("PRIVATE"));
    out
}

fn raw() -> Value {
    json!({"version":4,"terraform_version":"1.17.3","outputs":{"result":{"value":"PRIVATE"}},
    "resources":[
        {"mode":"managed","type":"terraform_data","name":"source","provider":"provider[\"terraform.io/builtin/terraform\"]",
        "instances":[{"attributes":{"id":"PRIVATE"}}]},
        {"mode":"data","module":"module.app[0]","type":"aws_ami","name":"image","provider":"provider[\"registry.terraform.io/hashicorp/aws\"].west",
         "instances":[{"index_key":"web.a","dependencies":["terraform_data.source"],"attributes":{"secret":"PRIVATE"},"private":"PRIVATE"}]}
    ]})
}

#[test]
fn state_forms_agree_on_identity_and_dependencies() {
    let shown = json!({"format_version":"1.0","values":{"outputs":{"key":{"value":"PRIVATE"}},"root_module":{
        "resources":[{"address":"terraform_data.source","mode":"managed","type":"terraform_data","provider_name":"terraform.io/builtin/terraform","values":{"id":"PRIVATE"}}],
        "child_modules":[{"address":"module.app[0]","resources":[{"address":"module.app[0].data.aws_ami.image[\"web.a\"]","type":"aws_ami","mode":"data","provider_name":"registry.terraform.io/hashicorp/aws","depends_on":["terraform_data.source"],"values":{"token":"PRIVATE"}}]}]
    }}});
    for format in ["json", "svg", "html", "mermaid"] {
        assert_eq!(export(&raw(), format), export(&shown, format));
    }
    let doc: Value = serde_json::from_str(&export(&raw(), "json")).unwrap();
    assert_eq!(doc["resources"].as_array().unwrap().len(), 2);
    let links = doc["relationships"].as_array().unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0]["kind"], "dependency");
    let source = doc["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["address"] == "terraform_data.source")
        .unwrap();
    assert_eq!(links[0]["from"], source["identity"]);
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a"), raw().to_string()).unwrap();
    fs::write(dir.path().join("b"), shown.to_string()).unwrap();
    let diff = cli()
        .current_dir(dir.path())
        .args(["diff", "a", "b", "--detailed-exitcode"])
        .output()
        .unwrap();
    assert_eq!(diff.status.code(), Some(0));
}

#[test]
fn state_preserves_deposed_objects_and_skips_ambiguous_sources() {
    let mut value = raw();
    value["resources"][0]["instances"] =
        json!([{"index_key":0},{"index_key":1},{"index_key":1,"deposed":"deadbeef"}]);
    let doc: Value = serde_json::from_str(&export(&value, "json")).unwrap();
    assert_eq!(doc["resources"].as_array().unwrap().len(), 4);
    assert!(
        doc["resources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["deposed"] == "deadbeef")
    );
    assert_eq!(doc["relationships"], json!([]));
    value["resources"][1]["instances"][0]["dependencies"] = json!(["terraform_data.source[1]"]);
    let doc: Value = serde_json::from_str(&export(&value, "json")).unwrap();
    assert_eq!(doc["relationships"].as_array().unwrap().len(), 1);
    for bad in [
        json!({"version":3,"resources":[]}),
        json!({"format_version":"2.0","values":{"root_module":{}}}),
        json!({"version":4,"resources":[{"type":"PRIVATE","mode":"managed","name":"x","instances":[{"index_key":true}]}]}),
        json!({"format_version":"1.0","values":{"root_module":{"resources":false}}}),
    ] {
        let result = run_with_args(bad.to_string().as_bytes(), &[]);
        assert!(!result.status.success());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("PRIVATE"));
    }
}

#[test]
fn state_dependency_uses_only_recorded_module_keys() {
    let mut value = raw();
    value["resources"][0]["module"] = json!("module.app[1]");
    value["resources"][1]["instances"][0]["dependencies"] =
        json!(["module.app.terraform_data.source"]);
    let count = |v: &Value| {
        let doc: Value = serde_json::from_str(&export(v, "json")).unwrap();
        doc["relationships"].as_array().unwrap().len()
    };
    assert_eq!(count(&value), 1);
    let mut other = value["resources"][0].clone();
    other["module"] = json!("module.app[0]");
    value["resources"].as_array_mut().unwrap().push(other);
    assert_eq!(count(&value), 0);
    value["resources"][1]["instances"][0]["dependencies"] =
        json!(["module.app[1].terraform_data.source"]);
    assert_eq!(count(&value), 1);
    value["resources"][1]["instances"][0]["dependencies"] =
        json!(["module.app[2].terraform_data.source"]);
    assert_eq!(count(&value), 0);
}

#[test]
fn fenced_mermaid_preserves_topology_and_escapes_labels() {
    let mut value = raw();
    value["resources"][1]["instances"][0]["index_key"] = json!("x\"]\n```\nclick n0 <script>%%");
    let md = export(&value, "mermaid");
    assert!(md.starts_with("```mermaid\nflowchart LR\n"));
    assert_eq!(md.matches("```").count(), 2);
    assert_eq!(md.lines().count(), 6);
    assert!(md.contains("-->|dependency|") && !md.contains('<') && !md.contains("%%"));
    assert_eq!(md, export(&value, "mermaid"));
    let plan: Value = serde_json::from_str(include_str!("../../examples/plan.json")).unwrap();
    assert!(export(&plan, "mermaid").contains("-->|containment|"));
    let empty = export(&json!({"version":4,"resources":[]}), "mermaid");
    assert!(empty.contains("No resources"));
    assert_eq!(empty, export(&json!({"format_version":"1.0"}), "mermaid"));
}

#[test]
fn named_mermaid_is_anonymous_and_supports_config_output() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("state.json"), raw().to_string()).unwrap();
    fs::write(
        dir.path().join("settings.toml"),
        "[generation]\nformat = 'mermaid'",
    )
    .unwrap();
    let run = |extra: &[&str]| {
        cli()
            .current_dir(dir.path())
            .args([
                "--config",
                "settings.toml",
                "--state",
                "dev=state.json",
                "--state",
                "prod=state.json",
            ])
            .args(extra)
            .output()
            .unwrap()
    };
    let result = run(&[]);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let text = fs::read_to_string(dir.path().join("diagram.md")).unwrap();
    assert!(
        text.contains("dev: ")
            && text.contains("prod: ")
            && text.matches("-->|dependency|").count() == 2
    );
    let hidden = run(&["--anonymize", "-o", "-"]);
    assert!(hidden.status.success());
    let md = String::from_utf8(hidden.stdout).unwrap();
    assert!(
        md.contains("dependency")
            && !md.contains("web.a")
            && !md.contains("terraform_data.source")
            && !md.contains("prod: "),
        "{md}"
    );
    assert!(!run(&["--layout-diagnostics"]).status.success());
    assert!(!run(&["-o", "state.json"]).status.success());
}
