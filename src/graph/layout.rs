use std::collections::{BTreeMap, HashMap, VecDeque};

use egui::Pos2;

use crate::config::LayoutAlgorithm;
use crate::graph::model::{NodeKind, ProjectGraph};

pub fn apply_layout(graph: &mut ProjectGraph, algorithm: LayoutAlgorithm, card_width: f32) {
    if graph.nodes.is_empty() {
        return;
    }
    match algorithm {
        LayoutAlgorithm::Hierarchical => layout_hierarchical(graph, card_width),
        LayoutAlgorithm::LayeredCrates => layout_layered_crates(graph, card_width),
        LayoutAlgorithm::ForceDirected => layout_force_directed(graph, card_width),
    }
}

fn layout_hierarchical(graph: &mut ProjectGraph, card_width: f32) {
    let n = graph.nodes.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg = vec![0usize; n];
    for e in &graph.edges {
        if e.from < n && e.to < n {
            adj[e.from].push(e.to);
            indeg[e.to] += 1;
        }
    }

    let mut depth: Vec<Option<usize>> = vec![None; n];
    let mut queue = VecDeque::new();

    for (i, node) in graph.nodes.iter().enumerate() {
        if node.kind == NodeKind::Entry || indeg[i] == 0 {
            depth[i] = Some(0);
            queue.push_back(i);
        }
    }

    while let Some(u) = queue.pop_front() {
        let d = depth[u].unwrap_or(0);
        for &v in &adj[u] {
            if depth[v].is_none() {
                depth[v] = Some((d + 1).min(8));
                queue.push_back(v);
            }
        }
    }

    let mut columns: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, d) in depth.into_iter().enumerate() {
        columns.entry(d.unwrap_or(1)).or_default().push(i);
    }

    let col_gap = card_width + 120.0;
    let row_gap = 215.0;

    for (col_idx, (_d, ids)) in columns.into_iter().enumerate() {
        let total_h = (ids.len().saturating_sub(1)) as f32 * row_gap;
        let start_y = -total_h * 0.5;
        for (row_idx, id) in ids.into_iter().enumerate() {
            if !graph.nodes[id].pinned {
                graph.nodes[id].pos = Pos2::new(col_idx as f32 * col_gap, start_y + row_idx as f32 * row_gap);
            }
        }
    }
}

fn layout_layered_crates(graph: &mut ProjectGraph, card_width: f32) {
    let mut by_crate: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for node in &graph.nodes {
        by_crate
            .entry(node.crate_name.clone())
            .or_default()
            .push(node.id);
    }

    let col_gap = card_width + 90.0;
    let row_gap = 215.0;
    let mut y_cursor = 0.0f32;

    for (_crate_name, ids) in by_crate {
        let per_row = ((ids.len() as f32).sqrt().ceil() as usize).clamp(2, 5);
        for (idx, id) in ids.iter().enumerate() {
            let col = idx % per_row;
            let row = idx / per_row;
            if !graph.nodes[*id].pinned {
                graph.nodes[*id].pos = Pos2::new(col as f32 * col_gap, y_cursor + row as f32 * row_gap);
            }
        }
        let rows = (ids.len() + per_row - 1) / per_row;
        y_cursor += rows as f32 * row_gap + 120.0;
    }
}

fn layout_force_directed(graph: &mut ProjectGraph, card_width: f32) {
    // Seed with hierarchical layout so force relaxation starts cleanly
    layout_hierarchical(graph, card_width);

    let n = graph.nodes.len();
    if n <= 1 {
        return;
    }

    let mut positions: Vec<[f32; 2]> = graph
        .nodes
        .iter()
        .map(|node| [node.pos.x, node.pos.y])
        .collect();
    let pinned: Vec<bool> = graph.nodes.iter().map(|node| node.pinned).collect();

    let ideal_len = card_width + 130.0;
    let repulsion = ideal_len * ideal_len * 0.9;
    let attraction = 0.06;
    let iterations = if n > 120 { 35 } else { 70 };

    // Deduplicate undirected pairs for spring forces
    let mut unique_edges: HashMap<(usize, usize), ()> = HashMap::new();
    for e in &graph.edges {
        if e.from < n && e.to < n && e.from != e.to {
            let pair = if e.from < e.to {
                (e.from, e.to)
            } else {
                (e.to, e.from)
            };
            unique_edges.insert(pair, ());
        }
    }
    let edges: Vec<(usize, usize)> = unique_edges.into_keys().collect();

    for iter in 0..iterations {
        let temp = (1.0 - iter as f32 / iterations as f32) * 38.0 + 4.0;
        let mut disp = vec![[0.0f32; 2]; n];

        for i in 0..n {
            for j in (i + 1)..n {
                let dx = positions[i][0] - positions[j][0];
                let dy = positions[i][1] - positions[j][1];
                let dist_sq = (dx * dx + dy * dy).max(16.0);
                let dist = dist_sq.sqrt();
                let force = repulsion / dist_sq;
                let fx = (dx / dist) * force;
                let fy = (dy / dist) * force;
                disp[i][0] += fx;
                disp[i][1] += fy;
                disp[j][0] -= fx;
                disp[j][1] -= fy;
            }
        }

        for &(u, v) in &edges {
            let dx = positions[v][0] - positions[u][0];
            let dy = positions[v][1] - positions[u][1];
            let dist = (dx * dx + dy * dy).sqrt().max(1.0);
            let delta = (dist - ideal_len) * attraction;
            let fx = (dx / dist) * delta;
            let fy = (dy / dist) * delta;
            disp[u][0] += fx;
            disp[u][1] += fy;
            disp[v][0] -= fx;
            disp[v][1] -= fy;
        }

        for i in 0..n {
            if pinned[i] {
                continue;
            }
            let mag = (disp[i][0] * disp[i][0] + disp[i][1] * disp[i][1]).sqrt();
            if mag > 0.001 {
                let step = mag.min(temp);
                positions[i][0] += (disp[i][0] / mag) * step;
                positions[i][1] += (disp[i][1] / mag) * step;
            }
        }
    }

    for (i, node) in graph.nodes.iter_mut().enumerate() {
        if !node.pinned {
            node.pos = Pos2::new(positions[i][0], positions[i][1]);
        }
    }
}
