use std::collections::HashMap;
use std::path::PathBuf;

use egui::Pos2;

use crate::parser::{CrateInfo, ParsedSymbol, TraitImplInfo};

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
}

impl EdgeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::ModuleDecl => "mod",
            Self::Import => "use",
            Self::Call => "call",
            Self::TraitImpl => "impl",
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
    pub crate_name: String,
    pub module_path: String,
    pub file_path: PathBuf,
    pub rel_path: String,
    pub loc: usize,
    pub complexity: usize,
    pub unsafe_count: usize,
    pub symbols: Vec<ParsedSymbol>,
    pub parse_error: Option<String>,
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
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
    pub crates: Vec<CrateInfo>,
    pub trait_impls: Vec<TraitImplInfo>,
    pub path_to_node: HashMap<PathBuf, usize>,
    pub rel_to_node: HashMap<String, usize>,
}

impl ProjectGraph {
    pub fn incoming_edges(&self, node_id: usize) -> Vec<&GraphEdge> {
        self.edges.iter().filter(|e| e.to == node_id).collect()
    }

    pub fn outgoing_edges(&self, node_id: usize) -> Vec<&GraphEdge> {
        self.edges.iter().filter(|e| e.from == node_id).collect()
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
}
