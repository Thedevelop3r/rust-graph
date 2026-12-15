use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use anyhow::{Context, Result};
use cargo_metadata::{DependencyKind, MetadataCommand};
use walkdir::WalkDir;

use super::polyglot::parse_polyglot_source;
use super::rust_ast::parse_rust_source_with_mode;
use super::{CrateDep, CrateInfo, DepKind, ParsedFile, ParsedWorkspace, SourceLanguage};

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
    let has_rust_cargo = manifest.exists();

    let (mut crates, mut workspace_name) = if has_rust_cargo {
        match load_via_cargo_metadata(&manifest) {
            Ok(res) => res,
            Err(_) => load_via_toml_fallback(&root, &manifest),
        }
    } else {
        let name = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("project")
            .to_owned();
        (Vec::new(), name)
    };

    // Detect non-Rust manifests (package.json, go.mod, pyproject.toml, CMakeLists.txt)
    // for pure non-Rust and hybrid multi-language repositories.
    let extra_manifests = load_polyglot_manifests(&root);
    if !extra_manifests.is_empty() {
        if !has_rust_cargo
            && let Some(first_ws) = extra_manifests.iter().find(|c| c.is_workspace_member)
        {
            workspace_name = first_ws.name.clone();
        }
        let existing_names: HashSet<String> = crates.iter().map(|c| c.name.clone()).collect();
        for c in extra_manifests {
            if !existing_names.contains(&c.name) {
                crates.push(c);
            }
        }
    }

    if crates.is_empty() {
        crates.push(CrateInfo {
            name: workspace_name.clone(),
            version: "0.0.0".to_owned(),
            manifest_path: PathBuf::new(),
            root_dir: root.clone(),
            is_workspace_member: true,
            license: None,
            dependencies: Vec::new(),
        });
    }

    let member_roots: Vec<(String, PathBuf, Option<String>)> = crates
        .iter()
        .filter(|c| c.is_workspace_member)
        .map(|c| {
            let mfile = c
                .manifest_path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_ascii_lowercase());
            (c.name.clone(), c.root_dir.clone(), mfile)
        })
        .collect();

    // Step 1: Collect candidate source files (including explicit filesystem symlinks)
    let mut candidate_paths: Vec<(PathBuf, SourceLanguage, Option<String>)> = Vec::new();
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
                    | "build"
                    | ".next"
                    | ".nuxt"
                    | "__pycache__"
                    | ".venv"
                    | "venv"
                    | "out"
                    | "obj"
                    | "bin"
            );
            if always_skip {
                return false;
            }
            if !include_tests_and_examples
                && e.file_type().is_dir()
                && matches!(
                    name.as_ref(),
                    "tests" | "test" | "benches" | "examples" | "fixtures" | "__tests__"
                )
            {
                return false;
            }
            true
        })
        .flatten()
    {
        let path = entry.path();
        let is_symlink = entry.path_is_symlink();
        if !is_symlink && !path.is_file() {
            continue;
        }
        let symlink_target = if is_symlink {
            fs::read_link(path).ok().map(|raw_target| {
                let resolved = if raw_target.is_absolute() {
                    raw_target.clone()
                } else {
                    path.parent()
                        .map(|p| p.join(&raw_target))
                        .unwrap_or_else(|| raw_target.clone())
                };
                // Normalize lexical `..` segments against workspace root
                let norm = fs::canonicalize(&resolved).unwrap_or(resolved);
                if let Ok(rel) = norm.strip_prefix(&root) {
                    rel.to_string_lossy().replace('\\', "/")
                } else if let Ok(root_canon) = fs::canonicalize(&root)
                    && let Ok(rel) = norm.strip_prefix(&root_canon)
                {
                    rel.to_string_lossy().replace('\\', "/")
                } else {
                    raw_target.to_string_lossy().replace('\\', "/")
                }
            })
        } else {
            None
        };
        let lang = SourceLanguage::from_path(path)
            .or_else(|| {
                symlink_target
                    .as_deref()
                    .and_then(|t| SourceLanguage::from_path(Path::new(t)))
            })
            .or_else(|| {
                // Surface workspace-internal directory symlinks explicitly without recursing into them
                if is_symlink && symlink_target.is_some() && path.is_dir() {
                    Some(SourceLanguage::Other)
                } else {
                    None
                }
            });
        let Some(lang) = lang else {
            continue;
        };
        let canonical = path.to_path_buf();
        if visited_paths.insert(canonical.clone()) {
            candidate_paths.push((canonical, lang, symlink_target));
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
            for (path, lang, symlink_target) in chunk_vec {
                let source_opt = fs::read_to_string(&path).ok().or_else(|| {
                    // Keep broken/external symlinks visible on the graph even if target is unreadable
                    symlink_target.as_ref().map(|_| String::new())
                });
                if let Some(source) = source_opt {
                    let rel_path = path
                        .strip_prefix(&root_c)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/");

                    let (crate_name, crate_root) = member_roots_c
                        .iter()
                        .filter(|(_, dir, _)| path.starts_with(dir))
                        .max_by_key(|(_, dir, mfile)| {
                            (
                                dir.as_os_str().len(),
                                manifest_matches_language(mfile.as_deref(), lang),
                                mfile.as_deref() == Some("cargo.toml"),
                            )
                        })
                        .map(|(n, d, _)| (n.clone(), d.clone()))
                        .unwrap_or_else(|| (ws_name_c.clone(), root_c.clone()));

                    let crate_rel = path
                        .strip_prefix(&crate_root)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .replace('\\', "/");

                    let file_name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("");
                    let is_entry = match lang {
                        SourceLanguage::Rust => {
                            matches!(
                                crate_rel.as_str(),
                                "src/main.rs" | "src/lib.rs" | "build.rs"
                            ) || crate_rel.starts_with("src/bin/")
                        }
                        SourceLanguage::C | SourceLanguage::Cpp => {
                            matches!(file_name, "main.c" | "main.cpp" | "main.cc" | "main.cxx")
                        }
                        SourceLanguage::JavaScript | SourceLanguage::TypeScript => {
                            matches!(
                                file_name,
                                "index.ts"
                                    | "index.tsx"
                                    | "index.js"
                                    | "index.jsx"
                                    | "main.ts"
                                    | "main.tsx"
                                    | "main.js"
                                    | "App.tsx"
                                    | "App.jsx"
                            )
                        }
                        SourceLanguage::Python => {
                            matches!(file_name, "main.py" | "__main__.py" | "app.py" | "manage.py")
                        }
                        SourceLanguage::Go => file_name == "main.go",
                        SourceLanguage::Java => file_name == "Main.java",
                        SourceLanguage::CSharp => file_name == "Program.cs",
                        SourceLanguage::Other => false,
                    };

                    let module_path = compute_module_path(&crate_rel, lang);

                    let mut parsed = if lang == SourceLanguage::Rust {
                        parse_rust_source_with_mode(
                            &path,
                            rel_path,
                            crate_name,
                            module_path,
                            is_entry,
                            &source,
                            deep_analysis,
                        )
                    } else {
                        parse_polyglot_source(
                            &path,
                            rel_path,
                            crate_name,
                            module_path,
                            lang,
                            is_entry,
                            &source,
                        )
                    };
                    parsed.symlink_target = symlink_target;
                    local_files.push(parsed);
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
        has_rust_cargo,
        crates,
        files,
    })
}

fn manifest_matches_language(manifest_file: Option<&str>, lang: SourceLanguage) -> bool {
    match manifest_file {
        Some("cargo.toml") => lang == SourceLanguage::Rust,
        Some("package.json") => {
            matches!(lang, SourceLanguage::JavaScript | SourceLanguage::TypeScript)
        }
        Some("go.mod") => lang == SourceLanguage::Go,
        Some("pyproject.toml") => lang == SourceLanguage::Python,
        Some("cmakelists.txt") => matches!(lang, SourceLanguage::C | SourceLanguage::Cpp),
        _ => false,
    }
}

fn compute_module_path(crate_rel: &str, lang: SourceLanguage) -> String {
    let trimmed = crate_rel.strip_prefix("src/").unwrap_or(crate_rel);
    if lang == SourceLanguage::Rust {
        let trimmed = trimmed.strip_suffix(".rs").unwrap_or(trimmed);
        match trimmed {
            "main" | "lib" => "crate".to_owned(),
            other => {
                let cleaned = other.strip_suffix("/mod").unwrap_or(other);
                format!("crate::{}", cleaned.replace('/', "::"))
            }
        }
    } else {
        let no_ext = trimmed
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(trimmed);
        no_ext.replace('/', "::")
    }
}

/// Discovers non-Rust project manifests (package.json, go.mod, pyproject.toml, CMakeLists.txt)
/// so hybrid and non-Rust repos populate the Crates/Packages tab cleanly.
fn load_polyglot_manifests(root: &Path) -> Vec<CrateInfo> {
    let mut out = Vec::new();

    // 1. Node / TypeScript package.json
    let pkg_json = root.join("package.json");
    if let Ok(raw) = fs::read_to_string(&pkg_json)
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
    {
        let name = val
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("js-package")
            .to_owned();
        let version = val
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("0.0.0")
            .to_owned();
        let license = val.get("license").and_then(|v| v.as_str()).map(ToOwned::to_owned);
        let mut deps = Vec::new();
        let mut ext = Vec::new();
        for (sec, kind) in [("dependencies", DepKind::Normal), ("devDependencies", DepKind::Dev)] {
            if let Some(obj) = val.get(sec).and_then(|v| v.as_object()) {
                for (dn, dv) in obj {
                    let req = dv.as_str().unwrap_or("*").to_owned();
                    deps.push(CrateDep {
                        name: dn.clone(),
                        req: req.clone(),
                        kind,
                        features: Vec::new(),
                    });
                    ext.push(CrateInfo {
                        name: dn.clone(),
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
        out.push(CrateInfo {
            name,
            version,
            manifest_path: pkg_json,
            root_dir: root.to_path_buf(),
            is_workspace_member: true,
            license,
            dependencies: deps,
        });
        out.extend(ext);
    }

    // 2. Go go.mod
    let go_mod = root.join("go.mod");
    if let Ok(raw) = fs::read_to_string(&go_mod) {
        let mut mod_name = "go-module".to_owned();
        let mut deps = Vec::new();
        let mut ext = Vec::new();
        let mut in_req = false;
        for line in raw.lines() {
            let l = line.trim();
            if let Some(rest) = l.strip_prefix("module ") {
                mod_name = rest.trim().to_owned();
            } else if l.starts_with("require (") {
                in_req = true;
            } else if in_req && l.starts_with(')') {
                in_req = false;
            } else if in_req || l.starts_with("require ") {
                let body = l.strip_prefix("require ").unwrap_or(l).trim();
                let mut parts = body.split_whitespace();
                if let (Some(dn), Some(dv)) = (parts.next(), parts.next())
                    && !dn.starts_with("//")
                {
                    deps.push(CrateDep {
                        name: dn.to_owned(),
                        req: dv.to_owned(),
                        kind: DepKind::Normal,
                        features: Vec::new(),
                    });
                    ext.push(CrateInfo {
                        name: dn.to_owned(),
                        version: dv.to_owned(),
                        manifest_path: PathBuf::new(),
                        root_dir: PathBuf::new(),
                        is_workspace_member: false,
                        license: None,
                        dependencies: Vec::new(),
                    });
                }
            }
        }
        out.push(CrateInfo {
            name: mod_name,
            version: "go".to_owned(),
            manifest_path: go_mod,
            root_dir: root.to_path_buf(),
            is_workspace_member: true,
            license: None,
            dependencies: deps,
        });
        out.extend(ext);
    }

    // 3. Python pyproject.toml
    let pyproject = root.join("pyproject.toml");
    if let Ok(raw) = fs::read_to_string(&pyproject)
        && let Ok(parsed) = toml::from_str::<toml::Value>(&raw)
    {
        let name = parsed
            .get("project")
            .and_then(|p| p.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("python-project")
            .to_owned();
        let version = parsed
            .get("project")
            .and_then(|p| p.get("version"))
            .and_then(|v| v.as_str())
            .unwrap_or("0.1.0")
            .to_owned();
        let mut deps = Vec::new();
        let mut ext = Vec::new();
        if let Some(arr) = parsed
            .get("project")
            .and_then(|p| p.get("dependencies"))
            .and_then(|v| v.as_array())
        {
            for item in arr.iter().filter_map(|v| v.as_str()) {
                let dn = item
                    .split(['>', '<', '=', '~', '!', ';', '['])
                    .next()
                    .unwrap_or(item)
                    .trim();
                if !dn.is_empty() {
                    deps.push(CrateDep {
                        name: dn.to_owned(),
                        req: "*".to_owned(),
                        kind: DepKind::Normal,
                        features: Vec::new(),
                    });
                    ext.push(CrateInfo {
                        name: dn.to_owned(),
                        version: "*".to_owned(),
                        manifest_path: PathBuf::new(),
                        root_dir: PathBuf::new(),
                        is_workspace_member: false,
                        license: None,
                        dependencies: Vec::new(),
                    });
                }
            }
        }
        out.push(CrateInfo {
            name,
            version,
            manifest_path: pyproject,
            root_dir: root.to_path_buf(),
            is_workspace_member: true,
            license: None,
            dependencies: deps,
        });
        out.extend(ext);
    }

    // 4. C / C++ CMakeLists.txt
    let cmake = root.join("CMakeLists.txt");
    if cmake.exists() {
        let name = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("cmake-project")
            .to_owned();
        out.push(CrateInfo {
            name,
            version: "cmake".to_owned(),
            manifest_path: cmake,
            root_dir: root.to_path_buf(),
            is_workspace_member: true,
            license: None,
            dependencies: Vec::new(),
        });
    }

    out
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
