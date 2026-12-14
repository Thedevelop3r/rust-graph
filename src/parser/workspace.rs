use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use anyhow::{Context, Result};
use cargo_metadata::{DependencyKind, MetadataCommand};
use walkdir::WalkDir;

use super::rust_ast::parse_rust_source_with_mode;
use super::{CrateDep, CrateInfo, DepKind, ParsedFile, ParsedWorkspace};

#[derive(Debug, Default)]
pub struct ParseProgress {
    pub parsed_files: AtomicUsize,
    pub total_files: AtomicUsize,
}

pub fn normalize_project_root(input: &Path) -> PathBuf {
    if input.is_file() {
        input.parent().unwrap_or(input).to_path_buf()
    } else {
        input.to_path_buf()
    }
}

#[allow(dead_code)]
pub fn parse_workspace(input_path: &Path) -> Result<ParsedWorkspace> {
    parse_workspace_with_progress(input_path, false, false, None)
}

pub fn parse_workspace_with_progress(
    input_path: &Path,
    include_tests_and_examples: bool,
    deep_analysis: bool,
    progress: Option<Arc<ParseProgress>>,
) -> Result<ParsedWorkspace> {
    let root = normalize_project_root(input_path);
    let manifest = root.join("Cargo.toml");

    let (crates, workspace_name) = if manifest.exists() {
        match load_via_cargo_metadata(&manifest) {
            Ok(res) => res,
            Err(_) => load_via_toml_fallback(&root, &manifest),
        }
    } else {
        let name = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("rust-project")
            .to_owned();
        (
            vec![CrateInfo {
                name: name.clone(),
                version: "0.0.0".to_owned(),
                manifest_path: manifest,
                root_dir: root.clone(),
                is_workspace_member: true,
                license: None,
                dependencies: Vec::new(),
            }],
            name,
        )
    };

    let member_roots: Vec<(String, PathBuf)> = crates
        .iter()
        .filter(|c| c.is_workspace_member)
        .map(|c| (c.name.clone(), c.root_dir.clone()))
        .collect();

    // Step 1: Collect candidate .rs files quickly
    let mut candidate_paths = Vec::new();
    let mut visited_paths = HashSet::new();

    for entry in WalkDir::new(&root)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            let always_skip = matches!(
                name.as_ref(),
                "target"
                    | ".git"
                    | "node_modules"
                    | ".idea"
                    | ".vscode"
                    | "vendor"
                    | "third_party"
                    | ".cargo"
                    | "dist"
            );
            if always_skip {
                return false;
            }
            if !include_tests_and_examples
                && e.file_type().is_dir()
                && matches!(
                    name.as_ref(),
                    "tests" | "test" | "benches" | "examples" | "fixtures"
                )
            {
                return false;
            }
            true
        })
        .flatten()
    {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let canonical = path.to_path_buf();
        if visited_paths.insert(canonical.clone()) {
            candidate_paths.push(canonical);
        }
    }

    if let Some(ref prog) = progress {
        prog.total_files
            .store(candidate_paths.len(), Ordering::Relaxed);
        prog.parsed_files.store(0, Ordering::Relaxed);
    }

    // Step 2: Parse .rs files in parallel across CPU cores with 16MB stack per worker
    // so deeply nested ASTs never trigger STATUS_STACK_OVERFLOW (0xc00000fd) on Windows.
    let worker_count = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .clamp(1, 8)
        .min(candidate_paths.len().max(1));

    let chunk_size = candidate_paths.len().div_ceil(worker_count).max(1);
    let mut handles = Vec::new();

    for chunk in candidate_paths.chunks(chunk_size) {
        let chunk_vec = chunk.to_vec();
        let root_c = root.clone();
        let member_roots_c = member_roots.clone();
        let ws_name_c = workspace_name.clone();
        let prog_c = progress.clone();

        let builder = thread::Builder::new()
            .name("rust-ast-worker".to_owned())
            .stack_size(if deep_analysis {
                32 * 1024 * 1024
            } else {
                16 * 1024 * 1024
            });

        let handle = builder.spawn(move || {
            let mut local_files = Vec::with_capacity(chunk_vec.len());
            for path in chunk_vec {
                if let Ok(source) = fs::read_to_string(&path) {
                    let rel_path = path
                        .strip_prefix(&root_c)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/");

                    let (crate_name, crate_root) = member_roots_c
                        .iter()
                        .filter(|(_, dir)| path.starts_with(dir))
                        .max_by_key(|(_, dir)| dir.as_os_str().len())
                        .map(|(n, d)| (n.clone(), d.clone()))
                        .unwrap_or_else(|| (ws_name_c.clone(), root_c.clone()));

                    let crate_rel = path
                        .strip_prefix(&crate_root)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/");

                    let is_entry = matches!(
                        crate_rel.as_str(),
                        "src/main.rs" | "src/lib.rs" | "build.rs"
                    ) || crate_rel.starts_with("src/bin/");

                    let module_path = compute_module_path(&crate_rel);

                    local_files.push(parse_rust_source_with_mode(
                        &path,
                        rel_path,
                        crate_name,
                        module_path,
                        is_entry,
                        &source,
                        deep_analysis,
                    ));
                }
                if let Some(ref p) = prog_c {
                    p.parsed_files.fetch_add(1, Ordering::Relaxed);
                }
            }
            local_files
        });

        if let Ok(h) = handle {
            handles.push(h);
        }
    }

    let mut files = Vec::with_capacity(candidate_paths.len());
    for h in handles {
        if let Ok(mut batch) = h.join() {
            files.append(&mut batch);
        }
    }

    files.sort_by(|a, b| {
        b.is_entry
            .cmp(&a.is_entry)
            .then_with(|| a.rel_path.cmp(&b.rel_path))
    });

    Ok(ParsedWorkspace {
        root,
        name: workspace_name,
        crates,
        files,
    })
}

