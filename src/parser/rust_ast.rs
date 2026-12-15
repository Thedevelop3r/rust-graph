use std::collections::HashSet;
use std::path::Path;

use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{
    Expr, ExprBinary, ExprCall, ExprMethodCall, ImplItem, ItemConst, ItemEnum, ItemFn, ItemImpl,
    ItemMacro, ItemMod, ItemStatic, ItemStruct, ItemTrait, ItemType, ItemUse, Type, UseTree,
    Visibility,
};

use super::{ParsedFile, ParsedSymbol, SourceLanguage, SymbolKind, TraitImplInfo};

fn is_public(vis: &Visibility) -> bool {
    !matches!(vis, Visibility::Inherited)
}

fn flatten_use_tree(prefix: &str, tree: &UseTree, out: &mut Vec<String>) {
    match tree {
        UseTree::Path(p) => {
            let seg = p.ident.to_string();
            let next = if prefix.is_empty() {
                seg
            } else {
                format!("{prefix}::{seg}")
            };
            flatten_use_tree(&next, &p.tree, out);
        }
        UseTree::Name(n) => {
            let seg = n.ident.to_string();
            let full = if prefix.is_empty() {
                seg
            } else {
                format!("{prefix}::{seg}")
            };
            out.push(full);
        }
        UseTree::Rename(r) => {
            let seg = r.ident.to_string();
            let full = if prefix.is_empty() {
                seg
            } else {
                format!("{prefix}::{seg}")
            };
            out.push(full);
        }
        UseTree::Glob(_) => {
            if !prefix.is_empty() {
                out.push(format!("{prefix}::*"));
            }
        }
        UseTree::Group(g) => {
            for item in &g.items {
                flatten_use_tree(prefix, item, out);
            }
        }
    }
}

fn type_short_name(ty: &Type) -> String {
    match ty {
        Type::Path(tp) => tp
            .path
            .segments
            .last()
            .map(|s| s.ident.to_string())
            .unwrap_or_else(|| "Unknown".to_owned()),
        Type::Reference(r) => type_short_name(&r.elem),
        _ => "Type".to_owned(),
    }
}

struct BodyAnalyzer {
    calls: HashSet<String>,
    complexity: usize,
    unsafe_count: usize,
}

impl BodyAnalyzer {
    fn new() -> Self {
        Self {
            calls: HashSet::new(),
            complexity: 0,
            unsafe_count: 0,
        }
    }
}

impl<'ast> Visit<'ast> for BodyAnalyzer {
    fn visit_expr(&mut self, expr: &'ast Expr) {
        match expr {
            Expr::If(_) | Expr::While(_) | Expr::ForLoop(_) | Expr::Loop(_) => {
                self.complexity += 1;
            }
            Expr::Match(m) => {
                self.complexity += m.arms.len().saturating_sub(1);
            }
            Expr::Try(_) => {
                self.complexity += 1;
            }
            Expr::Unsafe(_) => {
                self.unsafe_count += 1;
            }
            Expr::Binary(ExprBinary { op, .. }) => {
                if matches!(op, syn::BinOp::And(_) | syn::BinOp::Or(_)) {
                    self.complexity += 1;
                }
            }
            Expr::Call(ExprCall { func, .. }) => {
                if let Expr::Path(ep) = func.as_ref()
                    && let Some(last) = ep.path.segments.last()
                {
                    self.calls.insert(last.ident.to_string());
                }
            }
            Expr::MethodCall(ExprMethodCall { method, .. }) => {
                self.calls.insert(method.to_string());
            }
            _ => {}
        }
        visit::visit_expr(self, expr);
    }
}

struct FileVisitor<'a> {
    path: &'a Path,
    rel_path: &'a str,
    mod_decls: Vec<String>,
    use_paths: Vec<String>,
    symbols: Vec<ParsedSymbol>,
    trait_impls: Vec<TraitImplInfo>,
    complexity: usize,
    unsafe_count: usize,
}

impl<'a, 'ast> Visit<'ast> for FileVisitor<'a> {
    fn visit_item_mod(&mut self, item: &'ast ItemMod) {
        self.mod_decls.push(item.ident.to_string());
        visit::visit_item_mod(self, item);
    }

    fn visit_item_use(&mut self, item: &'ast ItemUse) {
        flatten_use_tree("", &item.tree, &mut self.use_paths);
    }

