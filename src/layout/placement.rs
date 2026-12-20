use super::{Band, Point};
use crate::model::architecture::Graph;
use std::collections::BTreeMap;
mod expanded;
use expanded::Expanded;

#[cfg(test)]
#[path = "../../tests/unit/layout/placement.rs"]
mod tests;

const COLUMN_STEP: usize = 420;
const ROW_STEP: usize = 144;

pub(super) struct Placement<'a> {
    pub height: usize,
    pub positions: Vec<Point>,
    pub bands: Vec<Band<'a>>,
    pub channels: Vec<usize>,
}

struct Group<'a> {
    label: &'a str,
    columns: Vec<Vec<usize>>,
    top: usize,
    rows: usize,
    height: usize,
}

fn order_tree_by_leaves(group: &mut Group<'_>, expanded: &Expanded<'_>) {
    let columns = &mut group.columns;
    if columns.len() < 3 || columns[0].len() != 1 {
        return;
    }
    let last = columns.len() - 1;
    for (node, vertex) in expanded.vertices.iter().enumerate() {
        if vertex.resource.is_none()
            || expanded.incoming[node].len() != usize::from(vertex.rank != 0)
            || expanded.outgoing[node].is_empty() != (vertex.rank == last)
            || expanded.outgoing[node]
                .iter()
                .any(|&child| expanded.vertices[child].rank != vertex.rank + 1)
        {
            return;
        }
    }
    let mut first_leaf = (0..expanded.vertices.len()).collect::<Vec<_>>();
    for column in columns[1..last].iter_mut().rev() {
        for &node in column.iter() {
            if let Some(first) = expanded.outgoing[node]
                .iter()
                .map(|&child| first_leaf[child])
                .min()
            {
                first_leaf[node] = first;
            }
        }
        column.sort_by_key(|&node| first_leaf[node]);
    }
}

fn update_positions(
    groups: &mut [Group<'_>],
    positions: &mut [Point],
    heights: &[usize],
    column_step: usize,
    row_gap: usize,
) -> (usize, Vec<usize>) {
    let mut top = 160;
    let mut channels = Vec::new();
    for group in groups {
        group.top = top;
        let mut offset = 0;
        for row in 0..group.rows {
            channels.push(top + 32 + offset);
            let mut height = super::NODE_HEIGHT;
            for (column, members) in group.columns.iter().enumerate() {
                if let Some(&node) = members.get(row) {
                    positions[node] = Point {
                        x: 60 + column * column_step,
                        y: top + 48 + offset,
                    };
                    height = height.max(heights[node]);
                }
            }
            offset += height + row_gap;
        }
        channels.push(top + 32 + offset);
        group.height = offset + 56;
        top += offset + 80;
    }
    (top, channels)
}
#[cfg(test)]
pub(super) fn place<'a>(graph: &'a Graph, ranks: &[usize]) -> Placement<'a> {
    place_with_heights(
        graph,
        &mut ranks.to_vec(),
        &vec![super::NODE_HEIGHT; graph.nodes.len()],
    )
}

pub(super) fn place_with_heights<'a>(
    graph: &'a Graph,
    ranks: &mut [usize],
    heights: &[usize],
) -> Placement<'a> {
    let expanded = Expanded::new(graph, ranks);
    let heights: Vec<_> = expanded
        .vertices
        .iter()
        .map(|vertex| {
            vertex
                .resource
                .map_or(super::NODE_HEIGHT, |node| heights[node])
        })
        .collect();
    let row_gap = (ROW_STEP - super::NODE_HEIGHT).max(super::relationship_markers::padding(graph));
    let column_step = COLUMN_STEP.max(
        graph
            .nodes
            .iter()
            .map(crate::view::card::width)
            .max()
            .unwrap_or(super::NODE_WIDTH)
            + super::relationship_markers::padding(graph),
    );
    let columns = ranks.iter().max().copied().unwrap_or(0) + 1;
    let mut modules = BTreeMap::new();
    for (node, vertex) in expanded.vertices.iter().enumerate() {
        modules
            .entry(vertex.module)
            .or_insert_with(|| vec![Vec::new(); columns])[vertex.rank]
            .push(node);
    }
    let mut groups: Vec<_> = modules
        .into_iter()
        .map(|(label, columns)| Group {
            rows: columns.iter().map(Vec::len).max().unwrap_or(0),
            label,
            columns,
            top: 0,
            height: 0,
        })
        .collect();
    groups.sort_by_key(|g| (g.label != "root", g.label));
    if let [group] = groups.as_mut_slice() {
        order_tree_by_leaves(group, &expanded);
    }
    let mut positions = vec![Point { x: 0, y: 0 }; expanded.vertices.len()];
    update_positions(&mut groups, &mut positions, &heights, column_step, row_gap);
    for sweep in 0..6 {
        let forward = sweep % 2 == 0;
        for step in 0..columns {
            let (rank, neighbors) = match forward {
                true => (step, &expanded.incoming),
                false => (columns - step - 1, &expanded.outgoing),
            };
            for group in &mut groups {
                group.columns[rank].sort_by_cached_key(|&node| {
                    let ys: Vec<_> = neighbors[node]
                        .iter()
                        .copied()
                        .filter(|&other| match forward {
                            true => expanded.vertices[other].rank < rank,
                            false => expanded.vertices[other].rank > rank,
                        })
                        .map(|other| positions[other].y as u64)
                        .collect();
                    match ys.as_slice() {
                        [] => positions[node].y as u64 * 1024,
                        ys => ys.iter().sum::<u64>() * 1024 / ys.len() as u64,
                    }
                });
            }
            update_positions(&mut groups, &mut positions, &heights, column_step, row_gap);
        }
    }

    if graph.edges.is_empty() && columns == 1 {
        for group in &mut groups {
            if group.rows < 8 {
                continue;
            }
            let nodes = &group.columns[0];
            let total_height = nodes
                .iter()
                .map(|&node| heights[node].max(super::NODE_HEIGHT) + row_gap)
                .sum::<usize>();
            if group.rows < 16 && total_height < column_step.saturating_mul(5).div_ceil(2) {
                continue;
            }
            let wrap = (total_height.saturating_mul(4) / 3 / column_step)
                .isqrt()
                .clamp(2, group.rows);
            let wrap = if wrap >= 5 {
                wrap.next_multiple_of(2).min(group.rows)
            } else {
                wrap
            };
            group.rows = group.rows.div_ceil(wrap);
            let mut wrapped = vec![Vec::with_capacity(group.rows); wrap];
            for (index, &node) in nodes.iter().enumerate() {
                let column = index % wrap;
                wrapped[column].push(node);
                if let Some(resource) = expanded.vertices[node].resource {
                    ranks[resource] = column;
                }
            }
            group.columns = wrapped;
        }
    }
    let (top, channels) =
        update_positions(&mut groups, &mut positions, &heights, column_step, row_gap);
    let mut resource_positions = vec![Point { x: 0, y: 0 }; graph.nodes.len()];
    for (vertex, position) in expanded.vertices.iter().zip(positions) {
        if let Some(resource) = vertex.resource {
            resource_positions[resource] = position;
        }
    }
    Placement {
        height: (top + 40).max(300),
        positions: resource_positions,
        channels,
        bands: groups
            .into_iter()
            .map(|g| Band {
                label: g.label,
                top: g.top,
                height: g.height,
            })
            .collect(),
    }
}