fn compute_module_path(crate_rel: &str) -> String {
    let trimmed = crate_rel.strip_prefix("src/").unwrap_or(crate_rel);
    let trimmed = trimmed.strip_suffix(".rs").unwrap_or(trimmed);
    match trimmed {
        "main" | "lib" => "crate".to_owned(),
        other => {
            let cleaned = other.strip_suffix("/mod").unwrap_or(other);
            format!("crate::{}", cleaned.replace('/', "::"))
        }
    }
}

fn load_via_cargo_metadata(manifest: &Path) -> Result<(Vec<CrateInfo>, String)> {
    let metadata = MetadataCommand::new()
        .manifest_path(manifest)
        .no_deps()
        .exec()
        .context("cargo metadata --no-deps failed")?;

    let member_ids: HashSet<_> = metadata.workspace_members.iter().cloned().collect();
    let mut crates = Vec::new();
    let mut external_map: HashMap<String, CrateInfo> = HashMap::new();

    for pkg in &metadata.packages {
        let is_member = member_ids.contains(&pkg.id);
        let manifest_path = PathBuf::from(pkg.manifest_path.as_str());
        let root_dir = manifest_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();

        let mut deps = Vec::new();
        for dep in &pkg.dependencies {
            let kind = match dep.kind {
                DependencyKind::Development => DepKind::Dev,
                DependencyKind::Build => DepKind::Build,
                _ => DepKind::Normal,
            };
            deps.push(CrateDep {
                name: dep.name.clone(),
                req: dep.req.to_string(),
                kind,
                features: dep.features.clone(),
            });

            if is_member && !external_map.contains_key(&dep.name) {
                external_map.insert(
                    dep.name.clone(),
                    CrateInfo {
                        name: dep.name.clone(),
                        version: dep.req.to_string(),
                        manifest_path: PathBuf::new(),
                        root_dir: PathBuf::new(),
                        is_workspace_member: false,
                        license: None,
                        dependencies: Vec::new(),
                    },
                );
            }
        }

        crates.push(CrateInfo {
            name: pkg.name.clone(),
            version: pkg.version.to_string(),
            manifest_path,
            root_dir,
            is_workspace_member: is_member,
            license: pkg.license.clone(),
            dependencies: deps,
        });
    }

    let member_names: HashSet<String> = crates
        .iter()
        .filter(|c| c.is_workspace_member)
        .map(|c| c.name.clone())
        .collect();

    for (name, info) in external_map {
        if !member_names.contains(&name) {
            crates.push(info);
        }
    }

    crates.sort_by(|a, b| {
        b.is_workspace_member
            .cmp(&a.is_workspace_member)
            .then_with(|| a.name.cmp(&b.name))
    });

    let workspace_name = crates
        .iter()
        .find(|c| c.is_workspace_member)
        .map(|c| c.name.clone())
        .unwrap_or_else(|| {
            metadata
                .workspace_root
                .file_name()
                .unwrap_or("rust-workspace")
                .to_owned()
        });

    Ok((crates, workspace_name))
}

