use egui::text::LayoutJob;
use egui::{FontFamily, FontId, TextFormat};

use crate::theme::ThemePalette;

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
    "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true",
    "type", "unsafe", "use", "where", "while",
];

const RUST_PRIMITIVES: &[&str] = &[
    "bool", "char", "str", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64",
    "u128", "usize", "f32", "f64", "Option", "Result", "String", "Vec", "HashMap", "HashSet",
    "Box", "Arc", "Rc", "Path", "PathBuf",
];

pub fn highlight_rust_code(code: &str, palette: &ThemePalette, font_size: f32) -> LayoutJob {
    highlight_rust_code_with_highlight(code, palette, font_size, None, None)
}

pub fn highlight_rust_code_with_highlight(
    code: &str,
    palette: &ThemePalette,
    font_size: f32,
    highlight_line: Option<usize>,
    highlight_symbol: Option<&str>,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font_id = FontId::new(font_size, FontFamily::Monospace);
    let syn = &palette.syntax;

    let line_bg = egui::Color32::from_rgba_unmultiplied(
        palette.accent.r(),
        palette.accent.g(),
        palette.accent.b(),
        if palette.is_dark { 36 } else { 28 },
    );
    let sym_bg = egui::Color32::from_rgba_unmultiplied(
        palette.accent.r(),
        palette.accent.g(),
        palette.accent.b(),
        if palette.is_dark { 95 } else { 72 },
    );

    let sym_short = highlight_symbol.map(|s| s.rsplit("::").next().unwrap_or(s));

    let make_fmt = |color: egui::Color32, line_no: usize, token: &str| {
        let mut fmt = TextFormat::simple(font_id.clone(), color);
        if highlight_line == Some(line_no) {
            if sym_short.is_some_and(|s| token == s) {
                fmt.background = sym_bg;
            } else {
                fmt.background = line_bg;
            }
        }
        fmt
    };

    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut cur_line = 1usize;

    while i < len {
        // Track newlines cleanly so line-based highlight stays 100% exact at every zoom
        if bytes[i] == b'\n' {
            job.append("\n", 0.0, TextFormat::simple(font_id.clone(), syn.plain));
            cur_line += 1;
            i += 1;
            continue;
        }

        // Line comment
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            let tok = &code[start..i];
            job.append(tok, 0.0, make_fmt(syn.comment, cur_line, tok));
            continue;
        }

        // Block comment
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    cur_line += 1;
                }
                i += 1;
            }
            i = (i + 2).min(len);
            let tok = &code[start..i];
            job.append(tok, 0.0, make_fmt(syn.comment, cur_line, tok));
            continue;
        }

        // Attribute #[...]
        if bytes[i] == b'#' && i + 1 < len && (bytes[i + 1] == b'[' || bytes[i + 1] == b'!') {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            let tok = &code[start..i];
            job.append(tok, 0.0, make_fmt(syn.attribute, cur_line, tok));
            continue;
        }

        // String literal
        if bytes[i] == b'"' {
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\n' {
                    cur_line += 1;
                }
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            let tok = &code[start..i];
            job.append(tok, 0.0, make_fmt(syn.string, cur_line, tok));
            continue;
        }

        // Lifetime or char literal
        if bytes[i] == b'\'' {
            let start = i;
            i += 1;
            if i < len && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') {
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                if i < len && bytes[i] == b'\'' {
                    i += 1;
                    let tok = &code[start..i];
                    job.append(tok, 0.0, make_fmt(syn.string, cur_line, tok));
                } else {
                    let tok = &code[start..i];
                    job.append(tok, 0.0, make_fmt(syn.lifetime, cur_line, tok));
                }
                continue;
            } else {
                let tok = &code[start..i];
                job.append(tok, 0.0, make_fmt(syn.plain, cur_line, tok));
                continue;
            }
        }

        // Number
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
            let tok = &code[start..i];
            job.append(tok, 0.0, make_fmt(syn.number, cur_line, tok));
            continue;
        }

        // Identifier / keyword / type / macro / fn call
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &code[start..i];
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
            let tok = &code[start..i];
            job.append(tok, 0.0, make_fmt(color, cur_line, tok));
            continue;
        }

        // Non-ASCII UTF-8 safe advance
        let start = i;
        let ch = code[i..].chars().next().unwrap_or(' ');
        i += ch.len_utf8();
        let tok = &code[start..i];
        job.append(tok, 0.0, make_fmt(syn.plain, cur_line, tok));
    }

    job
}
