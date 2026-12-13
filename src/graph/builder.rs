use std::collections::{HashMap, HashSet};

use egui::Pos2;

use crate::config::LayoutAlgorithm;
use crate::graph::layout::apply_layout;
use crate::graph::model::{EdgeKind, GraphEdge, GraphNode, NodeKind, ProjectGraph};
use crate::parser::{ParsedWorkspace, SymbolKind};

pub fn build_project_graph(workspace: ParsedWorkspace, layout: LayoutAlgorithm) -> ProjectGraph {
    let mut nodes = Vec::with_capacity(workspace.files.len());
    let mut path_to_node = HashMap::new();
    let mut rel_to_node = HashMap::new();
    let mut mod_to_node: HashMap<(String, String), usize> = HashMap::new();
    let mut symbol_def_map: HashMap<String, Vec<usize>> = HashMap::new();
    let mut trait_impls = Vec::new();

    for (idx, file) in workspace.files.iter().enumerate() {
        let kind = if file.is_entry {
            NodeKind::Entry
        } else if file.rel_path.ends_with("mod.rs") {
            NodeKind::Module
        } else {
            NodeKind::File
        };

        let title = file.rel_path.clone();
        let subtitle = format!("{} • {}", file.crate_name, file.module_path);

        for sym in &file.symbols {
            if matches!(
                sym.kind,
                SymbolKind::Function | SymbolKind::Struct | SymbolKind::Trait
            ) {
                symbol_def_map
                    .entry(sym.name.clone())
                    .or_default()
                    .push(idx);
            }
        }
        trait_impls.extend(file.trait_impls.clone());

        path_to_node.insert(file.path.clone(), idx);
        rel_to_node.insert(file.rel_path.clone(), idx);
        mod_to_node.insert((file.crate_name.clone(), file.module_path.clone()), idx);

        nodes.push(GraphNode {
            id: idx,
            title,
            subtitle,
            kind,
            crate_name: file.crate_name.clone(),
            module_path: file.module_path.clone(),
            file_path: file.path.clone(),
            rel_path: file.rel_path.clone(),
            loc: file.loc,
            complexity: file.complexity,
            unsafe_count: file.unsafe_count,
            symbols: file.symbols.clone(),
            parse_error: file.parse_error.clone(),
            pos: Pos2::ZERO,
            pinned: false,
        });
    }

    let mut edges = Vec::new();
    let mut seen_edges: HashSet<(usize, usize, EdgeKind)> = HashSet::new();

    for (from_idx, file) in workspace.files.iter().enumerate() {
        // 1. Resolve `mod foo;` declarations
        for mod_name in &file.mod_decls {
            let candidate_mod = if file.module_path == "crate" {
                format!("crate::{mod_name}")
            } else {
                format!("{}::{mod_name}", file.module_path)
            };
            if let Some(&to_idx) = mod_to_node.get(&(file.crate_name.clone(), candidate_mod))
                && to_idx != from_idx && seen_edges.insert((from_idx, to_idx, EdgeKind::ModuleDecl))
                {
                    edges.push(GraphEdge {
                        from: from_idx,
                        to: to_idx,
                        kind: EdgeKind::ModuleDecl,
                        label: Some(format!("mod {mod_name}")),
                    });
                }
        }

        // 2. Resolve `use crate::...` and `use super::...` imports
        for use_path in &file.use_paths {
            let normalized = if let Some(rest) = use_path.strip_prefix("super::") {
                let parent = file
                    .module_path
                    .rsplit_once("::")
                    .map(|(p, _)| p)
                    .unwrap_or("crate");
                format!("{parent}::{rest}")
            } else if let Some(rest) = use_path.strip_prefix("self::") {
                format!("{}::{rest}", file.module_path)
            } else {
                use_path.clone()
            };

            // Try longest prefix match against known module paths in the same crate
            let parts: Vec<&str> = normalized.split("::").collect();
            for end in (1..=parts.len()).rev() {
                let prefix = parts[..end].join("::");
                if let Some(&to_idx) = mod_to_node.get(&(file.crate_name.clone(), prefix.clone())) {
                    if to_idx != from_idx && seen_edges.insert((from_idx, to_idx, EdgeKind::Import))
                    {
                        edges.push(GraphEdge {
                            from: from_idx,
                            to: to_idx,
                            kind: EdgeKind::Import,
                            label: None,
                        });
                    }
                    break;
                }
            }
        }

        // 3. Resolve cross-file function call heuristics (unique symbol names to reduce noise)
        let mut call_targets = HashSet::new();
        for sym in &file.symbols {
            for call_name in &sym.calls {
                if let Some(defs) = symbol_def_map.get(call_name)
                    && defs.len() == 1 {
                        let to_idx = defs[0];
                        if to_idx != from_idx {
                            call_targets.insert(to_idx);
                        }
                    }
            }
        }
        for to_idx in call_targets {
            let has_structural = seen_edges.contains(&(from_idx, to_idx, EdgeKind::ModuleDecl))
                || seen_edges.contains(&(from_idx, to_idx, EdgeKind::Import));
            if !has_structural && seen_edges.insert((from_idx, to_idx, EdgeKind::Call)) {
                edges.push(GraphEdge {
                    from: from_idx,
                    to: to_idx,
                    kind: EdgeKind::Call,
                    label: None,
                });
            }
        }
    }

    let mut graph = ProjectGraph {
        root: workspace.root,
        name: workspace.name,
        nodes,
        edges,
        incoming_adj: Vec::new(),
        outgoing_adj: Vec::new(),
        crates: workspace.crates,
        trait_impls,
        path_to_node,
        rel_to_node,
    };
    graph.rebuild_adjacency();

    apply_layout(&mut graph, layout, 270.0);
    graph
}
