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
    let mut job = LayoutJob::default();
    let font_id = FontId::new(font_size, FontFamily::Monospace);
    let syn = &palette.syntax;

    let bytes = code.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        // Line comment
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            job.append(
                &code[start..i],
                0.0,
                TextFormat::simple(font_id.clone(), syn.comment),
            );
            continue;
        }

        // Block comment
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            job.append(
                &code[start..i],
                0.0,
                TextFormat::simple(font_id.clone(), syn.comment),
            );
            continue;
        }

        // Attribute #[...]
        if bytes[i] == b'#' && i + 1 < len && (bytes[i + 1] == b'[' || bytes[i + 1] == b'!') {
            let start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            job.append(
                &code[start..i],
                0.0,
                TextFormat::simple(font_id.clone(), syn.attribute),
            );
            continue;
        }

        // String literal
        if bytes[i] == b'"' {
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            job.append(
                &code[start..i],
                0.0,
                TextFormat::simple(font_id.clone(), syn.string),
            );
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
                    job.append(
                        &code[start..i],
                        0.0,
                        TextFormat::simple(font_id.clone(), syn.string),
                    );
                } else {
                    job.append(
                        &code[start..i],
                        0.0,
                        TextFormat::simple(font_id.clone(), syn.lifetime),
                    );
                }
                continue;
            } else {
                job.append(
                    &code[start..i],
                    0.0,
                    TextFormat::simple(font_id.clone(), syn.plain),
                );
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
            job.append(
                &code[start..i],
                0.0,
                TextFormat::simple(font_id.clone(), syn.number),
            );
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
            job.append(
                &code[start..i],
                0.0,
                TextFormat::simple(font_id.clone(), color),
            );
            continue;
        }

        // Non-ASCII UTF-8 safe advance
        let start = i;
        let ch = code[i..].chars().next().unwrap_or(' ');
        i += ch.len_utf8();
        job.append(
            &code[start..i],
            0.0,
            TextFormat::simple(font_id.clone(), syn.plain),
        );
    }

    job
}
