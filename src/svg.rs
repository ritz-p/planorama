mod administration;
mod annotations;
mod checks;
mod components;
mod containers;
mod endpoints;
mod entities;
mod icons;
mod identity;
mod legend;
mod logical;
mod occlusion;
mod operations;
mod paths;
mod provenance;
mod references;
mod relationship_index;
mod relationships;
#[cfg(test)]
#[path = "../tests/unit/svg/role_marks.rs"]
mod role_marks_tests;
mod roles;
mod routes;
mod scopes;
mod states;
mod style;
pub(crate) use identity::resource as resource_id;
pub(crate) use states::prefix as state_prefix;
#[cfg(test)]
pub(crate) use states::render_content as render_states_content;
pub(crate) use states::render_report as render_states_report;
pub use states::render_states;
#[cfg(test)]
#[path = "../tests/unit/svg/address_format.rs"]
mod address_format_tests;
#[cfg(test)]
#[path = "../tests/unit/svg/composition.rs"]
mod composition_tests;
#[cfg(test)]
#[path = "../tests/unit/svg.rs"]
mod tests;
#[cfg(test)]
#[path = "../tests/unit/svg/type_headings.rs"]
mod type_heading_tests;

use crate::layout::Layout;
use crate::model::architecture::{Action, EdgeKind, Graph};
use std::fmt::Write;
use style::{color, label, shorten};

const TITLE_FONT_SIZE: usize = 25;

#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AddressFormat {
    #[default]
    Qualified,
    Terraform,
}

#[derive(Clone, Copy)]
pub struct Options {
    pub address_format: AddressFormat,
    pub cloudflare_groups: bool,
    pub hide_relationship_legend: bool,
    pub omit_relationship_legend: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            address_format: AddressFormat::default(),
            cloudflare_groups: false,
            hide_relationship_legend: false,
            omit_relationship_legend: true,
        }
    }
}

impl Options {
    pub(crate) fn relationship_legend(self) -> &'static str {
        if self.omit_relationship_legend {
            "omitted"
        } else if self.hide_relationship_legend {
            "action-colors-only"
        } else {
            "full"
        }
    }
}

impl From<AddressFormat> for Options {
    fn from(address_format: AddressFormat) -> Self {
        Self {
            address_format,
            ..Default::default()
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Content {
    Standard,
    ValueFree,
}

pub(crate) fn escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            c if c >= ' ' || matches!(c, '\n' | '\r' | '\t') => escaped.push(c),
            _ => {}
        }
    }
    escaped
}

#[cfg(test)]
pub(crate) fn render(graph: &Graph, layout: &Layout<'_>) -> String {
    render_with_format(graph, layout, AddressFormat::Qualified)
}

#[cfg(test)]
fn dimensions(graph: &Graph, layout: &Layout<'_>) -> (usize, usize) {
    let index = relationship_index::Index::new(graph, layout);
    Sections::new(graph, layout, &index, AddressFormat::Qualified).dimensions(layout)
}

struct Sections {
    legend: legend::MeasuredLegend,
    annotations: annotations::Area,
    check_height: usize,
    architecture_top_padding: usize,
}

impl Sections {
    fn new(
        graph: &Graph,
        layout: &Layout<'_>,
        index: &relationship_index::Index<'_>,
        options: impl Into<Options>,
    ) -> Self {
        let options = options.into();
        let cards = annotation_cards(
            graph,
            index,
            options.address_format,
            options.cloudflare_groups,
        );
        Self::from_cards(
            graph,
            layout,
            index,
            cards,
            None,
            (!options.omit_relationship_legend).then_some(options.hide_relationship_legend),
        )
    }

    #[cfg(test)]
    fn without_legend(
        graph: &Graph,
        layout: &Layout<'_>,
        index: &relationship_index::Index<'_>,
        address_format: AddressFormat,
        available_width: usize,
    ) -> Self {
        Self::from_cards(
            graph,
            layout,
            index,
            annotation_cards(graph, index, address_format, false),
            Some(available_width),
            None,
        )
    }

