use std::path::PathBuf;

use crate::graph::model::ProjectGraph;
use crate::parser::SymbolKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchCategory {
    All,
    Files,
    Functions,
    Structs,
    Crates,
    Traits,
}

impl SearchCategory {
    pub fn all() -> &'static [Self] {
        &[
            Self::All,
            Self::Files,
            Self::Functions,
            Self::Structs,
            Self::Crates,
            Self::Traits,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Files => "Files",
            Self::Functions => "Functions",
            Self::Structs => "Structs",
            Self::Crates => "Crates",
            Self::Traits => "Traits",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchResult {
    pub label: String,
    pub detail: String,
    pub badge: &'static str,
    pub node_id: Option<usize>,
    pub file_path: Option<PathBuf>,
    pub line: Option<usize>,
    pub score: i32,
}

fn fuzzy_score_lower(q: &str, candidate: &str) -> Option<i32> {
    if q.is_empty() {
        return Some(100);
    }
    let c = candidate.to_lowercase();
    if c == q {
        return Some(1000);
    }
    if c.starts_with(q) {
        return Some(850 - c.len() as i32);
    }
    if let Some(pos) = c.find(q) {
        return Some(650 - pos as i32 * 4 - c.len() as i32);
    }
    // Subsequence match
    let mut score = 200;
    let mut q_chars = q.chars().peekable();
    let mut prev_matched = false;
    for ch in c.chars() {
        if let Some(&qc) = q_chars.peek() {
            if ch == qc {
                q_chars.next();
                score += if prev_matched { 18 } else { 8 };
                prev_matched = true;
            } else {
                prev_matched = false;
            }
        }
    }
    if q_chars.peek().is_none() {
        Some(score - c.len() as i32)
    } else {
        None
    }
}

pub fn fuzzy_search(
    graph: &ProjectGraph,
    query: &str,
    category: SearchCategory,
    limit: usize,
) -> Vec<SearchResult> {
    let q = query.trim().to_lowercase();
    let empty_q = q.is_empty();
    let max_candidates = if empty_q { limit } else { (limit * 24).max(256) };
    let mut results = Vec::with_capacity(limit.min(64));

    if matches!(category, SearchCategory::All | SearchCategory::Files) {
        for node in &graph.nodes {
            if results.len() >= max_candidates {
                break;
            }
            if let Some(score) = fuzzy_score_lower(&q, &node.rel_path) {
                results.push(SearchResult {
                    label: node.rel_path.clone(),
                    detail: node.module_path.clone(),
                    badge: node.kind.badge(),
                    node_id: Some(node.id),
                    file_path: Some(node.file_path.clone()),
                    line: Some(1),
                    score,
                });
            }
        }
    }

    if matches!(category, SearchCategory::All | SearchCategory::Crates)
        && results.len() < max_candidates
    {
        for krate in &graph.crates {
            if results.len() >= max_candidates {
                break;
            }
            if let Some(score) = fuzzy_score_lower(&q, &krate.name) {
                results.push(SearchResult {
                    label: krate.name.clone(),
                    detail: format!(
                        "v{} • {}",
                        krate.version,
                        if krate.is_workspace_member {
                            "workspace"
                        } else {
                            "dependency"
                        }
                    ),
                    badge: "CRATE",
                    node_id: None,
                    file_path: if !krate.manifest_path.as_os_str().is_empty() {
                        Some(krate.manifest_path.clone())
                    } else {
                        None
                    },
                    line: Some(1),
                    score,
                });
            }
        }
    }

    if !matches!(category, SearchCategory::Files | SearchCategory::Crates)
        && results.len() < max_candidates
    {
        'sym_outer: for node in &graph.nodes {
            for sym in &node.symbols {
                if results.len() >= max_candidates {
                    break 'sym_outer;
                }
                let matches_cat = match category {
                    SearchCategory::All => true,
                    SearchCategory::Functions => sym.kind == SymbolKind::Function,
                    SearchCategory::Structs => {
                        matches!(sym.kind, SymbolKind::Struct | SymbolKind::Enum)
                    }
                    SearchCategory::Traits => {
                        matches!(sym.kind, SymbolKind::Trait | SymbolKind::Impl)
                    }
                    SearchCategory::Files | SearchCategory::Crates => false,
                };
                if !matches_cat {
                    continue;
                }
                if let Some(score) = fuzzy_score_lower(&q, &sym.name) {
                    results.push(SearchResult {
                        label: sym.name.clone(),
                        detail: format!("{} : {}", node.rel_path, sym.line),
                        badge: sym.kind.badge(),
                        node_id: Some(node.id),
                        file_path: Some(node.file_path.clone()),
                        line: Some(sym.line),
                        score: score + 20,
                    });
                }
            }
        }
    }

    results.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.label.cmp(&b.label)));
    results.truncate(limit);
    results
}
