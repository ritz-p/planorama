use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write;

fn label(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | ' ' | '.' | '_' | '-' | ':' | '/' => out.push(ch),
            '"' | '[' | ']' | '(' | ')' | ',' | '=' | '@' => {
                write!(out, "#{};", ch as u32).unwrap()
            }
            c if c.is_alphanumeric() => out.push(c),
            c => write!(out, "U+{:04X}", c as u32).unwrap(),
        }
    }
    out
}

pub(super) fn render<'a>(
    resources: impl Iterator<Item = &'a Value>,
    relationships: &[Value],
) -> Result<String, String> {
    let mut ids = BTreeMap::new();
    let mut out = String::from("```mermaid\nflowchart LR\n");
    for (i, row) in resources.enumerate() {
        let identity = &row["identity"];
        ids.insert(identity.to_string(), i);
        let mut name = String::new();
        if let Some(state) = identity["state"].as_str() {
            write!(name, "{state}: ").unwrap()
        }
        if let Some(address) = row["address"].as_str() {
            name.push_str(address);
        } else {
            write!(
                name,
                "{} (component {})",
                row["type"].as_str().unwrap_or("Resource"),
                i + 1
            )
            .unwrap();
        }
        if let Some(key) = row["deposed"].as_str() {
            write!(name, " (deposed {key})").unwrap()
        }
        writeln!(out, "  n{i}[\"{}\"]", label(&name)).unwrap();
    }
    for edge in relationships {
        let id = |end: &str| {
            ids.get(&edge[end].to_string())
                .ok_or("missing Mermaid relationship endpoint")
        };
        let arrow = if edge["direction"] == "undirected" {
            "---"
        } else {
            "-->"
        };
        let kind = edge["kind"].as_str().ok_or("missing relationship kind")?;
        writeln!(
            out,
            "  n{} {arrow}|{}| n{}",
            id("from")?,
            label(kind),
            id("to")?
        )
        .unwrap();
    }
    if ids.is_empty() {
        out.push_str("  empty[\"No resources\"]\n");
    }
    out.push_str("```\n");
    Ok(out)
}