    fn from_cards(
        graph: &Graph,
        layout: &Layout<'_>,
        index: &relationship_index::Index<'_>,
        cards: Vec<(&str, style::SectionPalette, Vec<annotations::Card>)>,
        shared_width: Option<usize>,
        hide_relationship_legend: Option<bool>,
    ) -> Self {
        let packing_width = annotations::Area::required_width(
            &cards,
            shared_width.unwrap_or(index.width).max(index.width),
        );
        let legend = if let Some(hide) = hide_relationship_legend {
            legend::MeasuredLegend::from_graphs([graph], packing_width, 148, hide)
        } else {
            legend::MeasuredLegend::empty(packing_width)
        };
        let check_height = if graph.checks.is_empty() { 0 } else { 24 };
        let architecture_top_padding = architecture_top_padding(graph, layout, index);
        let width = packing_width.max(legend.width);
        let width = if shared_width.is_some() {
            width
        } else {
            annotations::Area::single_plan_width(
                &cards,
                width,
                layout.height + architecture_top_padding + check_height + legend.height,
            )
        };
        let annotations = annotations::Area::sections(cards, width);
        Self {
            legend,
            annotations,
            check_height,
            architecture_top_padding,
        }
    }

    fn height(&self) -> usize {
        self.check_height
            + self.legend.height
            + self.annotations.height
            + self.architecture_top_padding
    }

    fn include_frames(&self, scene: &mut crate::layout::diagnostics::Scene, offset: usize) {
        scene.include_frame(self.legend.bounds, offset);
        for bounds in self.annotations.section_bounds() {
            scene.include_frame(bounds, offset + self.legend.height + self.check_height);
        }
    }

    fn dimensions(&self, layout: &Layout<'_>) -> (usize, usize) {
        (
            self.annotations.packing_width.max(self.legend.width),
            layout.height + self.height(),
        )
    }
}

fn architecture_top_padding(
    graph: &Graph,
    layout: &Layout<'_>,
    index: &relationship_index::Index<'_>,
) -> usize {
    const TOP: usize = 160;
    layout
        .bounds
        .iter()
        .zip(&graph.nodes)
        .filter(|(bounds, node)| {
            bounds.width > 0
                && bounds.height > 0
                && node.placement != crate::model::Placement::Logical
        })
        .map(|(bounds, _)| bounds.origin.y)
        .chain(layout.bands.iter().map(|band| band.top))
        .chain(layout.scopes.iter().map(|scope| scope.bounds.origin.y))
        .chain(
            layout
                .paths
                .iter()
                .filter(|path| path.len() >= 2)
                .flatten()
                .map(|point| point.y),
        )
        .chain(layout.junctions.iter().map(|point| point.y))
        .chain(index.marker_bounds().map(|bounds| bounds.origin.y))
        .map(|y| TOP.saturating_sub(y))
        .max()
        .unwrap_or(0)
}

fn annotation_cards(
    graph: &Graph,
    index: &relationship_index::Index<'_>,
    address_format: AddressFormat,
    cloudflare_groups: bool,
) -> Vec<(&'static str, style::SectionPalette, Vec<annotations::Card>)> {
    let mut cards = vec![
        (
            "Logical Resources",
            style::LOGICAL_RESOURCES,
            logical::cards(graph, address_format),
        ),
        (
            "Logical Components",
            style::LOGICAL_COMPONENTS,
            components::cards(graph, address_format),
        ),
        (
            "Relationship Resources",
            style::RELATIONSHIP_RESOURCES,
            index.cards(),
        ),
    ];
    if cloudflare_groups {
        cards.push((
            "Cloudflare administration groups",
            style::LOGICAL_COMPONENTS,
            administration::cards(graph, address_format),
        ));
    }
    cards
}

pub(crate) fn render_with_format(
    graph: &Graph,
    layout: &Layout<'_>,
    options: impl Into<Options>,
) -> String {
    render_content(graph, layout, options, Content::Standard)
}

