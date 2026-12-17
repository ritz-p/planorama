use crate::{model::Graph, svg::escape};
use std::{collections::BTreeMap, fmt::Write};

pub(super) fn render<'a>(
    states: impl IntoIterator<Item = (&'a str, &'a Graph)>,
    cross: usize,
    html: bool,
) -> String {
    let mut groups = BTreeMap::new();
    let mut total = 0;
    let mut edges = cross;
    for (state, graph) in states {
        total += graph.nodes.len();
        edges += graph.edges.len();
        for node in &graph.nodes {
            let scope = node.entity.scope.as_ref();
            let account = scope
                .and_then(|s| s.account.as_ref())
                .map(|a| a.as_str())
                .unwrap_or("—");
            let region = if scope.is_some_and(|s| s.global) {
                "global"
            } else {
                scope
                    .and_then(|s| s.region.as_ref())
                    .map(|r| r.0.as_str())
                    .unwrap_or("—")
            };
            let service = node.service_name.unwrap_or(&node.resource_type);
            groups
                .entry((state, account, region, service))
                .or_insert_with(Vec::new)
                .push(node);
        }
    }
    let cols = groups.len().clamp(1, 3);
    let width = (cols * 352 + 32).max(600);
    let height = 112 + groups.len().div_ceil(cols) * 124;
    let hint = if html {
        ""
    } else {
        " · — indicates unavailable scope"
    };
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" role="img" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="system-ui,sans-serif"><title>Architecture overview</title><rect width="100%" height="100%" fill="#f1f5f9"/><text x="24" y="37" font-size="23" font-weight="700" fill="#10273b">Architecture overview</text><text x="24" y="66" font-size="14" fill="#38546a">{total} nodes · {edges} edges omitted{hint}</text>"##
    );
    let mut details = String::new();
    for (i, ((state, account, region, service), members)) in groups.into_iter().enumerate() {
        let count = members.len();
        if html {
            write!(
                details,
                "<template><h2 id=\"group-title\">{}</h2><p>{} · {} / {} · Group size {count}</p><ul>",
                escape(service),
                escape(state),
                escape(account),
                escape(region)
            )
            .unwrap();
            for node in members {
                write!(details, "<li><code>{}</code>", escape(&node.address)).unwrap();
                if let Some(key) = &node.deposed_key {
                    write!(details, " · deposed {}", escape(key)).unwrap();
                }
                write!(details, " · {:?}</li>", node.action).unwrap();
            }
            details.push_str("</ul></template>");
        }
        let x = 24 + i % cols * 352;
        let y = 88 + i / cols * 124;
        write!(svg,r##"<g transform="translate({x} {y})"><rect width="336" height="108" rx="10" fill="#fff" stroke="#cad7e1"/><text x="314" y="37" font-size="22" font-weight="700" text-anchor="end" fill="#0f766e">{count}</text>"##).unwrap();
        let scope = format!("{account} / {region}");
        for (label, limit, y, size) in [
            (service, 21, 36, 17),
            (state, 34, 64, 13),
            (scope.as_str(), 34, 86, 13),
        ] {
            let full = escape(label);
            let mut short = crate::view::text::wrap(label, limit)
                .first()
                .copied()
                .unwrap_or("")
                .to_owned();
            if short.len() < label.len() {
                short.push('…');
            }
            let short = escape(&short);
            write!(svg,r##"<text x="18" y="{y}" font-size="{size}" fill="#15384d"><title>{full}</title>{short}</text>"##).unwrap();
        }
        svg.push_str("</g>");
    }
    svg.push_str("</svg>");
    if html {
        svg.push_str(&details);
        include_str!("overview.html").replace("__OVERVIEW__", &svg)
    } else {
        svg
    }
}
