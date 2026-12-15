use std::collections::{HashMap, HashSet};

use egui::Pos2;

use crate::config::LayoutAlgorithm;
use crate::graph::layout::apply_layout;
use crate::graph::model::{EdgeKind, GraphEdge, GraphNode, NodeKind, ProjectGraph};
use crate::parser::{ParsedWorkspace, SourceLanguage, SymbolKind};

pub fn build_project_graph(workspace: ParsedWorkspace, layout: LayoutAlgorithm) -> ProjectGraph {
    let mut nodes = Vec::with_capacity(workspace.files.len());
    let mut path_to_node = HashMap::new();
    let mut rel_to_node = HashMap::new();
    let mut mod_to_node: HashMap<(String, String), usize> = HashMap::new();
    let mut symbol_def_map: HashMap<String, Vec<usize>> = HashMap::new();
    let mut filename_to_nodes: HashMap<String, Vec<usize>> = HashMap::new();
    let mut dir_to_nodes: HashMap<String, Vec<usize>> = HashMap::new();
    let mut c_ffi_sym_map: HashMap<String, Vec<usize>> = HashMap::new();
    let mut rust_ffi_sym_map: HashMap<String, Vec<usize>> = HashMap::new();
    let mut trait_impls = Vec::new();

    for (idx, file) in workspace.files.iter().enumerate() {
        let kind = if file.is_entry {
            NodeKind::Entry
        } else if file.rel_path.ends_with("mod.rs") || file.rel_path.ends_with("__init__.py") {
            NodeKind::Module
        } else {
            NodeKind::File
        };

        let title = file.rel_path.clone();
        let subtitle = format!(
            "[{}] {} • {}",
            file.language.badge(),
            file.crate_name,
            file.module_path
        );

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
        if file.language.is_c_or_cpp() {
            for r in &file.ffi_refs {
                c_ffi_sym_map.entry(r.clone()).or_default().push(idx);
            }
        } else if file.language == SourceLanguage::Rust {
            for r in &file.ffi_refs {
                if r.starts_with("ffi:") {
                    rust_ffi_sym_map.entry(r.clone()).or_default().push(idx);
                }
            }
        }
        if let Some(fname) = file.rel_path.rsplit('/').next() {
            filename_to_nodes
                .entry(fname.to_owned())
                .or_default()
                .push(idx);
        }
        if let Some((dir, _)) = file.rel_path.rsplit_once('/') {
            dir_to_nodes.entry(dir.to_owned()).or_default().push(idx);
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
            language: file.language,
            crate_name: file.crate_name.clone(),
            module_path: file.module_path.clone(),
            file_path: file.path.clone(),
            rel_path: file.rel_path.clone(),
            loc: file.loc,
            complexity: file.complexity,
            unsafe_count: file.unsafe_count,
            symbols: file.symbols.clone(),
            parse_error: file.parse_error.clone(),
            symlink_target: file.symlink_target.clone(),
            pos: Pos2::ZERO,
            pinned: false,
        });
    }

    let mut edges = Vec::new();
    let mut seen_edges: HashSet<(usize, usize, EdgeKind)> = HashSet::new();

    for (from_idx, file) in workspace.files.iter().enumerate() {
        // 0. Explicit filesystem symlink edge (visible instead of silently followed)
        if let Some(ref target_rel) = file.symlink_target {
            let trimmed_target = target_rel.trim_end_matches('/');
            let to_opt = resolve_path_reference(
                &file.rel_path,
                target_rel,
                &rel_to_node,
                &filename_to_nodes,
            )
            .or_else(|| {
                dir_to_nodes
                    .get(trimmed_target)
                    .and_then(|ids| ids.first().copied())
            });
            if let Some(to_idx) = to_opt
                && to_idx != from_idx
                && seen_edges.insert((from_idx, to_idx, EdgeKind::Symlink))
            {
                edges.push(GraphEdge {
                    from: from_idx,
                    to: to_idx,
                    kind: EdgeKind::Symlink,
                    label: Some(format!("symlink → {target_rel}")),
                });
            }
        }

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

        // 2. Resolve imports (Rust `use` or polyglot `#include` / `import` / `require`)
        if file.language == SourceLanguage::Rust {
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
                    if let Some(&to_idx) =
                        mod_to_node.get(&(file.crate_name.clone(), prefix.clone()))
                    {
                        if to_idx != from_idx
                            && seen_edges.insert((from_idx, to_idx, EdgeKind::Import))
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

            // 2b. Resolve Rust <-> C/C++ FFI Bindings (path refs & `extern "C"` symbols)
            for ffi_ref in &file.ffi_refs {
                if ffi_ref.starts_with("ffi:") {
                    if let Some(c_targets) = c_ffi_sym_map.get(ffi_ref) {
                        for &to_idx in c_targets.iter().take(4) {
                            if to_idx != from_idx
                                && seen_edges.insert((from_idx, to_idx, EdgeKind::FfiBinding))
                            {
                                edges.push(GraphEdge {
                                    from: from_idx,
                                    to: to_idx,
                                    kind: EdgeKind::FfiBinding,
                                    label: Some(
                                        ffi_ref.trim_start_matches("ffi:").to_owned(),
                                    ),
                                });
                            }
                        }
                    }
                } else if let Some(to_idx) = resolve_path_reference(
                    &file.rel_path,
                    ffi_ref,
                    &rel_to_node,
                    &filename_to_nodes,
                ) && to_idx != from_idx
                    && seen_edges.insert((from_idx, to_idx, EdgeKind::FfiBinding))
                {
                    edges.push(GraphEdge {
                        from: from_idx,
                        to: to_idx,
                        kind: EdgeKind::FfiBinding,
                        label: Some("FFI".to_owned()),
                    });
                }
            }
        } else {
            // Polyglot import resolution (C/C++, JS/TS, Python, Go, Java, C#)
            for imp in &file.use_paths {
                let targets = resolve_polyglot_import(
                    file.language,
                    &file.rel_path,
                    imp,
                    &rel_to_node,
                    &filename_to_nodes,
                    &dir_to_nodes,
                );
                for to_idx in targets {
                    if to_idx != from_idx
                        && seen_edges.insert((from_idx, to_idx, EdgeKind::Import))
                    {
                        edges.push(GraphEdge {
                            from: from_idx,
                            to: to_idx,
                            kind: EdgeKind::Import,
                            label: None,
                        });
                    }
                }
            }
            // Reverse C/C++ -> Rust FFI bindings (e.g. C calling Rust #[export_name] / extern "C" fn)
            if file.language.is_c_or_cpp() {
                for ffi_ref in &file.ffi_refs {
                    if ffi_ref.starts_with("ffi:")
                        && let Some(rust_targets) = rust_ffi_sym_map.get(ffi_ref)
                    {
                        for &to_idx in rust_targets.iter().take(4) {
                            if to_idx != from_idx
                                && !seen_edges.contains(&(to_idx, from_idx, EdgeKind::FfiBinding))
                                && seen_edges.insert((from_idx, to_idx, EdgeKind::FfiBinding))
                            {
                                edges.push(GraphEdge {
                                    from: from_idx,
                                    to: to_idx,
                                    kind: EdgeKind::FfiBinding,
                                    label: Some(
                                        ffi_ref.trim_start_matches("ffi:").to_owned(),
                                    ),
                                });
                            }
                        }
                    }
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
        has_rust_cargo: workspace.has_rust_cargo,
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

fn join_rel(base_dir: &str, rel: &str) -> String {
    let mut segs: Vec<&str> = if base_dir.is_empty() || base_dir == "." {
        Vec::new()
    } else {
        base_dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for part in rel.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            other => segs.push(other),
        }
    }
    segs.join("/")
}

fn resolve_path_reference(
    from_rel: &str,
    target_ref: &str,
    rel_to_node: &HashMap<String, usize>,
    filename_to_nodes: &HashMap<String, Vec<usize>>,
) -> Option<usize> {
    let clean = target_ref.trim().trim_start_matches("./").replace('\\', "/");
    if let Some(&id) = rel_to_node.get(&clean) {
        return Some(id);
    }
    let base_dir = from_rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let joined = join_rel(base_dir, &clean);
    if let Some(&id) = rel_to_node.get(&joined) {
        return Some(id);
    }
    let inc = format!("include/{clean}");
    if let Some(&id) = rel_to_node.get(&inc) {
        return Some(id);
    }
    if let Some(fname) = clean.rsplit('/').next()
        && let Some(matches) = filename_to_nodes.get(fname)
        && matches.len() == 1
    {
        return Some(matches[0]);
    }
    None
}

fn resolve_polyglot_import(
    lang: SourceLanguage,
    from_rel: &str,
    imp: &str,
    rel_to_node: &HashMap<String, usize>,
    filename_to_nodes: &HashMap<String, Vec<usize>>,
    dir_to_nodes: &HashMap<String, Vec<usize>>,
) -> Vec<usize> {
    let base_dir = from_rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    match lang {
        SourceLanguage::C | SourceLanguage::Cpp => {
            if let Some(id) = resolve_path_reference(from_rel, imp, rel_to_node, filename_to_nodes) {
                return vec![id];
            }
            Vec::new()
        }
        SourceLanguage::JavaScript | SourceLanguage::TypeScript => {
            if !imp.starts_with('.') && !imp.starts_with('/') {
                return Vec::new();
            }
            let base = join_rel(base_dir, imp);
            for cand in [
                base.clone(),
                format!("{base}.ts"),
                format!("{base}.tsx"),
                format!("{base}.mts"),
                format!("{base}.cts"),
                format!("{base}.js"),
                format!("{base}.jsx"),
                format!("{base}.mjs"),
                format!("{base}.cjs"),
                format!("{base}/index.ts"),
                format!("{base}/index.tsx"),
                format!("{base}/index.mts"),
                format!("{base}/index.cts"),
                format!("{base}/index.js"),
                format!("{base}/index.jsx"),
                format!("{base}/index.mjs"),
                format!("{base}/index.cjs"),
            ] {
                if let Some(&id) = rel_to_node.get(&cand) {
                    return vec![id];
                }
            }
            Vec::new()
        }
        SourceLanguage::Python => {
            let dot_count = imp.chars().take_while(|&c| c == '.').count();
            let rest = &imp[dot_count..];
            let rel_stem = rest.replace('.', "/");
            let base = if dot_count > 0 {
                let mut parent = base_dir.to_owned();
                for _ in 1..dot_count {
                    parent = parent
                        .rsplit_once('/')
                        .map(|(p, _)| p.to_owned())
                        .unwrap_or_default();
                }
                join_rel(&parent, &rel_stem)
            } else {
                rel_stem
            };
            for cand in [format!("{base}.py"), format!("{base}/__init__.py")] {
                if let Some(&id) = rel_to_node.get(&cand) {
                    return vec![id];
                }
            }
            Vec::new()
        }
        SourceLanguage::Go => {
            // Match trailing package path against workspace directories
            for (dir, ids) in dir_to_nodes {
                if !dir.is_empty() && (imp == dir || imp.ends_with(&format!("/{dir}"))) {
                    return ids.iter().copied().take(3).collect();
                }
            }
            Vec::new()
        }
        SourceLanguage::Java | SourceLanguage::CSharp => {
            if let Some(last) = imp.rsplit('.').next() {
                for ext in ["java", "cs"] {
                    let fname = format!("{last}.{ext}");
                    if let Some(matches) = filename_to_nodes.get(&fname)
                        && matches.len() == 1
                    {
                        return vec![matches[0]];
                    }
                }
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::parser::polyglot::parse_polyglot_source;
    use crate::parser::rust_ast::parse_rust_source_with_mode;

    #[test]
    fn links_hybrid_rust_and_c_ffi_bindings() {
        let rs = parse_rust_source_with_mode(
            &PathBuf::from("src/main.rs"),
            "src/main.rs".into(),
            "hybrid".into(),
            "crate".into(),
            true,
            "extern \"C\" { fn decode_frame(len: i32) -> i32; }\nfn main() {}\n",
            false,
        );
        let c_hdr = parse_polyglot_source(
            &PathBuf::from("csrc/codec.h"),
            "csrc/codec.h".into(),
            "hybrid".into(),
            "csrc::codec".into(),
            SourceLanguage::C,
            false,
            "int decode_frame(int len);\n",
        );
        let c_src = parse_polyglot_source(
            &PathBuf::from("csrc/codec.c"),
            "csrc/codec.c".into(),
            "hybrid".into(),
            "csrc::codec".into(),
            SourceLanguage::C,
            false,
            "#include \"codec.h\"\nint decode_frame(int len) { return len; }\n",
        );
        let ws = ParsedWorkspace {
            root: PathBuf::from("."),
            name: "hybrid".into(),
            has_rust_cargo: true,
            crates: Vec::new(),
            files: vec![rs, c_hdr, c_src],
        };
        let g = build_project_graph(ws, LayoutAlgorithm::Hierarchical);
        assert!(g.edges.iter().any(|e| e.kind == EdgeKind::FfiBinding));
        assert!(g.edges.iter().any(|e| e.kind == EdgeKind::Import));
        assert_eq!(g.language_summary().len(), 2);
    }

    #[test]
    fn emits_explicit_symlink_edges() {
        let target = parse_rust_source_with_mode(
            &PathBuf::from("src/core.rs"),
            "src/core.rs".into(),
            "demo".into(),
            "crate::core".into(),
            false,
            "pub fn run() {}\n",
            false,
        );
        let mut link = parse_rust_source_with_mode(
            &PathBuf::from("src/core_link.rs"),
            "src/core_link.rs".into(),
            "demo".into(),
            "crate::core_link".into(),
            false,
            "pub fn run() {}\n",
            false,
        );
        link.symlink_target = Some("src/core.rs".into());
        let ws = ParsedWorkspace {
            root: PathBuf::from("."),
            name: "demo".into(),
            has_rust_cargo: true,
            crates: Vec::new(),
            files: vec![target, link],
        };
        let g = build_project_graph(ws, LayoutAlgorithm::Hierarchical);
        assert!(g.edges.iter().any(|e| e.kind == EdgeKind::Symlink));
    }
}