    fn visit_item_fn(&mut self, item: &'ast ItemFn) {
        let mut body = BodyAnalyzer::new();
        body.visit_block(&item.block);
        let fn_unsafe = item.sig.unsafety.is_some();
        if fn_unsafe {
            self.unsafe_count += 1;
        }
        self.unsafe_count += body.unsafe_count;
        self.complexity += 1 + body.complexity;

        let name = item.sig.ident.to_string();
        let async_prefix = if item.sig.asyncness.is_some() {
            "async "
        } else {
            ""
        };
        let unsafe_prefix = if fn_unsafe { "unsafe " } else { "" };
        let sig = format!("{unsafe_prefix}{async_prefix}fn {name}(...)");

        self.symbols.push(ParsedSymbol {
            name,
            kind: SymbolKind::Function,
            line: item.sig.ident.span().start().line,
            is_pub: is_public(&item.vis),
            signature: sig,
            is_unsafe: fn_unsafe || body.unsafe_count > 0,
            calls: body.calls.into_iter().collect(),
        });
    }

    fn visit_item_struct(&mut self, item: &'ast ItemStruct) {
        let name = item.ident.to_string();
        self.symbols.push(ParsedSymbol {
            name: name.clone(),
            kind: SymbolKind::Struct,
            line: item.ident.span().start().line,
            is_pub: is_public(&item.vis),
            signature: format!("struct {name}"),
            is_unsafe: false,
            calls: Vec::new(),
        });
    }

    fn visit_item_enum(&mut self, item: &'ast ItemEnum) {
        let name = item.ident.to_string();
        self.symbols.push(ParsedSymbol {
            name: name.clone(),
            kind: SymbolKind::Enum,
            line: item.ident.span().start().line,
            is_pub: is_public(&item.vis),
            signature: format!("enum {name}"),
            is_unsafe: false,
            calls: Vec::new(),
        });
    }

    fn visit_item_trait(&mut self, item: &'ast ItemTrait) {
        let name = item.ident.to_string();
        if item.unsafety.is_some() {
            self.unsafe_count += 1;
        }
        self.symbols.push(ParsedSymbol {
            name: name.clone(),
            kind: SymbolKind::Trait,
            line: item.ident.span().start().line,
            is_pub: is_public(&item.vis),
            signature: format!("trait {name}"),
            is_unsafe: item.unsafety.is_some(),
            calls: Vec::new(),
        });
    }

    fn visit_item_impl(&mut self, item: &'ast ItemImpl) {
        let target = type_short_name(&item.self_ty);
        if item.unsafety.is_some() {
            self.unsafe_count += 1;
        }
        let mut method_names = Vec::new();
        for impl_item in &item.items {
            if let ImplItem::Fn(method) = impl_item {
                let mut body = BodyAnalyzer::new();
                body.visit_block(&method.block);
                let fn_unsafe = method.sig.unsafety.is_some();
                if fn_unsafe {
                    self.unsafe_count += 1;
                }
                self.unsafe_count += body.unsafe_count;
                self.complexity += 1 + body.complexity;

                let mname = method.sig.ident.to_string();
                method_names.push(mname.clone());
                self.symbols.push(ParsedSymbol {
                    name: format!("{target}::{mname}"),
                    kind: SymbolKind::Function,
                    line: method.sig.ident.span().start().line,
                    is_pub: is_public(&method.vis),
                    signature: format!("fn {target}::{mname}(...)"),
                    is_unsafe: fn_unsafe || body.unsafe_count > 0,
                    calls: body.calls.into_iter().collect(),
                });
            }
        }

        if let Some((_, trait_path, _)) = &item.trait_ {
            let trait_name = trait_path
                .segments
                .last()
                .map(|s| s.ident.to_string())
                .unwrap_or_else(|| "Trait".to_owned());
            self.trait_impls.push(TraitImplInfo {
                trait_name: trait_name.clone(),
                target_type: target.clone(),
                file_path: self.path.to_path_buf(),
                rel_path: self.rel_path.to_owned(),
                line: item.impl_token.span().start().line,
                methods: method_names,
            });
            self.symbols.push(ParsedSymbol {
                name: format!("impl {trait_name} for {target}"),
                kind: SymbolKind::Impl,
                line: item.impl_token.span().start().line,
                is_pub: true,
                signature: format!("impl {trait_name} for {target}"),
                is_unsafe: item.unsafety.is_some(),
                calls: Vec::new(),
            });
        } else {
            self.symbols.push(ParsedSymbol {
                name: format!("impl {target}"),
                kind: SymbolKind::Impl,
                line: item.impl_token.span().start().line,
                is_pub: true,
                signature: format!("impl {target}"),
                is_unsafe: item.unsafety.is_some(),
                calls: Vec::new(),
            });
        }
    }

