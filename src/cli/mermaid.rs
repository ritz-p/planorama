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

const STYLES: [(&str, &str, &str); 6] = [
    ("create", "#dcfce7", "#15803d"),
    ("update", "#fef3c7", "#a16207"),
    ("delete", "#fee2e2", "#b91c1c"),
    ("replace", "#ede9fe", "#7e22ce"),
    ("unknown", "#f1f5f9", "#475569"),
    ("unchanged", "#eff6ff", "#1d4ed8"),
];

fn hierarchy(i: usize, rows: &[&Value], parents: &BTreeMap<usize, usize>) -> Vec<String> {
    let mut groups = Vec::new();
    let row = rows[i];
    if let Some(state) = row["identity"]["state"].as_str() {
        groups.push(format!("State {state}"));
    }
    let mut chain = vec![i];
    while let Some(&parent) = parents.get(chain.last().unwrap()) {
        if chain.contains(&parent) {
            break;
        }
        chain.push(parent);
    }
    let mut module_path = Vec::new();
    for &n in chain.iter().rev() {
        if let Some(address) = rows[n]["address"].as_str() {
            let module = crate::model::module_of(address);
            let parts = crate::model::address_parts(module).collect::<Vec<_>>();
            let next = parts.chunks_exact(2).map(|p| p[1]).collect::<Vec<_>>();
            let shared = next
                .iter()
                .zip(&module_path)
                .take_while(|(a, b)| a == b)
                .count();
            for name in &next[shared..] {
                groups.push(format!("Module {name}"));
            }
            module_path = next;
        }
        let kind = match rows[n]["type"].as_str() {
            Some(
                "aws_vpc"
                | "google_compute_network"
                | "azurerm_virtual_network"
                | "digitalocean_vpc"
                | "alicloud_vpc",
            ) => "VPC",
            Some("aws_subnet" | "google_compute_subnetwork" | "azurerm_subnet") => "Subnet",
            _ => continue,
        };
        if let Some(address) = rows[n]["address"].as_str() {
            groups.push(format!("{kind} {address}"));
        }
    }
    groups
}

pub(crate) fn render<'a>(
    resources: impl Iterator<Item = &'a Value>,
    relationships: &[Value],
) -> Result<String, String> {
    let rows = resources.collect::<Vec<_>>();
    let ids: BTreeMap<_, _> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| (row["identity"].to_string(), i))
        .collect();
    let id = |end: &Value| {
        ids.get(&end.to_string())
            .copied()
            .ok_or("missing Mermaid relationship endpoint")
    };
    let mut parents = BTreeMap::new();
    for edge in relationships.iter().filter(|e| e["kind"] == "containment") {
        parents.insert(id(&edge["to"])?, id(&edge["from"])?);
    }
    let mut groups = BTreeMap::new();
    for i in 0..rows.len() {
        groups
            .entry(hierarchy(i, &rows, &parents))
            .or_insert_with(Vec::new)
            .push(i);
    }
    let mut out = String::from("```mermaid\nflowchart LR\n");
    let mut open = Vec::new();
    let mut seq = 0;
    let mut used = std::collections::BTreeSet::new();
    for (path, items) in groups {
        let shared = path.iter().zip(&open).take_while(|(a, b)| a == b).count();
        for _ in shared..open.len() {
            out.push_str("  end\n");
        }
        for name in &path[shared..] {
            writeln!(out, "  subgraph g{seq}[\"{}\"]", label(name)).unwrap();
            seq += 1;
        }
        open = path;
        for i in items {
            let row = rows[i];
            let mut name = String::new();
            if let Some(state) = row["identity"]["state"].as_str() {
                write!(name, "{state}: ").unwrap();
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
                write!(name, " (deposed {key})").unwrap();
            }
            let action = row["action"]
                .as_str()
                .filter(|a| STYLES.iter().any(|(k, _, _)| k == a));
            write!(out, "  n{i}[\"{}\"]", label(&name)).unwrap();
            if let Some(action) = action {
                used.insert(action);
                write!(out, ":::{action}").unwrap();
            }
            out.push('\n');
        }
    }
    for _ in open {
        out.push_str("  end\n");
    }
    for (i, edge) in relationships.iter().enumerate() {
        let arrow = if edge["direction"] == "undirected" {
            "---"
        } else {
            "-->"
        };
        let kind = edge["kind"].as_str().ok_or("missing relationship kind")?;
        writeln!(
            out,
            "  n{} {arrow}|{}| n{}",
            id(&edge["from"])?,
            label(kind),
            id(&edge["to"])?
        )
        .unwrap();
        if let Some(color) = match edge["change"].as_str() {
            Some("added") => Some("#15803d"),
            Some("removed") => Some("#b91c1c"),
            _ => None,
        } {
            writeln!(out, "  linkStyle {i} stroke:{color},stroke-width:3px").unwrap();
        }
    }
    for (key, fill, stroke) in STYLES {
        if used.contains(key) {
            writeln!(
                out,
                "  classDef {key} fill:{fill},stroke:{stroke},color:#111827"
            )
            .unwrap();
        }
    }
    if ids.is_empty() {
        out.push_str("  empty[\"No resources\"]\n");
    }
    out.push_str("```\n");
    Ok(out)
}
