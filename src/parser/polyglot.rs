use std::path::Path;

use crate::parser::{ParsedFile, ParsedSymbol, SourceLanguage, SymbolKind};

/// Fast, stack-safe, line-accurate parser for non-Rust source files:
/// C, C++, JavaScript, TypeScript, Python, Go, Java, and C#.
pub fn parse_polyglot_source(
    path: &Path,
    rel_path: String,
    crate_name: String,
    module_path: String,
    language: SourceLanguage,
    is_entry: bool,
    source: &str,
) -> ParsedFile {
    let mut use_paths = Vec::new();
    let mut ffi_refs = Vec::new();
    let mut symbols = Vec::new();
    let mut complexity = 1usize;
    let mut unsafe_count = 0usize;

    match language {
        SourceLanguage::C | SourceLanguage::Cpp => parse_c_cpp(
            source,
            &mut use_paths,
            &mut ffi_refs,
            &mut symbols,
            &mut complexity,
        ),
        SourceLanguage::JavaScript | SourceLanguage::TypeScript => {
            parse_js_ts(source, &mut use_paths, &mut symbols, &mut complexity)
        }
        SourceLanguage::Python => {
            parse_python(source, &mut use_paths, &mut symbols, &mut complexity)
        }
        SourceLanguage::Go => parse_go(source, &mut use_paths, &mut symbols, &mut complexity),
        SourceLanguage::Java | SourceLanguage::CSharp => parse_java_csharp(
            source,
            &mut use_paths,
            &mut symbols,
            &mut complexity,
            &mut unsafe_count,
        ),
        _ => {}
    }

    ParsedFile {
        path: path.to_path_buf(),
        rel_path,
        crate_name,
        module_path,
        language,
        is_entry,
        loc: source.lines().count(),
        complexity,
        unsafe_count,
        mod_decls: Vec::new(),
        use_paths,
        ffi_refs,
        symbols,
        trait_impls: Vec::new(),
        parse_error: None,
        symlink_target: None,
    }
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_' || first == '$')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
}

fn count_branch_complexity(line: &str) -> usize {
    let mut c = 0;
    for kw in ["if ", "if(", "for ", "for(", "while ", "while(", "switch ", "case ", "catch ", "elif ", "match "] {
        if line.contains(kw) {
            c += 1;
        }
    }
    c
}