    fn visit_item_const(&mut self, item: &'ast ItemConst) {
        let name = item.ident.to_string();
        self.symbols.push(ParsedSymbol {
            name: name.clone(),
            kind: SymbolKind::Const,
            line: item.ident.span().start().line,
            is_pub: is_public(&item.vis),
            signature: format!("const {name}"),
            is_unsafe: false,
            calls: Vec::new(),
        });
    }

    fn visit_item_static(&mut self, item: &'ast ItemStatic) {
        let name = item.ident.to_string();
        self.symbols.push(ParsedSymbol {
            name: name.clone(),
            kind: SymbolKind::Static,
            line: item.ident.span().start().line,
            is_pub: is_public(&item.vis),
            signature: format!("static {name}"),
            is_unsafe: false,
            calls: Vec::new(),
        });
    }

    fn visit_item_type(&mut self, item: &'ast ItemType) {
        let name = item.ident.to_string();
        self.symbols.push(ParsedSymbol {
            name: name.clone(),
            kind: SymbolKind::TypeAlias,
            line: item.ident.span().start().line,
            is_pub: is_public(&item.vis),
            signature: format!("type {name}"),
            is_unsafe: false,
            calls: Vec::new(),
        });
    }

    fn visit_item_macro(&mut self, item: &'ast ItemMacro) {
        if let Some(ident) = &item.ident {
            let name = ident.to_string();
            self.symbols.push(ParsedSymbol {
                name: name.clone(),
                kind: SymbolKind::Macro,
                line: ident.span().start().line,
                is_pub: true,
                signature: format!("macro_rules! {name}"),
                is_unsafe: false,
                calls: Vec::new(),
            });
        }
    }
}

/// Default file-size threshold for fast linear scanning on large repos (350 KB).
const FAST_SYN_FILE_BYTES: usize = 350 * 1024;
/// Deep analysis threshold (4 MB) so even massive files get full `syn` AST parsing.
const DEEP_SYN_FILE_BYTES: usize = 4 * 1024 * 1024;

#[allow(dead_code)]
pub fn parse_rust_source(
    path: &Path,
    rel_path: String,
    crate_name: String,
    module_path: String,
    is_entry: bool,
    source: &str,
) -> ParsedFile {
    parse_rust_source_with_mode(
        path,
        rel_path,
        crate_name,
        module_path,
        is_entry,
        source,
        false,
    )
}

pub fn parse_rust_source_with_mode(
    path: &Path,
    rel_path: String,
    crate_name: String,
    module_path: String,
    is_entry: bool,
    source: &str,
    deep_analysis: bool,
) -> ParsedFile {
    let loc = source.lines().count();
    let max_bytes = if deep_analysis {
        DEEP_SYN_FILE_BYTES
    } else {
        FAST_SYN_FILE_BYTES
    };

    if source.len() > max_bytes {
        return fallback_scan(
            path,
            rel_path,
            crate_name,
            module_path,
            is_entry,
            source,
            None,
        );
    }

    match syn::parse_file(source) {
        Ok(ast) => {
            let mut visitor = FileVisitor {
                path,
                rel_path: &rel_path,
                mod_decls: Vec::new(),
                use_paths: Vec::new(),
                symbols: Vec::new(),
                trait_impls: Vec::new(),
                complexity: 1,
                unsafe_count: 0,
            };
            visitor.visit_file(&ast);
            let FileVisitor {
                mod_decls,
                use_paths,
                symbols,
                trait_impls,
                complexity,
                unsafe_count,
                ..
            } = visitor;

            let ffi_refs = extract_rust_ffi_refs(source);
            ParsedFile {
                path: path.to_path_buf(),
                rel_path,
                crate_name,
                module_path,
                language: SourceLanguage::Rust,
                is_entry,
                loc,
                complexity,
                unsafe_count,
                mod_decls,
                use_paths,
                ffi_refs,
                symbols,
                trait_impls,
                parse_error: None,
                symlink_target: None,
            }
        }
        Err(err) => fallback_scan(
            path,
            rel_path,
            crate_name,
            module_path,
            is_entry,
            source,
            Some(format!("Syntax error: {err}")),
        ),
    }
}

