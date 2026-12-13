use std::fs;
use std::path::Path;
use std::sync::Arc;

use egui::{Context, FontData, FontDefinitions, FontFamily, FontId, TextStyle};

use crate::config::AppSettings;

fn load_font_bytes(candidates: &[&str], custom: Option<&Path>) -> Option<Vec<u8>> {
    if let Some(path) = custom
        && let Ok(bytes) = fs::read(path) {
            return Some(bytes);
        }
    for path in candidates {
        if let Ok(bytes) = fs::read(path) {
            return Some(bytes);
        }
    }
    None
}

pub fn apply_fonts(ctx: &Context, settings: &AppSettings) {
    let mut fonts = FontDefinitions::default();

    #[cfg(target_os = "windows")]
    let ui_candidates = &[
        "C:\\Windows\\Fonts\\segoeui.ttf",
        "C:\\Windows\\Fonts\\arial.ttf",
    ];
    #[cfg(not(target_os = "windows"))]
    let ui_candidates: &[&str] = &[
        "/System/Library/Fonts/SFNS.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];

    #[cfg(target_os = "windows")]
    let mono_candidates = &[
        "C:\\Windows\\Fonts\\CascadiaMono.ttf",
        "C:\\Windows\\Fonts\\consola.ttf",
    ];
    #[cfg(not(target_os = "windows"))]
    let mono_candidates: &[&str] = &[
        "/System/Library/Fonts/Menlo.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ];

    if let Some(bytes) = load_font_bytes(ui_candidates, settings.custom_ui_font_path.as_deref()) {
        fonts.font_data.insert(
            "rust_graph_ui".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "rust_graph_ui".to_owned());
        }
    }

    if let Some(bytes) =
        load_font_bytes(mono_candidates, settings.custom_code_font_path.as_deref())
    {
        fonts.font_data.insert(
            "rust_graph_mono".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            family.insert(0, "rust_graph_mono".to_owned());
        }
    }

    ctx.set_fonts(fonts);
    apply_font_sizes(ctx, settings);
}

pub fn apply_font_sizes(ctx: &Context, settings: &AppSettings) {
    let ui = settings.ui_font_size;
    let code = settings.code_font_size;
    let theme = if settings.theme_mode == crate::config::ThemeMode::Dark {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.style_mut_of(theme, |style| {
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new((ui - 2.0).max(10.0), FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Body, FontId::new(ui, FontFamily::Proportional));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::new(ui, FontFamily::Proportional));
        style.text_styles.insert(
            TextStyle::Heading,
            FontId::new(ui + 4.5, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(code, FontFamily::Monospace),
        );
    });
}