pub(crate) fn render_content(
    graph: &Graph,
    layout: &Layout<'_>,
    options: impl Into<Options>,
    content: Content,
) -> String {
    render_report(graph, layout, options, content, None)
}

pub(crate) fn render_report(
    graph: &Graph,
    layout: &Layout<'_>,
    options: impl Into<Options>,
    content: Content,
    report: Option<&mut serde_json::Value>,
) -> String {
    let options = options.into();
    let relationship_index =
        relationship_index::Index::with_format(graph, layout, options.address_format);
    let sections = Sections::new(graph, layout, &relationship_index, options);
    if let Some(report) = report {
        let mut scene = crate::layout::diagnostics::Scene::default();
        sections.include_frames(&mut scene, 0);
        scene.add_state(
            graph,
            layout,
            None,
            sections.height(),
            diagnostic_cards(graph, layout),
        );
        let (width, height) = sections.dimensions(layout);
        *report = scene.finish(width, height);
    }
    render_with_index(
        graph,
        layout,
        options,
        &relationship_index,
        &sections,
        content,
    )
}

fn diagnostic_cards(graph: &Graph, layout: &Layout<'_>) -> serde_json::Value {
    let mut cards = serde_json::json!({
        "spatial": layout.bounds.iter().zip(&graph.nodes).filter(|(b, n)| b.width > 0 && b.height > 0 && n.placement != crate::model::Placement::Logical && crate::view::routes::owner(graph, n).is_none()).count(),
        "logical_resources": graph.nodes.iter().filter(|n| n.placement == crate::model::Placement::Logical).count(),
        "logical_groups": logical::group_count(graph),
        "embedded_routes": graph.nodes.iter().enumerate().map(|(i, _)| crate::view::routes::cards(graph, i).into_iter().filter(|card| card.node.is_none_or(|node| node.member_owner.is_none())).count()).sum::<usize>(),
        "logical_components": components::cards(graph, AddressFormat::Qualified).len(),
        "relationship_groups": relationship_index::Index::new(graph, layout).cards().len(),
    });
    let members = graph
        .nodes
        .iter()
        .filter(|node| {
            node.member_owner.is_some() && crate::view::routes::owner(graph, node).is_some()
        })
        .count();
    if members > 0 {
        cards["embedded_members"] = members.into();
    }
    cards
}

