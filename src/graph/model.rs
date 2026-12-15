use std::collections::HashMap;
use std::path::PathBuf;

use egui::Pos2;

use crate::parser::{CrateInfo, ParsedSymbol, SourceLanguage, TraitImplInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub enum NodeKind {
    Entry,
    Crate,
    Module,
    File,
}

impl NodeKind {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Entry => "ENTRY",
            Self::Crate => "CRATE",
            Self::Module => "MOD",
            Self::File => "FILE",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(dead_code)]
pub enum EdgeKind {
    ModuleDecl,
    Import,
    Call,
    TraitImpl,
    FfiBinding,
    Symlink,
    PrDiff,
}

impl EdgeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::ModuleDecl => "mod",
            Self::Import => "use",
            Self::Call => "call",
            Self::TraitImpl => "impl",
            Self::FfiBinding => "ffi",
            Self::Symlink => "symlink",
            Self::PrDiff => "pr-diff",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct GraphNode {
    pub id: usize,
    pub title: String,
    pub subtitle: String,
    pub kind: NodeKind,
    pub language: SourceLanguage,
    pub crate_name: String,
    pub module_path: String,
    pub file_path: PathBuf,
    pub rel_path: String,
    pub loc: usize,
    pub complexity: usize,
    pub unsafe_count: usize,
    pub symbols: Vec<ParsedSymbol>,
    pub parse_error: Option<String>,
    pub symlink_target: Option<String>,
    pub pos: Pos2,
    pub pinned: bool,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct GraphEdge {
    pub from: usize,
    pub to: usize,
    pub kind: EdgeKind,
    pub label: Option<String>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ProjectGraph {
    pub root: PathBuf,
    pub name: String,
    pub has_rust_cargo: bool,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub incoming_adj: Vec<Vec<usize>>,
    pub outgoing_adj: Vec<Vec<usize>>,
    pub crates: Vec<CrateInfo>,
    pub trait_impls: Vec<TraitImplInfo>,
    pub path_to_node: HashMap<PathBuf, usize>,
    pub rel_to_node: HashMap<String, usize>,
}

impl ProjectGraph {
    pub fn rebuild_adjacency(&mut self) {
        let n = self.nodes.len();
        self.incoming_adj = vec![Vec::new(); n];
        self.outgoing_adj = vec![Vec::new(); n];
        for (ei, e) in self.edges.iter().enumerate() {
            if e.from < n && e.to < n {
                self.outgoing_adj[e.from].push(ei);
                self.incoming_adj[e.to].push(ei);
            }
        }
    }

    pub fn incoming_edges(&self, node_id: usize) -> Vec<&GraphEdge> {
        if let Some(indices) = self.incoming_adj.get(node_id) {
            indices
                .iter()
                .filter_map(|&ei| self.edges.get(ei))
                .collect()
        } else {
            self.edges.iter().filter(|e| e.to == node_id).collect()
        }
    }

    pub fn outgoing_edges(&self, node_id: usize) -> Vec<&GraphEdge> {
        if let Some(indices) = self.outgoing_adj.get(node_id) {
            indices
                .iter()
                .filter_map(|&ei| self.edges.get(ei))
                .collect()
        } else {
            self.edges.iter().filter(|e| e.from == node_id).collect()
        }
    }

    pub fn node_by_id(&self, id: usize) -> Option<&GraphNode> {
        self.nodes.get(id)
    }

    pub fn node_by_rel(&self, rel: &str) -> Option<&GraphNode> {
        self.rel_to_node.get(rel).and_then(|&i| self.nodes.get(i))
    }

    pub fn workspace_crate_count(&self) -> usize {
        self.crates.iter().filter(|c| c.is_workspace_member).count()
    }

    /// Returns distinct languages present in this project sorted by file count descending.
    pub fn language_summary(&self) -> Vec<(SourceLanguage, usize)> {
        let mut counts: HashMap<SourceLanguage, usize> = HashMap::new();
        for n in &self.nodes {
            *counts.entry(n.language).or_insert(0) += 1;
        }
        let mut list: Vec<(SourceLanguage, usize)> = counts.into_iter().collect();
        list.sort_by_key(|a| std::cmp::Reverse(a.1));
        list
    }
}