fn parse_c_cpp(
    source: &str,
    use_paths: &mut Vec<String>,
    ffi_refs: &mut Vec<String>,
    symbols: &mut Vec<ParsedSymbol>,
    complexity: &mut usize,
) {
    let mut in_block_comment = false;
    for (idx, raw) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if in_block_comment {
            if line.contains("*/") {
                in_block_comment = false;
            }
            continue;
        }
        if line.starts_with("/*") {
            if !line.contains("*/") {
                in_block_comment = true;
            }
            continue;
        }
        if line.starts_with("//") {
            continue;
        }

        *complexity += count_branch_complexity(line);

        // #include "foo/bar.h" or #include <foo.h>
        if let Some(rest) = line.strip_prefix("#include") {
            let r = rest.trim();
            if let Some(inner) = r.strip_prefix('"').and_then(|s| s.split('"').next()) {
                if !inner.is_empty() {
                    use_paths.push(inner.replace('\\', "/"));
                }
            } else if let Some(inner) = r.strip_prefix('<').and_then(|s| s.split('>').next())
                && !inner.is_empty()
            {
                use_paths.push(inner.replace('\\', "/"));
            }
            continue;
        }

        // #define MACRO_NAME
        if let Some(rest) = line.strip_prefix("#define ") {
            if let Some(name) = rest.split(['(', ' ', '\t']).next()
                && is_ident(name)
            {
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind: SymbolKind::Macro,
                    line: line_no,
                    is_pub: true,
                    signature: format!("#define {name}"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
            }
            continue;
        }

        // struct / class / enum / namespace
        for (kw, kind) in [
            ("struct ", SymbolKind::Struct),
            ("class ", SymbolKind::Struct),
            ("union ", SymbolKind::Struct),
            ("enum class ", SymbolKind::Enum),
            ("enum ", SymbolKind::Enum),
        ] {
            if let Some(rest) = line
                .strip_prefix("typedef ")
                .unwrap_or(line)
                .strip_prefix(kw)
                && let Some(name) = rest.split(['{', ':', ';', ' ', '<']).next()
                && is_ident(name)
            {
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind,
                    line: line_no,
                    is_pub: true,
                    signature: format!("{kw}{name}"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
                break;
            }
        }

        // C/C++ function declarations & definitions (skip control flow, assignments, and calls)
        if line.contains('(')
            && !line.starts_with('#')
            && (line.ends_with('{') || line.ends_with('}') || line.ends_with(')') || line.ends_with(';'))
            && let Some((before_paren, after_paren)) = line.split_once('(')
            && !before_paren.contains('=')
            && !before_paren.contains('.')
            && !before_paren.contains("->")
            && !before_paren.contains(';')
        {
            let after_trim = after_paren.trim_start();
            let looks_like_value_call = line.ends_with(';')
                && (after_trim.starts_with(|c: char| c.is_ascii_digit())
                    || after_trim.starts_with('"')
                    || after_trim.starts_with('\''));

            let tokens: Vec<&str> = before_paren.split_whitespace().collect();
            let first_tok = tokens.first().copied().unwrap_or("");
            let is_stmt_kw = matches!(
                first_tok,
                "if" | "for"
                    | "while"
                    | "switch"
                    | "return"
                    | "else"
                    | "case"
                    | "delete"
                    | "new"
                    | "throw"
                    | "typedef"
                    | "using"
                    | "sizeof"
                    | "co_return"
                    | "co_await"
                    | "catch"
                    | "goto"
                    | "do"
            );

            if !looks_like_value_call && !is_stmt_kw && tokens.len() >= 2 {
                let raw_name = tokens[tokens.len() - 1].trim_start_matches(['*', '&']);
                let clean_name = raw_name.rsplit("::").next().unwrap_or(raw_name);
                if is_ident(clean_name)
                    && !matches!(
                        clean_name,
                        "if" | "for"
                            | "while"
                            | "switch"
                            | "sizeof"
                            | "return"
                            | "delete"
                            | "new"
                            | "throw"
                            | "catch"
                            | "typedef"
                            | "using"
                    )
                {
                    let is_pub = !tokens.contains(&"static");
                    symbols.push(ParsedSymbol {
                        name: raw_name.to_owned(),
                        kind: SymbolKind::Function,
                        line: line_no,
                        is_pub,
                        signature: format!("{raw_name}(...)"),
                        is_unsafe: false,
                        calls: Vec::new(),
                    });
                    if is_pub && clean_name != "main" {
                        let key = format!("ffi:{clean_name}");
                        if !ffi_refs.contains(&key) {
                            ffi_refs.push(key);
                        }
                    }
                }
            }
        }
    }
}

fn parse_js_ts(
    source: &str,
    use_paths: &mut Vec<String>,
    symbols: &mut Vec<ParsedSymbol>,
    complexity: &mut usize,
) {
    for (idx, raw) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with('*') {
            continue;
        }
        *complexity += count_branch_complexity(line);

        // ES6 `import ... from '...'` / `export ... from '...'`
        if (line.starts_with("import ") || line.starts_with("export "))
            && let Some((_, after_from)) = line.split_once(" from ")
            && let Some(path) = extract_quoted(after_from)
        {
            use_paths.push(path);
            continue;
        }
        // Side-effect import: `import './styles.css'`
        if line.starts_with("import ")
            && (line.contains('\'') || line.contains('"'))
            && let Some(path) = extract_quoted(line)
        {
            use_paths.push(path);
            continue;
        }
        // CommonJS `require('...')`
        if let Some((_, after_req)) = line.split_once("require(")
            && let Some(path) = extract_quoted(after_req)
        {
            use_paths.push(path);
        }

        let is_pub = line.starts_with("export ");
        let stripped = line
            .strip_prefix("export default ")
            .or_else(|| line.strip_prefix("export "))
            .unwrap_or(line);

        if let Some(rest) = stripped
            .strip_prefix("async function ")
            .or_else(|| stripped.strip_prefix("function "))
        {
            if let Some(name) = rest.split(['(', '<', ' ']).next()
                && is_ident(name)
            {
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind: SymbolKind::Function,
                    line: line_no,
                    is_pub,
                    signature: format!("function {name}(...)"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
            }
        } else if let Some(rest) = stripped
            .strip_prefix("abstract class ")
            .or_else(|| stripped.strip_prefix("class "))
        {
            if let Some(name) = rest.split(['{', '<', ' ']).next()
                && is_ident(name)
            {
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind: SymbolKind::Struct,
                    line: line_no,
                    is_pub,
                    signature: format!("class {name}"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
            }
        } else if let Some(rest) = stripped.strip_prefix("interface ") {
            if let Some(name) = rest.split(['{', '<', ' ']).next()
                && is_ident(name)
            {
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind: SymbolKind::Trait,
                    line: line_no,
                    is_pub,
                    signature: format!("interface {name}"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
            }
        } else if let Some(rest) = stripped.strip_prefix("type ") {
            if let Some(name) = rest.split(['=', '<', ' ']).next()
                && is_ident(name)
            {
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind: SymbolKind::TypeAlias,
                    line: line_no,
                    is_pub,
                    signature: format!("type {name}"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
            }
        } else if let Some(rest) = stripped.strip_prefix("enum ") {
            if let Some(name) = rest.split(['{', ' ']).next()
                && is_ident(name)
            {
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind: SymbolKind::Enum,
                    line: line_no,
                    is_pub,
                    signature: format!("enum {name}"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
            }
        } else if let Some(rest) = stripped.strip_prefix("const ")
            && let Some(name) = rest.split(['=', ':', ' ']).next()
            && is_ident(name)
        {
            let is_arrow = line.contains("=>");
            symbols.push(ParsedSymbol {
                name: name.to_owned(),
                kind: if is_arrow {
                    SymbolKind::Function
                } else {
                    SymbolKind::Const
                },
                line: line_no,
                is_pub,
                signature: if is_arrow {
                    format!("const {name} = (...) =>")
                } else {
                    format!("const {name}")
                },
                is_unsafe: false,
                calls: Vec::new(),
            });
        }
    }
}

fn parse_python(
    source: &str,
    use_paths: &mut Vec<String>,
    symbols: &mut Vec<ParsedSymbol>,
    complexity: &mut usize,
) {
    for (idx, raw) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        *complexity += count_branch_complexity(line);

        if let Some(rest) = line.strip_prefix("from ") {
            if let Some((module, imported)) = rest.split_once(" import ") {
                let m = module.trim();
                if !m.is_empty() {
                    if m.chars().all(|c| c == '.') {
                        // Relative import like `from . import helpers, utils as u`
                        let clean_imp = imported.trim().trim_matches(['(', ')']);
                        for item in clean_imp.split(',') {
                            let ident = item.split_whitespace().next().unwrap_or("");
                            if is_ident(ident) {
                                use_paths.push(format!("{m}{ident}"));
                            }
                        }
                    } else {
                        use_paths.push(m.to_owned());
                    }
                }
            }
        } else if let Some(rest) = line.strip_prefix("import ") {
            for part in rest.split(',') {
                let m = part.split_whitespace().next().unwrap_or("");
                if !m.is_empty() {
                    use_paths.push(m.to_owned());
                }
            }
        } else if let Some(rest) = line
            .strip_prefix("async def ")
            .or_else(|| line.strip_prefix("def "))
        {
            if let Some(name) = rest.split(['(', ':']).next()
                && is_ident(name)
            {
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind: SymbolKind::Function,
                    line: line_no,
                    is_pub: !name.starts_with('_'),
                    signature: format!("def {name}(...)"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
            }
        } else if let Some(rest) = line.strip_prefix("class ")
            && let Some(name) = rest.split(['(', ':']).next()
            && is_ident(name)
        {
            symbols.push(ParsedSymbol {
                name: name.to_owned(),
                kind: SymbolKind::Struct,
                line: line_no,
                is_pub: !name.starts_with('_'),
                signature: format!("class {name}"),
                is_unsafe: false,
                calls: Vec::new(),
            });
        }
    }
}

fn parse_go(
    source: &str,
    use_paths: &mut Vec<String>,
    symbols: &mut Vec<ParsedSymbol>,
    complexity: &mut usize,
) {
    let mut in_import_block = false;
    for (idx, raw) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        *complexity += count_branch_complexity(line);

        if line.starts_with("import (") || line == "import (" {
            in_import_block = true;
            continue;
        }
        if in_import_block {
            if line.starts_with(')') {
                in_import_block = false;
            } else if let Some(p) = extract_quoted(line) {
                use_paths.push(p);
            }
            continue;
        }
        if line.starts_with("import ")
            && let Some(p) = extract_quoted(line)
        {
            use_paths.push(p);
            continue;
        }

        if let Some(rest) = line.strip_prefix("func ") {
            let after_recv = if rest.starts_with('(') {
                rest.split_once(')').map(|(_, tail)| tail.trim()).unwrap_or(rest)
            } else {
                rest
            };
            if let Some(name) = after_recv.split(['(', '[']).next()
                && is_ident(name)
            {
                let is_pub = name.chars().next().is_some_and(|c| c.is_ascii_uppercase());
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind: SymbolKind::Function,
                    line: line_no,
                    is_pub,
                    signature: format!("func {name}(...)"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
            }
        } else if let Some(rest) = line.strip_prefix("type ") {
            let mut parts = rest.split_whitespace();
            if let (Some(name), Some(kind_tok)) = (parts.next(), parts.next())
                && is_ident(name)
            {
                let kind = if kind_tok.starts_with("struct") {
                    SymbolKind::Struct
                } else if kind_tok.starts_with("interface") {
                    SymbolKind::Trait
                } else {
                    SymbolKind::TypeAlias
                };
                let is_pub = name.chars().next().is_some_and(|c| c.is_ascii_uppercase());
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind,
                    line: line_no,
                    is_pub,
                    signature: format!("type {name} {kind_tok}"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
            }
        }
    }
}

fn parse_java_csharp(
    source: &str,
    use_paths: &mut Vec<String>,
    symbols: &mut Vec<ParsedSymbol>,
    complexity: &mut usize,
    unsafe_count: &mut usize,
) {
    for (idx, raw) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") || line.starts_with('*') {
            continue;
        }
        *complexity += count_branch_complexity(line);
        if line.contains("unsafe ") || line.contains("unsafe{") {
            *unsafe_count += 1;
        }

        if let Some(rest) = line
            .strip_prefix("import ")
            .or_else(|| line.strip_prefix("using "))
        {
            let cleaned = rest.trim_end_matches(';').trim();
            if !cleaned.is_empty() && !cleaned.starts_with('(') {
                use_paths.push(cleaned.to_owned());
            }
            continue;
        }

        let is_pub = line.starts_with("public ");
        for (kw, kind) in [
            ("class ", SymbolKind::Struct),
            ("record ", SymbolKind::Struct),
            ("struct ", SymbolKind::Struct),
            ("interface ", SymbolKind::Trait),
            ("enum ", SymbolKind::Enum),
        ] {
            if let Some((_, after)) = line.split_once(kw)
                && let Some(name) = after.split(['{', '<', ':', ' ', '(']).next()
                && is_ident(name)
            {
                symbols.push(ParsedSymbol {
                    name: name.to_owned(),
                    kind,
                    line: line_no,
                    is_pub,
                    signature: format!("{kw}{name}"),
                    is_unsafe: false,
                    calls: Vec::new(),
                });
                break;
            }
        }
    }
}

fn extract_quoted(s: &str) -> Option<String> {
    for q in ['"', '\''] {
        if let Some((_, after)) = s.split_once(q)
            && let Some((inner, _)) = after.split_once(q)
            && !inner.is_empty()
        {
            return Some(inner.to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_c_js_python_and_go_sources() {
        let c_src = "#include \"codec.h\"\nstruct Frame { int len; };\nint decode_frame(const void* buf) { if (buf) return 1; return 0; }\n";
        let cf = parse_polyglot_source(
            Path::new("csrc/codec.c"),
            "csrc/codec.c".into(),
            "csrc".into(),
            "csrc::codec".into(),
            SourceLanguage::C,
            false,
            c_src,
        );
        assert!(cf.use_paths.iter().any(|p| p == "codec.h"));
        assert!(cf.symbols.iter().any(|s| s.name == "decode_frame"));
        assert!(cf.ffi_refs.iter().any(|r| r == "ffi:decode_frame"));

        let ts_src = "import { api } from './api';\nexport interface User { id: number }\nexport async function fetchUser() { return api(); }\n";
        let tf = parse_polyglot_source(
            Path::new("web/user.ts"),
            "web/user.ts".into(),
            "web".into(),
            "web::user".into(),
            SourceLanguage::TypeScript,
            false,
            ts_src,
        );
        assert!(tf.use_paths.iter().any(|p| p == "./api"));
        assert!(tf.symbols.iter().any(|s| s.name == "User" && s.kind == SymbolKind::Trait));
        assert!(tf.symbols.iter().any(|s| s.name == "fetchUser" && s.kind == SymbolKind::Function));

        let py_src = "from .engine import Runner\nclass Pipeline:\n    pass\ndef run_all():\n    pass\n";
        let pf = parse_polyglot_source(
            Path::new("py/main.py"),
            "py/main.py".into(),
            "py".into(),
            "py::main".into(),
            SourceLanguage::Python,
            true,
            py_src,
        );
        assert!(pf.use_paths.iter().any(|p| p == ".engine"));
        assert!(pf.symbols.iter().any(|s| s.name == "Pipeline"));
        assert!(pf.symbols.iter().any(|s| s.name == "run_all"));

        let go_src = "package main\nimport (\n    \"fmt\"\n    \"myproj/pkg/net\"\n)\ntype Server struct{}\nfunc (s *Server) Start() {}\n";
        let gf = parse_polyglot_source(
            Path::new("cmd/main.go"),
            "cmd/main.go".into(),
            "cmd".into(),
            "cmd::main".into(),
            SourceLanguage::Go,
            true,
            go_src,
        );
        assert!(gf.use_paths.iter().any(|p| p == "myproj/pkg/net"));
        assert!(gf.symbols.iter().any(|s| s.name == "Server" && s.kind == SymbolKind::Struct));
        assert!(gf.symbols.iter().any(|s| s.name == "Start" && s.is_pub));
    }

    #[test]
    fn avoids_c_cpp_false_positives_and_parses_python_dot_imports() {
        let cpp_src = "int main() {\n    int x = compute(42);\n    std::vector<int> v(10);\n    return x;\n}\nint real_api(int n);\n";
        let cf = parse_polyglot_source(
            Path::new("native/app.cpp"),
            "native/app.cpp".into(),
            "native".into(),
            "native::app".into(),
            SourceLanguage::Cpp,
            false,
            cpp_src,
        );
        assert!(cf.symbols.iter().any(|s| s.name == "real_api"));
        assert!(!cf.symbols.iter().any(|s| s.name == "compute"));
        assert!(!cf.symbols.iter().any(|s| s.name == "v"));
        assert!(cf.ffi_refs.iter().any(|r| r == "ffi:real_api"));
        assert!(!cf.ffi_refs.iter().any(|r| r == "ffi:main"));

        let py_src = "from . import helpers, utils as u\nfrom .. import config\n";
        let pf = parse_polyglot_source(
            Path::new("pkg/sub/mod.py"),
            "pkg/sub/mod.py".into(),
            "pkg".into(),
            "pkg::sub::mod".into(),
            SourceLanguage::Python,
            false,
            py_src,
        );
        assert!(pf.use_paths.iter().any(|p| p == ".helpers"));
        assert!(pf.use_paths.iter().any(|p| p == ".utils"));
        assert!(pf.use_paths.iter().any(|p| p == "..config"));
    }
}
