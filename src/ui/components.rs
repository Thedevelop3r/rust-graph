use egui::{Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Margin, Response, RichText, Stroke, Ui, Vec2};

use crate::theme::ThemePalette;

/// Design system spatial scale (4px base grid)
pub const SPACE_XS: f32 = 4.0;
pub const SPACE_SM: f32 = 8.0;
pub const SPACE_MD: f32 = 12.0;

/// Consistent uppercase section kicker header used across sidebars, inspectors, and modals.
pub fn section_kicker(ui: &mut Ui, title: &str, palette: &ThemePalette) {
    ui.label(
        RichText::new(title)
            .size(10.5)
            .strong()
            .color(palette.text_muted),
    );
}

/// Consistent semantic badge pill (e.g. ENTRY, branch name, symbol kind, commit hash).
pub fn badge_pill(
    ui: &mut Ui,
    text: &str,
    fg: Color32,
    bg: Color32,
    border: Option<Color32>,
) {
    let stroke = border
        .map(|c| Stroke::new(1.0_f32, c))
        .unwrap_or(Stroke::NONE);
    Frame::new()
        .fill(bg)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 1))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .font(FontId::new(10.5, FontFamily::Monospace))
                        .strong()
                        .color(fg),
                )
                .selectable(false),
            );
        });
}

/// Primary high-emphasis CTA button (Rust orange fill, crisp white text).
pub fn primary_button(ui: &mut Ui, label: &str, palette: &ThemePalette, min_size: Option<Vec2>) -> Response {
    let mut btn = egui::Button::new(RichText::new(label).strong().color(palette.on_accent()))
        .fill(palette.accent)
        .stroke(Stroke::NONE);
    if let Some(sz) = min_size {
        btn = btn.min_size(sz);
    }
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

/// Consistent navigation tab pill with active accent state and pointer cursor.
pub fn nav_tab_button(ui: &mut Ui, label: &str, active: bool, shortcut_hint: &str, palette: &ThemePalette) -> Response {
    let btn = egui::Button::new(RichText::new(label).strong().color(if active {
        palette.accent
    } else {
        palette.text_secondary
    }))
    .fill(if active {
        palette.accent_soft
    } else {
        Color32::TRANSPARENT
    })
    .stroke(if active {
        Stroke::new(1.0_f32, palette.accent)
    } else {
        Stroke::NONE
    })
    .min_size(Vec2::new(0.0, 26.0));
    ui.add(btn)
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(shortcut_hint)
}

/// Consistent elevated surface card container.
pub fn surface_card(
    ui: &mut Ui,
    fill: Color32,
    border: Color32,
    radius: u8,
    padding: f32,
    add_contents: impl FnOnce(&mut Ui),
) {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(radius))
        .inner_margin(padding)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui);
        });
}

/// Calm, structured empty-state view with title, subtitle, and optional CTA button.
pub fn empty_state(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    cta_label: Option<&str>,
    palette: &ThemePalette,
) -> bool {
    let mut clicked = false;
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(36.0);
            ui.label(
                RichText::new(title)
                    .size(16.0)
                    .strong()
                    .color(palette.text_primary),
            );
            ui.add_space(SPACE_XS);
            ui.label(
                RichText::new(subtitle)
                    .size(13.0)
                    .color(palette.text_muted),
            );
            if let Some(cta) = cta_label {
                ui.add_space(SPACE_MD);
                if primary_button(ui, cta, palette, Some(Vec2::new(150.0, 32.0))).clicked() {
                    clicked = true;
                }
            }
        });
    });
    clicked
}

/// Shared Code Zoom toolbar controls (- / XXpt reset / +) used in both Code Editor and Git History.
/// Returns `true` when `code_font_size` was modified.
pub fn code_zoom_controls(ui: &mut Ui, code_font_size: &mut f32, palette: &ThemePalette) -> bool {
    let mut changed = false;
    if ui
        .small_button(" + ")
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Zoom in code (Ctrl+Scroll)")
        .clicked()
    {
        *code_font_size = (*code_font_size + 1.0).clamp(8.0, 32.0);
        changed = true;
    }
    if ui
        .small_button(format!("{:.0}pt", *code_font_size))
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Reset code font size to 13.5pt")
        .clicked()
    {
        *code_font_size = 13.5;
        changed = true;
    }
    if ui
        .small_button(" - ")
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Zoom out code (Ctrl+Scroll)")
        .clicked()
    {
        *code_font_size = (*code_font_size - 1.0).clamp(8.0, 32.0);
        changed = true;
    }
    ui.label(RichText::new("Zoom:").small().color(palette.text_muted));
    changed
}
