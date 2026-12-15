use std::collections::{HashMap, HashSet, VecDeque};

use petgraph::algo::tarjan_scc;
use petgraph::graph::DiGraph;

use crate::graph::model::{NodeKind, ProjectGraph};

#[derive(Debug, Clone, Default)]
pub struct BlastRadius {
    pub center: usize,
    pub callers: HashSet<usize>,
    pub callees: HashSet<usize>,
}

impl BlastRadius {
    pub fn contains(&self, id: usize) -> bool {
        id == self.center || self.callers.contains(&id) || self.callees.contains(&id)
    }

    pub fn affected_count(&self) -> usize {
        let mut set = HashSet::new();
        set.insert(self.center);
        set.extend(&self.callers);
        set.extend(&self.callees);
        set.len()
    }
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct GraphAudit {
    pub cyclic_nodes: HashSet<usize>,
    pub cyclic_edges: HashSet<(usize, usize)>,
    pub cycle_group_count: usize,
    pub orphan_nodes: HashSet<usize>,
    pub total_unsafe_blocks: usize,
    pub unsafe_file_count: usize,
    pub top_complex_nodes: Vec<(usize, usize, usize)>, // (node_id, loc, complexity)
}

pub fn compute_blast_radius(graph: &ProjectGraph, center: usize, max_hops: usize) -> BlastRadius {
    let mut callers = HashSet::new();
    let mut callees = HashSet::new();

    // Downstream BFS (callees)
    let mut q = VecDeque::new();
    q.push_back((center, 0usize));
    let mut visited_out = HashSet::new();
    visited_out.insert(center);
    while let Some((curr, depth)) = q.pop_front() {
        if depth >= max_hops {
            continue;
        }
        for edge in graph.outgoing_edges(curr) {
            if visited_out.insert(edge.to) {
                callees.insert(edge.to);
                q.push_back((edge.to, depth + 1));
            }
        }
    }

    // Upstream BFS (callers)
    let mut q_in = VecDeque::new();
    q_in.push_back((center, 0usize));
    let mut visited_in = HashSet::new();
    visited_in.insert(center);
    while let Some((curr, depth)) = q_in.pop_front() {
        if depth >= max_hops {
            continue;
        }
        for edge in graph.incoming_edges(curr) {
            if visited_in.insert(edge.from) {
                callers.insert(edge.from);
                q_in.push_back((edge.from, depth + 1));
            }
        }
    }

    BlastRadius {
        center,
        callers,
        callees,
    }
}

pub fn compute_audit(graph: &ProjectGraph) -> GraphAudit {
    let mut dg = DiGraph::<usize, ()>::new();
    let mut indices = Vec::with_capacity(graph.nodes.len());
    for n in &graph.nodes {
        indices.push(dg.add_node(n.id));
    }
    for e in &graph.edges {
        if e.from < indices.len() && e.to < indices.len() {
            dg.add_edge(indices[e.from], indices[e.to], ());
        }
    }

    let sccs = tarjan_scc(&dg);
    let mut cyclic_nodes = HashSet::new();
    let mut node_scc_id: HashMap<usize, usize> = HashMap::new();
    let mut cycle_group_count = 0usize;

    for comp in sccs {
        if comp.len() > 1 {
            let group_id = cycle_group_count;
            cycle_group_count += 1;
            for node_idx in comp {
                let nid = dg[node_idx];
                cyclic_nodes.insert(nid);
                node_scc_id.insert(nid, group_id);
            }
        }
    }

    let mut cyclic_edges = HashSet::new();
    for e in &graph.edges {
        if let (Some(&g_from), Some(&g_to)) = (node_scc_id.get(&e.from), node_scc_id.get(&e.to))
            && g_from == g_to
        {
            cyclic_edges.insert((e.from, e.to));
        }
    }

    let mut orphan_nodes = HashSet::new();
    let mut total_unsafe_blocks = 0usize;
    let mut unsafe_file_count = 0usize;
    let mut top_complex_nodes = Vec::new();

    for node in &graph.nodes {
        if node.kind != NodeKind::Entry && graph.incoming_edges(node.id).is_empty() {
            orphan_nodes.insert(node.id);
        }
        if node.unsafe_count > 0 {
            total_unsafe_blocks += node.unsafe_count;
            unsafe_file_count += 1;
        }
        top_complex_nodes.push((node.id, node.loc, node.complexity));
    }

    top_complex_nodes.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.1.cmp(&a.1)));
    top_complex_nodes.truncate(6);

    GraphAudit {
        cyclic_nodes,
        cyclic_edges,
        cycle_group_count,
        orphan_nodes,
        total_unsafe_blocks,
        unsafe_file_count,
        top_complex_nodes,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use egui::Pos2;

    use super::*;
    use crate::graph::model::{EdgeKind, GraphEdge, GraphNode};

    fn dummy_node(id: usize, kind: NodeKind) -> GraphNode {
        GraphNode {
            id,
            title: format!("n{id}.rs"),
            subtitle: String::new(),
            kind,
            language: crate::parser::SourceLanguage::Rust,
            crate_name: "demo".into(),
            module_path: format!("crate::n{id}"),
            file_path: PathBuf::from(format!("src/n{id}.rs")),
            rel_path: format!("src/n{id}.rs"),
            loc: 50,
            complexity: 5,
            unsafe_count: 0,
            symbols: Vec::new(),
            parse_error: None,
            symlink_target: None,
            pos: Pos2::ZERO,
            pinned: false,
        }
    }

    #[test]
    fn detects_cycles_orphans_and_blast_radius() {
        let mut graph = ProjectGraph {
            root: PathBuf::from("."),
            name: "demo".into(),
            has_rust_cargo: true,
            nodes: vec![
                dummy_node(0, NodeKind::Entry),
                dummy_node(1, NodeKind::File),
                dummy_node(2, NodeKind::File),
                dummy_node(3, NodeKind::File), // orphan
            ],
            edges: vec![
                GraphEdge { from: 0, to: 1, kind: EdgeKind::Import, label: None },
                GraphEdge { from: 1, to: 2, kind: EdgeKind::Import, label: None },
                GraphEdge { from: 2, to: 1, kind: EdgeKind::Import, label: None },
            ],
            incoming_adj: Vec::new(),
            outgoing_adj: Vec::new(),
            crates: Vec::new(),
            trait_impls: Vec::new(),
            path_to_node: HashMap::new(),
            rel_to_node: HashMap::new(),
        };
        graph.rebuild_adjacency();

        let audit = compute_audit(&graph);
        assert_eq!(audit.cycle_group_count, 1);
        assert!(audit.cyclic_nodes.contains(&1));
        assert!(audit.cyclic_nodes.contains(&2));
        assert!(audit.orphan_nodes.contains(&3));
        assert!(!audit.orphan_nodes.contains(&0));

        let blast = compute_blast_radius(&graph, 1, 1);
        assert!(blast.callers.contains(&0));
        assert!(blast.callees.contains(&2));
    }
}