fn load_via_toml_fallback(root: &Path, manifest: &Path) -> (Vec<CrateInfo>, String) {
    let fallback_name = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("rust-project")
        .to_owned();

    let Ok(raw) = fs::read_to_string(manifest) else {
        return (
            vec![CrateInfo {
                name: fallback_name.clone(),
                version: "0.1.0".to_owned(),
                manifest_path: manifest.to_path_buf(),
                root_dir: root.to_path_buf(),
                is_workspace_member: true,
                license: None,
                dependencies: Vec::new(),
            }],
            fallback_name,
        );
    };

    let parsed: toml::Value = toml::from_str(&raw).unwrap_or(toml::Value::Table(Default::default()));
    let name = parsed
        .get("package")
        .and_then(|p| p.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or(&fallback_name)
        .to_owned();
    let version = parsed
        .get("package")
        .and_then(|p| p.get("version"))
        .and_then(|v| v.as_str())
        .unwrap_or("0.1.0")
        .to_owned();
    let license = parsed
        .get("package")
        .and_then(|p| p.get("license"))
        .and_then(|l| l.as_str())
        .map(ToOwned::to_owned);

    let mut deps = Vec::new();
    let mut external_crates = Vec::new();

    for (section, kind) in [
        ("dependencies", DepKind::Normal),
        ("dev-dependencies", DepKind::Dev),
        ("build-dependencies", DepKind::Build),
    ] {
        if let Some(table) = parsed.get(section).and_then(|v| v.as_table()) {
            for (dep_name, val) in table {
                let req = match val {
                    toml::Value::String(s) => s.clone(),
                    toml::Value::Table(t) => t
                        .get("version")
                        .and_then(|v| v.as_str())
                        .unwrap_or("*")
                        .to_owned(),
                    _ => "*".to_owned(),
                };
                let features = val
                    .as_table()
                    .and_then(|t| t.get("features"))
                    .and_then(|f| f.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(ToOwned::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();

                deps.push(CrateDep {
                    name: dep_name.clone(),
                    req: req.clone(),
                    kind,
                    features,
                });
                external_crates.push(CrateInfo {
                    name: dep_name.clone(),
                    version: req,
                    manifest_path: PathBuf::new(),
                    root_dir: PathBuf::new(),
                    is_workspace_member: false,
                    license: None,
                    dependencies: Vec::new(),
                });
            }
        }
    }

    let mut crates = vec![CrateInfo {
        name: name.clone(),
        version,
        manifest_path: manifest.to_path_buf(),
        root_dir: root.to_path_buf(),
        is_workspace_member: true,
        license,
        dependencies: deps,
    }];
    crates.extend(external_crates);
    (crates, name)
}

#[allow(dead_code)]
pub fn find_file_by_rel<'a>(files: &'a [ParsedFile], rel: &str) -> Option<&'a ParsedFile> {
    files.iter().find(|f| f.rel_path == rel)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LayoutAlgorithm;
    use crate::graph::{NodeKind, SearchCategory, build_project_graph, fuzzy_search};

    #[test]
    fn self_hosts_rust_graph_workspace() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let ws = parse_workspace(&root).expect("parse rust-graph workspace");
        assert!(ws.files.len() >= 10, "expected >= 10 rust source files");
        assert!(ws.files.iter().any(|f| f.rel_path == "src/main.rs" && f.is_entry));
        assert!(
            ws.files.iter().all(|f| f.parse_error.is_none()),
            "all rust-graph files should parse without syntax errors"
        );

        let graph = build_project_graph(ws, LayoutAlgorithm::Hierarchical);
        assert!(graph.nodes.iter().any(|n| n.kind == NodeKind::Entry));
        assert!(!graph.edges.is_empty());
        for node in &graph.nodes {
            assert!(node.pos.x.is_finite() && node.pos.y.is_finite());
        }

        let hits = fuzzy_search(&graph, "RustGraphApp", SearchCategory::Structs, 5);
        assert!(!hits.is_empty());
    }
}