fn fallback_scan(
    path: &Path,
    rel_path: String,
    crate_name: String,
    module_path: String,
    is_entry: bool,
    source: &str,
    parse_error: Option<String>,
) -> ParsedFile {
    let mut mod_decls = Vec::new();
    let mut use_paths = Vec::new();
    let mut symbols = Vec::new();
    let mut unsafe_count = 0usize;

    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.starts_with("//") {
            continue;
        }
        if line.contains("unsafe ") || line.contains("unsafe{") {
            unsafe_count += 1;
        }
        let is_pub = line.starts_with("pub ");
        let stripped = line
            .strip_prefix("pub(crate) ")
            .or_else(|| line.strip_prefix("pub(super) "))
            .or_else(|| line.strip_prefix("pub "))
            .unwrap_or(line);

        if let Some(rest) = stripped.strip_prefix("mod ") {
            if let Some(name) = rest.split([';', '{', ' ']).next()
                && !name.is_empty()
            {
                mod_decls.push(name.to_owned());
            }
        } else if let Some(rest) = stripped.strip_prefix("use ") {
            let cleaned = rest.trim_end_matches(';').trim();
            if !cleaned.is_empty() {
                use_paths.push(cleaned.to_owned());
            }
        } else if let Some(rest) = stripped
            .strip_prefix("async fn ")
            .or_else(|| stripped.strip_prefix("unsafe fn "))
            .or_else(|| stripped.strip_prefix("fn "))
        {
            if let Some(name) = rest.split(['(', '<', ' ']).next()
                && !name.is_empty()
            {
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind: SymbolKind::Function,
                    line: line_no,
                    is_pub,
                    signature: format!("fn {name}(...)"),
                    is_unsafe: stripped.starts_with("unsafe "),
                    calls: Vec::new(),
                });
            }
        } else if let Some(rest) = stripped.strip_prefix("struct ") {
            if let Some(name) = rest.split(['{', '(', '<', ';', ' ']).next()
                && !name.is_empty()
            {
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind: SymbolKind::Struct,
                    line: line_no,
                    is_pub,
                    signature: format!("struct {name}"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
            }
        } else if let Some(rest) = stripped.strip_prefix("trait ")
            && let Some(name) = rest.split(['{', '<', ':', ' ']).next()
            && !name.is_empty()
        {
            symbols.push(ParsedSymbol {
                name: name.to_owned(),
                kind: SymbolKind::Trait,
                line: line_no,
                is_pub,
                signature: format!("trait {name}"),
                is_unsafe: false,
                calls: Vec::new(),
            });
        }
    }

    ParsedFile {
        path: path.to_path_buf(),
        rel_path,
        crate_name,
        module_path,
        language: SourceLanguage::Rust,
        is_entry,
        loc: source.lines().count(),
        complexity: 1,
        unsafe_count,
        mod_decls,
        use_paths,
        ffi_refs: extract_rust_ffi_refs(source),
        symbols,
        trait_impls: Vec::new(),
        parse_error,
        symlink_target: None,
    }
}

