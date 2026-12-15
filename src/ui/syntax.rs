use egui::text::LayoutJob;
use egui::{Color32, FontFamily, FontId, TextFormat};

use crate::parser::SourceLanguage;
use crate::theme::ThemePalette;

const RUST_KEYWORDS: &[&str] = &[
    // Rust
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
    "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true",
    "type", "unsafe", "use", "where", "while",
    // C / C++ / JS / TS / Python / Go / Java / C#
    "auto", "case", "catch", "class", "constexpr", "def", "default", "defer", "delete", "do",
    "elif", "except", "export", "extends", "final", "finally", "from", "func", "function", "go",
    "goto", "implements", "import", "include", "inline", "interface", "lambda", "namespace",
    "new", "nil", "None", "null", "override", "package", "pass", "private", "protected", "public",
    "raise", "range", "record", "select", "sizeof", "switch", "template", "this", "throw", "try",
    "typedef", "typename", "undefined", "union", "using", "var", "virtual", "void", "with", "yield",
];

const RUST_PRIMITIVES: &[&str] = &[
    "bool", "char", "str", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64",
    "u128", "usize", "f32", "f64", "Option", "Result", "String", "Vec", "HashMap", "HashSet",
    "Box", "Arc", "Rc", "Path", "PathBuf",
    // Polyglot common built-in types
    "int", "long", "short", "float", "double", "unsigned", "signed", "size_t", "uint8_t",
    "uint16_t", "uint32_t", "uint64_t", "int32_t", "int64_t", "number", "string", "boolean",
    "any", "unknown", "never", "Promise", "Array", "Record", "dict", "list", "tuple", "set",
    "byte", "rune", "error", "Object", "List", "Map",
];

pub fn highlight_rust_code(
    code: &str,
    palette: &ThemePalette,
    font_size: f32,
    lang: Option<SourceLanguage>,
) -> LayoutJob {
    highlight_rust_code_with_highlight(code, palette, font_size, None, None, lang)
}

