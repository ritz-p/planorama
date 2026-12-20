use super::{Snapshot, StateId, compare, markdown, snapshot};
use serde_json::json;
use std::collections::BTreeSet;
use std::path::Path;

fn read(path: &str) -> Result<Snapshot, String> {
    snapshot(&[(StateId::new("default")?, path.to_owned())], &[], false)
        .map_err(|err| err.message())
}

pub(super) fn report(
    inputs: &[(StateId, String)],
    output: &Path,
    anonymous: bool,
    as_markdown: bool,
) -> Result<(Vec<u8>, u8), String> {
    let mut seen = BTreeSet::new();
    for (id, path) in inputs {
        if !seen.insert(id) || path.is_empty() || path == "-" {
            return Err("each environment requires a unique ID and file path".into());
        }
        crate::cli::states::protect_input(path, output)?;
    }
    if inputs.len() < 2 {
        return Err("expected at least two --environment ID=PATH arguments".into());
    }
    let label = |index: usize| {
        if anonymous {
            format!("environment-{}", index + 1)
        } else {
            inputs[index].0.as_str().to_owned()
        }
    };
    let base = label(0);
    let before = read(&inputs[0].1)?;
    let mut comparisons = Vec::new();
    let mut summary = format!(
        "# Environment comparison\n\nBaseline: `{base}`\n\n| Environment | Added | Removed | Changed | Unknown | Links added | Links removed |\n|---|---:|---:|---:|---:|---:|---:|\n"
    );
    let mut details = String::new();
    let mut status = 0;
    for (index, (_, path)) in inputs.iter().enumerate().skip(1) {
        let name = label(index);
        let after = read(path)?;
        let diff = compare(&before, &after);
        if status != 1 && diff.exit_code() != 0 {
            status = diff.exit_code();
        }
        let names = anonymous.then(|| diff.pseudonyms(&before, &after));
        if as_markdown {
            summary.push_str(&format!(
                "| `{name}` | {} | {} | {} | {} | {} | {} |\n",
                diff.added.len(),
                diff.removed.len(),
                diff.changed.len(),
                diff.unknown.len(),
                diff.added_links.len(),
                diff.removed_links.len()
            ));
            let report = markdown::render(&diff, &names, &before, &after);
            details.push_str(&format!("\n## `{base}` → `{name}`\n"));
            for line in report.lines().skip(1) {
                if line.starts_with("## ") {
                    details.push('#');
                }
                details.push_str(line);
                details.push('\n');
            }
        } else {
            comparisons.push(json!({"environment":name,"diff":diff.json(&names)}));
        }
    }
    let bytes = if as_markdown {
        (summary + &details).into_bytes()
    } else {
        serde_json::to_vec_pretty(
            &json!({"schema_version":1,"baseline":base,"comparisons":comparisons}),
        )
        .map_err(|e| e.to_string())?
    };
    Ok((bytes, status))
}