/// Extracts C/C++ file path references (e.g. `cc::Build::file("foo.c")`, `bindgen::header("foo.h")`)
/// and `extern "C"` function names so Rust <-> C/C++ FFI edges can be linked in hybrid projects.
fn extract_rust_ffi_refs(source: &str) -> Vec<String> {
    let mut refs = Vec::new();
    let mut in_extern_c = false;
    let mut pending_extern_c = false;
    let mut brace_depth = 0i32;

    let push_ffi_fn = |line: &str, refs: &mut Vec<String>| {
        if let Some(after_fn) = line.split("fn ").nth(1)
            && let Some(sym) = after_fn.split(['(', '<', ' ']).next()
            && !sym.is_empty()
            && sym.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            let key = format!("ffi:{sym}");
            if !refs.contains(&key) {
                refs.push(key);
            }
        }
    };

    for raw_line in source.lines() {
        let line = raw_line.trim();
        if line.starts_with("//") {
            continue;
        }
        let mut rest = line;
        while let Some((_, after_q)) = rest.split_once('"') {
            if let Some((quoted, tail)) = after_q.split_once('"') {
                let lower = quoted.to_ascii_lowercase();
                if (lower.ends_with(".c")
                    || lower.ends_with(".h")
                    || lower.ends_with(".cpp")
                    || lower.ends_with(".cc")
                    || lower.ends_with(".cxx")
                    || lower.ends_with(".hpp")
                    || lower.ends_with(".hh"))
                    && !quoted.contains(' ')
                {
                    let normalized = quoted.replace('\\', "/");
                    if !refs.iter().any(|r| r == &normalized) {
                        refs.push(normalized);
                    }
                }
                rest = tail;
            } else {
                break;
            }
        }

        // Extract explicit `#[link_name = "sym"]` and `#[export_name = "sym"]` FFI symbols
        for attr_kw in ["link_name", "export_name"] {
            if let Some((_, after_kw)) = line.split_once(attr_kw)
                && let Some((_, after_eq)) = after_kw.split_once('=')
                && let Some((_, after_q)) = after_eq.split_once('"')
                && let Some((sym, _)) = after_q.split_once('"')
                && !sym.is_empty()
                && sym.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                let key = format!("ffi:{sym}");
                if !refs.contains(&key) {
                    refs.push(key);
                }
            }
        }

        if line.contains("extern \"C\"") {
            if line.contains("fn ") {
                // Single-line C ABI export or function item: `pub extern "C" fn exported(...)`
                push_ffi_fn(line, &mut refs);
            } else if line.contains('{') {
                in_extern_c = true;
                pending_extern_c = false;
                brace_depth = 0;
            } else {
                pending_extern_c = true;
            }
        } else if pending_extern_c {
            if line.contains('{') {
                in_extern_c = true;
                pending_extern_c = false;
                brace_depth = 0;
            } else if line.contains(';') {
                pending_extern_c = false;
            }
        }

        if in_extern_c {
            brace_depth += line.chars().filter(|&c| c == '{').count() as i32;
            brace_depth -= line.chars().filter(|&c| c == '}').count() as i32;
            push_ffi_fn(line, &mut refs);
            if brace_depth <= 0 {
                in_extern_c = false;
            }
        }
    }
    refs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rust_symbols_unsafe_and_trait_impls() {
        let src = r#"
            mod helper;
            use crate::graph::builder;

            pub trait Node {
                fn id(&self) -> usize;
            }

            pub struct FileNode;

            impl Node for FileNode {
                fn id(&self) -> usize { 1 }
            }

            pub fn run() {
                unsafe { std::ptr::null::<u8>(); }
                helper_call();
            }
        "#;
        let parsed = parse_rust_source(
            Path::new("src/main.rs"),
            "src/main.rs".into(),
            "demo".into(),
            "crate".into(),
            true,
            src,
        );
        assert!(parsed.parse_error.is_none());
        assert_eq!(parsed.mod_decls, vec!["helper"]);
        assert_eq!(parsed.unsafe_count, 1);
        assert_eq!(parsed.trait_impls.len(), 1);
        assert_eq!(parsed.trait_impls[0].trait_name, "Node");
        assert_eq!(parsed.trait_impls[0].target_type, "FileNode");
        assert!(parsed.symbols.iter().any(|s| s.name == "run"));
    }

    #[test]
    fn sequential_parses_report_exact_one_based_lines() {
        let f1 = "fn a() {}\n\n\nfn b() {}\n";
        let f2 = "// comment\n// comment 2\npub fn target_fn() {}\n";
        let p1 = parse_rust_source(
            Path::new("a.rs"),
            "a.rs".into(),
            "c".into(),
            "crate".into(),
            false,
            f1,
        );
        let p2 = parse_rust_source(
            Path::new("b.rs"),
            "b.rs".into(),
            "c".into(),
            "crate".into(),
            false,
            f2,
        );
        assert_eq!(p1.symbols.iter().find(|s| s.name == "b").unwrap().line, 4);
        assert_eq!(
            p2.symbols
                .iter()
                .find(|s| s.name == "target_fn")
                .unwrap()
                .line,
            3
        );
    }

    #[test]
    fn recovers_gracefully_on_syntax_error() {
        let broken = "pub fn broken_fn( { let x = ; \n pub struct StillFound { ";
        let parsed = parse_rust_source(
            Path::new("src/bad.rs"),
            "src/bad.rs".into(),
            "demo".into(),
            "crate::bad".into(),
            false,
            broken,
        );
        assert!(parsed.parse_error.is_some());
        assert!(parsed.symbols.iter().any(|s| s.name == "broken_fn"));
        assert!(parsed.symbols.iter().any(|s| s.name == "StillFound"));
    }

    #[test]
    fn extracts_multiline_extern_c_and_exported_c_abi_fns() {
        let src = r#"
            extern "C"
            {
                fn imported_from_c(x: i32) -> i32;
            }
            #[no_mangle]
            pub extern "C" fn exported_to_c(v: i32) -> i32 { v }
            const HDR1: &str = "csrc\\codec.h";
            const HDR2: &str = "csrc/codec.h";
        "#;
        let refs = extract_rust_ffi_refs(src);
        assert!(refs.iter().any(|r| r == "ffi:imported_from_c"));
        assert!(refs.iter().any(|r| r == "ffi:exported_to_c"));
        assert_eq!(refs.iter().filter(|r| r.as_str() == "csrc/codec.h").count(), 1);
    }
}
