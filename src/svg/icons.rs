use crate::{
    icons::{ResourceIcon, SIZE},
    model::Node,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub(super) fn for_node(_node: &Node) -> Option<ResourceIcon> {
    None
}

fn provider_mark(node: &Node) -> Option<(&'static str, &'static str, &'static str)> {
    let name = node.service_name?;
    let (symbol, bg, fg) = match name {
        "DigitalOcean" => ("circle", "#dbeafe", "#1e40af"),
        "Hetzner Cloud" => ("square", "#ffe4e6", "#9f1239"),
        "Proxmox" => ("diamond", "#ffedd5", "#9a3412"),
        "CloudStack" => ("triangle", "#cffafe", "#155e75"),
        "Vultr" => ("square", "#dbeafe", "#1e40af"),
        "Linode" => ("circle", "#dcfce7", "#166534"),
        "Tailscale" => ("triangle", "#e2e8f0", "#334155"),
        "Vault" => ("diamond", "#fef9c3", "#854d0e"),
        "GitLab" => ("triangle", "#ffedd5", "#9a3412"),
        "Grafana" => ("circle", "#ffedd5", "#9a3412"),
        "MongoDB Atlas" => ("diamond", "#dcfce7", "#166534"),
        "Confluent" => ("triangle", "#dbeafe", "#1e40af"),
        "OCI" => ("circle", "#ffe4e6", "#9f1239"),
        "Docker" => ("square", "#cffafe", "#155e75"),
        "OpenStack" => ("diamond", "#ffe4e6", "#9f1239"),
        "vSphere" => ("circle", "#cffafe", "#155e75"),
        "Alibaba Cloud" => ("square", "#ffedd5", "#9a3412"),
        "GitHub" => ("square", "#e2e8f0", "#334155"),
        "Datadog" => ("diamond", "#ede9fe", "#5b21b6"),
        "Snowflake" => ("diamond", "#dbeafe", "#1e40af"),
        _ => return None,
    };
    Some((symbol, bg, fg))
}

pub(super) fn service_name(node: &Node, right: usize, y: usize, width: usize) -> String {
    let mut svg = String::new();
    if let Some(name) = crate::services::display_name(node) {
        use crate::view::service_label::{FONT_SIZE, LINE_HEIGHT, PADDING, VERTICAL_PADDING};
        let (category, background, foreground) = crate::services::category(node).palette();
        let mark = provider_mark(node);
        let (background, foreground) =
            mark.map_or((background, foreground), |(_, bg, fg)| (bg, fg));
        let lines = crate::view::service_label::lines(name, width);
        let badge_width = crate::view::service_label::width(name, width);
        let x = right.saturating_sub(badge_width);
        write!(svg, r##"<rect data-service-badge="true" data-presentation-padding="{PADDING} {VERTICAL_PADDING}" data-service-category="{category}" data-service-full-name="{}" data-display-name="{}" x="{x}" y="{y}" width="{badge_width}" height="{}" rx="4" fill="{background}"/>"##,
            super::escape(node.service_name.unwrap()), super::escape(name), lines.len() * LINE_HEIGHT + VERTICAL_PADDING * 2).unwrap();
        if let Some((symbol, _, _)) = mark {
            let shape = match symbol {
                "diamond" => "M0 -5L4 0L0 5L-4 0Z",
                "square" => "M-3 -3H3V3H-3Z",
                "triangle" => "M0 -4L4 3H-4Z",
                _ => "M-3.5 0a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0 -7 0",
            };
            write!(svg,r#"<path data-provider-mark="{symbol}" aria-hidden="true" transform="translate({} {})" d="{shape}" fill="{foreground}"/>"#,x+5,y+VERTICAL_PADDING+FONT_SIZE/2+2).unwrap();
        }
        for (index, line) in lines.iter().enumerate() {
            write!(svg, r##"<text data-service-name="true" x="{}" y="{}" font-size="{FONT_SIZE}" font-weight="700" fill="{foreground}" xml:space="preserve">{}</text>"##,
                x + PADDING,
                y + VERTICAL_PADDING + FONT_SIZE + index * LINE_HEIGHT, super::escape(line)).unwrap();
        }
    }
    svg
}

#[cfg(test)]
#[path = "../../tests/unit/svg/icons.rs"]
mod tests;

pub(super) fn definitions(nodes: &[Node]) -> String {
    let used: BTreeMap<_, _> = nodes
        .iter()
        .filter_map(for_node)
        .map(|icon| (icon.id(), icon))
        .collect();
    let mut svg = String::new();
    if !used.is_empty() {
        let notices = used
            .values()
            .map(|icon| icon.notice())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join("\n");
        write!(
            svg,
            "<metadata id=\"planorama-icons-license\">{}</metadata>",
            super::escape(&notices.replace("\r\n", "\n"))
        )
        .unwrap();
    }
    for icon in used.values() {
        svg.push_str(icon.svg());
    }
    svg
}

pub(super) fn render(icon: ResourceIcon, x: usize, y: usize) -> String {
    format!(
        r##"<use href="#{}" x="{x}" y="{y}" width="{SIZE}" height="{SIZE}" aria-hidden="true"/>"##,
        icon.id()
    )
}