pub fn highlight_rust_code_with_highlight(
    code: &str,
    palette: &ThemePalette,
    font_size: f32,
    highlight_line: Option<usize>,
    highlight_symbol: Option<&str>,
    lang: Option<SourceLanguage>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font_id = FontId::new(font_size, FontFamily::Monospace);
    let syn = &palette.syntax;

    let line_bg = Color32::from_rgba_unmultiplied(
        palette.accent.r(),
        palette.accent.g(),
        palette.accent.b(),
        if palette.is_dark { 36 } else { 28 },
    );
    let sym_bg = Color32::from_rgba_unmultiplied(
        palette.accent.r(),
        palette.accent.g(),
        palette.accent.b(),
        if palette.is_dark { 100 } else { 76 },
    );

    let sym_short = highlight_symbol.map(|s| s.rsplit("::").next().unwrap_or(s));
    let mut in_block_comment = false;

    let lines: Vec<&str> = code.split('\n').collect();
    let total_lines = lines.len();

    // Process strictly line-by-line so line numbers can NEVER drift across strings or comments
    for (idx, line) in lines.into_iter().enumerate() {
        let line_no = idx + 1;
        let is_hl_line = highlight_line == Some(line_no);

        let make_fmt = |color: Color32, token: &str| {
            let mut fmt = TextFormat::simple(font_id.clone(), color);
            if is_hl_line {
                if sym_short.is_some_and(|s| token == s) {
                    fmt.background = sym_bg;
                } else {
                    fmt.background = line_bg;
                }
            }
            fmt
        };

        let bytes = line.as_bytes();
        let len = bytes.len();
        let mut i = 0;

        while i < len {
            // Continue multi-line block comment
            if in_block_comment {
                let start = i;
                while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    in_block_comment = false;
                } else {
                    i = len;
                }
                let tok = &line[start..i];
                job.append(tok, 0.0, make_fmt(syn.comment, tok));
                continue;
            }

            // Line comment
            if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
                let tok = &line[i..];
                job.append(tok, 0.0, make_fmt(syn.comment, tok));
                break;
            }

            // Block comment start
            if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                let start = i;
                i += 2;
                while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                } else {
                    i = len;
                    in_block_comment = true;
                }
                let tok = &line[start..i];
                job.append(tok, 0.0, make_fmt(syn.comment, tok));
                continue;
            }

            // Attribute #[...] / #![...], C/C++ preprocessor (#include/#define/...), or Python/config # comment
            if bytes[i] == b'#' {
                if i + 1 < len && (bytes[i + 1] == b'[' || bytes[i + 1] == b'!') {
                    let tok = &line[i..];
                    job.append(tok, 0.0, make_fmt(syn.attribute, tok));
                    break;
                }
                if matches!(lang, Some(SourceLanguage::C | SourceLanguage::Cpp)) {
                    let tok = &line[i..];
                    job.append(tok, 0.0, make_fmt(syn.attribute, tok));
                    break;
                }
                if !matches!(lang, Some(SourceLanguage::Rust)) {
                    let tok = &line[i..];
                    job.append(tok, 0.0, make_fmt(syn.comment, tok));
                    break;
                }
            }

            // Double-quoted or JS/TS template backtick string literal (bounded to current line)
            if bytes[i] == b'"'
                || (bytes[i] == b'`'
                    && matches!(
                        lang,
                        Some(SourceLanguage::JavaScript | SourceLanguage::TypeScript)
                    ))
            {
                let quote = bytes[i];
                let start = i;
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' && i + 1 < len {
                        i += 2;
                    } else if bytes[i] == quote {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
                let tok = &line[start..i];
                job.append(tok, 0.0, make_fmt(syn.string, tok));
                continue;
            }

            // Single-quoted string (JS/TS/Python) OR Rust char literal ('x', '\n') / lifetime ('a, 'static)
            if bytes[i] == b'\'' {
                let start = i;
                if matches!(
                    lang,
                    Some(
                        SourceLanguage::JavaScript
                            | SourceLanguage::TypeScript
                            | SourceLanguage::Python
                    )
                ) {
                    i += 1;
                    while i < len {
                        if bytes[i] == b'\\' && i + 1 < len {
                            i += 2;
                        } else if bytes[i] == b'\'' {
                            i += 1;
                            break;
                        } else {
                            i += 1;
                        }
                    }
                    let tok = &line[start..i];
                    job.append(tok, 0.0, make_fmt(syn.string, tok));
                    continue;
                }
                // Escaped char literal like '\n', '\\', '\''
                if i + 3 < len && bytes[i + 1] == b'\\' && bytes[i + 3] == b'\'' {
                    i += 4;
                    let tok = &line[start..i];
                    job.append(tok, 0.0, make_fmt(syn.string, tok));
                    continue;
                }
                // Single-byte char literal like '"', 'a', ';'
                if i + 2 < len && bytes[i + 1] != b'\\' && bytes[i + 2] == b'\'' {
                    i += 3;
                    let tok = &line[start..i];
                    job.append(tok, 0.0, make_fmt(syn.string, tok));
                    continue;
                }
                // Lifetime 'a
                i += 1;
                if i < len && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
                    while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                        i += 1;
                    }
                    let tok = &line[start..i];
                    job.append(tok, 0.0, make_fmt(syn.lifetime, tok));
                } else {
                    let tok = &line[start..i];
                    job.append(tok, 0.0, make_fmt(syn.plain, tok));
                }
                continue;
            }

            // Number
            if bytes[i].is_ascii_digit() {
                let start = i;
                while i < len
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
                {
                    i += 1;
                }
                let tok = &line[start..i];
                job.append(tok, 0.0, make_fmt(syn.number, tok));
                continue;
            }

            // Identifier / keyword / type / macro / fn call
            if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
                let start = i;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let word = &line[start..i];
                let next_byte = bytes.get(i).copied();
                let color = if RUST_KEYWORDS.contains(&word) {
                    syn.keyword
                } else if next_byte == Some(b'!') {
                    i += 1;
                    syn.macro_call
                } else if RUST_PRIMITIVES.contains(&word)
                    || word
                        .chars()
                        .next()
                        .map(|c| c.is_ascii_uppercase())
                        .unwrap_or(false)
                {
                    syn.type_name
                } else if next_byte == Some(b'(') {
                    syn.function
                } else {
                    syn.plain
                };
                let tok = &line[start..i];
                job.append(tok, 0.0, make_fmt(color, tok));
                continue;
            }

            // UTF-8 safe single-char advance
            let start = i;
            let ch = line[i..].chars().next().unwrap_or(' ');
            i += ch.len_utf8();
            let tok = &line[start..i];
            job.append(tok, 0.0, make_fmt(syn.plain, tok));
        }

        if idx + 1 < total_lines {
            job.append("\n", 0.0, TextFormat::simple(font_id.clone(), syn.plain));
        }
    }

    job
}