fn render_with_index(
    graph: &Graph,
    layout: &Layout<'_>,
    options: Options,
    relationship_index: &relationship_index::Index<'_>,
    sections: &Sections,
    content: Content,
) -> String {
    let address_format = options.address_format;
    let legend_mode = options.relationship_legend();
    let check_offset = sections.check_height;
    let (width, height) = sections.dimensions(layout);
    let membership = components::membership(graph);
    let (description, summary) = relationships::captions(graph);
    let markers = relationships::markers(graph);
    let icon_definitions = icons::definitions(&graph.nodes);
    let occlusion = occlusion::Masks::new(graph, layout);
    let occlusion_definitions = occlusion.definitions(graph, layout);
    let semantic_edges = graph
        .edges
        .iter()
        .any(|edge| edge.kind != EdgeKind::Dependency);
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" role="group" aria-labelledby="title" aria-describedby="description" data-legend-mode="{legend_mode}">
<title id="title">Terraform plan</title>
<desc id="description">{description} Thin solid: dependency. Dashed: association. Thick dotted: connection. Nested boxes: containment. Edge color preserves the Terraform action when available. Neutral badges identify services. Solid legend keys emphasize deletions and replacements.</desc>
<defs>{markers}{icon_definitions}{occlusion_definitions}</defs>
<rect width="100%" height="100%" fill="#ffffff"/>
<g font-family="ui-monospace, SFMono-Regular, Consolas, monospace">
<text x="40" y="45" font-size="{TITLE_FONT_SIZE}" font-weight="700" fill="#0f172a">Terraform plan</text>
<text x="40" y="73" font-size="13" fill="#475569">{summary}</text>
"##,
    );
    svg.push_str(&provenance::metadata(graph, content));
    for (i, action) in [
        Action::Create,
        Action::Update,
        Action::Delete,
        Action::Replace,
        Action::Read,
        Action::Unchanged,
        Action::Other,
    ]
    .iter()
    .enumerate()
    {
        let x = 40 + i * 140;
        let (background, border) = color(*action);
        let count = graph.nodes.iter().filter(|n| n.action == *action).count()
            + graph
                .edges
                .iter()
                .filter(|edge| {
                    edge.change.as_ref().is_some_and(|change| {
                        change.action == *action
                            && !graph
                                .nodes
                                .iter()
                                .any(|n| n.address == change.address && n.deposed_key.is_none())
                    })
                })
                .count();
        let background = if count > 0 && matches!(action, Action::Delete | Action::Replace) {
            border
        } else {
            background
        };
        writeln!(svg, r#"<rect x="{x}" y="100" width="12" height="12" fill="{background}" stroke="{border}"/><text x="{}" y="111" font-size="12" fill="{border}">{} ({count})</text>"#, x + 19, label(*action)).unwrap();
    }
    if graph.status != Default::default() {
        svg.push_str("<g id=\"plan-status\"");
        let flags = [
            ("applyable", graph.status.applyable),
            ("complete", graph.status.complete),
            ("errored", graph.status.errored),
        ];
        for (name, value) in flags {
            if let Some(value) = value {
                write!(svg, " data-plan-{name}=\"{value}\"").unwrap();
            }
        }
        svg.push_str(">\n<text x=\"40\" y=\"137\" font-size=\"12\" fill=\"#475569\">Plan status:");
        for (name, value) in flags {
            let value = match value {
                Some(true) => "true",
                Some(false) => "false",
                None => "unknown",
            };
            write!(svg, " {name}: {value}").unwrap();
        }
        svg.push_str("</text>\n</g>\n");
    }
    let legend_height = sections.legend.height;
    if legend_height != 0 {
        svg.push_str(&sections.legend.render());
        writeln!(svg, "<g transform=\"translate(0 {legend_height})\">").unwrap();
    }
    if check_offset != 0 {
        svg.push_str(&checks::render(&graph.checks));
        svg.push_str("<g transform=\"translate(0 24)\">\n");
    }
    let annotations = &sections.annotations;
    svg.push_str(&annotations.render());
    writeln!(
        svg,
        "<g data-architecture=\"true\" transform=\"translate(0 {})\">",
        annotations.height + sections.architecture_top_padding
    )
    .unwrap();
    for band in &layout.bands {
        let (module, y, h) = (band.label, band.top, band.height);
        writeln!(svg, r##"<rect x="35" y="{y}" width="{}" height="{h}" rx="12" fill="#f8fafc" stroke="#cbd5e1" stroke-dasharray="5 4"/><text x="52" y="{}" font-size="13" font-weight="700" fill="#475569"><title>{}</title>{}</text>"##, relationship_index.width - 70, y + 25, escape(module), escape(&shorten(module, 110))).unwrap();
    }
    svg.push_str(&scopes::render(graph, layout));
    svg.push_str(&containers::boundaries(graph, layout, address_format));
    let value_matches: std::collections::BTreeSet<_> = graph
        .relationships
        .iter()
        .filter(|r| {
            r.provenance
                .iter()
                .any(|p| p.evidence() == crate::model::RelationshipEvidence::ConfiguredValue)
        })
        .map(|r| (&r.from, &r.to, r.kind))
        .collect();
    for (index, (edge, points)) in graph.edges.iter().zip(&layout.paths).enumerate() {
        let relation = match edge.kind {
            EdgeKind::Dependency => " data-edge-kind=\"dependency\"",
            EdgeKind::Association => " data-edge-kind=\"association\"",
            EdgeKind::Subscription => " data-edge-kind=\"subscription\"",
            EdgeKind::EventSource => " data-edge-kind=\"eventsource\"",
            EdgeKind::EventTarget => " data-edge-kind=\"eventtarget\"",
            EdgeKind::Connection => " data-edge-kind=\"connection\"",
            EdgeKind::Containment => " data-edge-kind=\"containment\"",
        };
        let value_match = value_matches.contains(&(
            &graph.nodes[edge.from].entity.id,
            &graph.nodes[edge.to].entity.id,
            edge.kind,
        ));
        let title = relationships::title(graph, edge, semantic_edges, value_match, address_format);
        let mut operation = edge
            .change
            .as_ref()
            .map(|change| operations::attributes(&change.metadata))
            .unwrap_or_default();
        if value_match {
            write!(
                operation,
                " data-evidence=\"{}\"",
                crate::model::RelationshipEvidence::ConfiguredValue.as_str()
            )
            .unwrap();
        }
        let previous = edge
            .change
            .as_ref()
            .and_then(|change| change.previous_address.as_ref())
            .map(|address| format!(" data-previous-address=\"{}\"", escape(address)))
            .unwrap_or_default();
        let source = identity::resource(&graph.nodes[edge.from]);
        let target = identity::resource(&graph.nodes[edge.to]);
        if points.is_empty() {
            writeln!(svg, r#"<g{relation}{previous}{operation} data-source="{source}" data-target="{target}"><title>{title}</title></g>"#).unwrap();
            continue;
        }
        let stroke = if value_match {
            "#8b5cf6"
        } else {
            relationships::stroke(edge)
        };
        let path = paths::rounded(points);
        let style = relationships::style(edge.kind);
        let direction = edge.directionality().as_str();
        let arrow = relationships::arrow(
            edge.directionality(),
            edge.change.as_ref().map(|change| change.action),
        );
        let mask = occlusion.attribute(index);
        let indexed = relationship_index.edge_attributes(index);
        writeln!(svg, r##"<path d="{path}"{relation}{previous}{operation}{indexed} role="img" tabindex="0" data-directionality="{direction}" data-source="{source}" data-target="{target}" fill="none" stroke="{stroke}" {style} stroke-linejoin="round"{arrow}{mask}><title>{title}</title></path>"##).unwrap();
    }
    for (edge, points) in graph.edges.iter().zip(&layout.paths) {
        svg.push_str(&relationships::dlq_reference(graph, edge, points));
    }
    for point in &layout.junctions {
        let members: Vec<_> = graph
            .edges
            .iter()
            .zip(&layout.paths)
            .filter(|(_, path)| path.contains(point))
            .map(|(edge, _)| {
                [
                    identity::resource(&graph.nodes[edge.from]),
                    identity::resource(&graph.nodes[edge.to]),
                ]
            })
            .collect();
        let members = escape(&serde_json::json!(members).to_string());
        let mask = layout
            .paths
            .iter()
            .position(|path| path.contains(point))
            .map(|index| occlusion.attribute(index))
            .unwrap_or_default();
        writeln!(
            svg,
            r##"<circle aria-hidden="true" data-junction-edges="{members}" cx="{}" cy="{}" r="3" fill="{}"{mask}/>"##,
            point.x, point.y, relationships::action_stroke(None)
        )
        .unwrap();
    }
    for (i, node) in graph.nodes.iter().enumerate() {
        if node.placement == crate::model::Placement::Logical
            || crate::view::routes::owner(graph, node).is_some()
        {
            continue;
        }
        let resource_id = identity::resource(node);
        let architecture_id = escape(node.entity.id.as_str());
        let bounds = layout.bounds[i];
        let (x, y) = (bounds.origin.x, bounds.origin.y);
        let card_width = bounds.width;
        let header_height = if node.role != crate::model::ResourceRole::Container
            && layout.containers.contains(&i)
        {
            bounds.height
        } else {
            layout.header_heights[i]
        };
        let inferred = layout.containment.parents[i]
            .is_some_and(|parent| graph.derived_containment(parent, i));
        let background = if node.role != crate::model::ResourceRole::Container
            && layout.containers.contains(&i)
        {
            "none"
        } else {
            containers::background(graph, layout, i)
        };
        let border = color(node.action).1;
        let resource_address = node.resource_address();
        let address = escape(resource_address.terraform());
        let qualified = escape(&resource_address.qualified());
        let selected = match address_format {
            AddressFormat::Qualified => resource_address.qualified(),
            AddressFormat::Terraform => resource_address.terraform().into(),
        };
        let selected_title = escape(&selected);
        let icon = icons::for_node(node);
        let metrics = crate::view::card::measure(node);
        let lines = crate::view::text::wrap_address(&selected, metrics.line_limit);
        let mode = entities::border(node.mode);
        let operation = operations::attributes(&node.metadata);
        let component = membership
            .get(node.address.as_str())
            .map(|id| format!(" data-component-id=\"{}\"", escape(id)))
            .unwrap_or_default();
        let operation_label = operations::label(node.action, &node.metadata);
        let operation_details = escape(&operations::details(&node.metadata));
        let move_details = escape(&operations::move_details(node.previous_address.as_deref()));
        let previous = node
            .previous_address
            .as_ref()
            .map(|address| format!(" data-previous-address=\"{}\"", escape(address)))
            .unwrap_or_default();
        let deposed = node
            .deposed_key
            .as_ref()
            .map(|key| format!(" data-deposed-key=\"{}\"", escape(key)))
            .unwrap_or_default();
        writeln!(
            svg,
            r#"<g id="{resource_id}" data-architecture-id="{architecture_id}" data-qualified-address="{qualified}" data-terraform-address="{address}" role="group" tabindex="0"{deposed}{previous}{operation}{component}><title>{selected_title} — {operation_label}{operation_details}{move_details}</title>"#,
        )
        .unwrap();
        if layout.containers.contains(&i) {
            let close = svg.rfind("><title>").unwrap();
            svg.insert_str(
                close,
                &format!(" data-presentation-header=\"{x} {y} {card_width} {header_height}\""),
            );
        }
        if node.role != crate::model::architecture::ResourceRole::Container
            && !layout.containers.contains(&i)
        {
            let radius = crate::view::geometry::CARD_RADIUS;
            let stroke = crate::view::geometry::CARD_STROKE as f64 / 4.0;
            writeln!(svg, r#"<rect x="{x}" y="{y}" width="{card_width}" height="{header_height}" rx="{radius}" fill="{background}" stroke="{border}" stroke-width="{stroke}"{mode}/>"#).unwrap();
        }
        let named = node.service_name.is_some();
        let heading_offset = if named { 8 } else { 0 };
        svg.push_str(&entities::badge(
            node.mode,
            x + metrics.external_inset,
            y + heading_offset,
        ));
        svg.push_str(&entities::import_badge(
            node,
            x + 12,
            y + 28 + metrics.service_height,
        ));
        let emphasis = if matches!(node.action, Action::Delete | Action::Replace) {
            r#" font-weight="700""#
        } else {
            ""
        };
        let type_heading = crate::view::heading::text(node, false, true);
        for (line, text) in crate::view::heading::lines(&type_heading, metrics.type_line_limit)
            .iter()
            .enumerate()
        {
            writeln!(
                svg,
                r#"<text data-resource-type-heading="true"{emphasis} x="{}" y="{}" font-size="11" fill="{border}" xml:space="preserve">{}</text>"#,
                x + 12,
                y + 20 + heading_offset + line * crate::view::heading::LINE_HEIGHT,
                escape(text)
            )
            .unwrap();
        }
        if let Some(icon) = icon {
            svg.push_str(&icons::render(
                icon,
                x + 12,
                y + 28 + metrics.import_height + metrics.service_height,
            ));
        }
        svg.push_str(&icons::service_name(
            node,
            x + card_width - 8,
            y + 8,
            metrics.service_width,
        ));
        let left = x + metrics.inset;
        let baseline = y + 45 + metrics.import_height + metrics.service_height;
        let name = crate::model::address_parts(resource_address.local())
            .last()
            .unwrap_or_default();
        let show_name = !inferred && !name.is_empty() && name != selected;
        if show_name {
            let limit = metrics.line_limit * 8 / 10;
            let title = if crate::view::text::width(name) > limit {
                format!(
                    "{}…",
                    crate::view::text::wrap(name, limit.saturating_sub(2).max(1))[0]
                )
            } else {
                name.to_owned()
            };
            writeln!(svg, r##"<text data-resource-name="true" x="{left}" y="{baseline}" font-size="15" font-weight="700" fill="#0f172a" xml:space="preserve">{}</text>"##, escape(&title)).unwrap();
        }
        let (size, offset, step) = match (show_name, lines.len()) {
            (false, _) => (13, 0, 20),
            (true, 1) => (12, 19, 0),
            (true, _) => (11, 14, 13),
        };
        svg.push_str(r#"<g data-resource-address="true">"#);
        for (line, text) in lines.iter().enumerate() {
            writeln!(svg, r##"<text x="{left}" y="{}" font-size="{size}" fill="#334155" xml:space="preserve">{}</text>"##, baseline + offset + line * step, escape(text)).unwrap();
        }
        svg.push_str("</g>");
        if let Some(previous) = &node.previous_address {
            let (annotation, _) = operations::moved_from(
                previous,
                x + 12,
                y + metrics.previous_y,
                metrics.previous_line_limit,
            );
            svg.push_str(&annotation);
        }
        if let Some(target) = crate::view::scope::target(node) {
            for (line, text) in crate::view::text::wrap(&target, metrics.previous_line_limit)
                .iter()
                .enumerate()
            {
                writeln!(svg, r##"<text data-deployment-target="true" x="{}" y="{}" font-size="11" fill="#334155" xml:space="preserve">{}</text>"##, x + 12, y + metrics.target_y + line * 18, escape(text)).unwrap();
            }
        }
        svg.push_str(&references::render(
            graph,
            node,
            x + 12,
            y + metrics.references_y,
            card_width - 24,
            address_format,
        ));
        svg.push_str(&routes::render(
            graph,
            layout,
            i,
            crate::layout::Point {
                x: x + 12,
                y: y + metrics.routes_y,
            },
            relationship_index,
            content,
            address_format,
        ));
        let role = roles::annotation(node.role, &node.module);
        let footer = match role.is_empty() {
            false => role,
            true if !layout.containers.is_empty() => escape(&shorten(&node.module, 43)),
            true => String::new(),
        };
        if !footer.is_empty() {
            writeln!(svg, r##"<text x="{}" y="{}" font-size="10" fill="#64748b"{}><title>{}</title>{footer}</text>"##, x + 12, y + header_height - 12, roles::attributes(node.role), escape(&node.module)).unwrap();
        }
        if inferred {
            writeln!(svg, r##"<text x="{}" y="{}" font-size="10" fill="#64748b" data-placement="inferred">inferred placement</text>"##, x + 12, y + header_height - 30).unwrap();
        }
        svg.push_str("</g>\n");
    }
    if graph.nodes.is_empty() {
        svg.push_str("<text x=\"40\" y=\"185\" font-size=\"16\" fill=\"#64748b\">No resources to display.</text>\n");
    }
    svg.push_str(&endpoints::render(graph, layout));
    svg.push_str(&relationship_index.markers());
    svg.push_str("</g>\n");
    if check_offset != 0 {
        svg.push_str("</g>\n");
    }
    if legend_height != 0 {
        svg.push_str("</g>\n");
    }
    svg.push_str("</g>\n</svg>\n");
    svg
}

pub(crate) use states::render_step as render_states_step;
