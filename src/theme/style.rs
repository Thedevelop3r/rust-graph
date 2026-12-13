use egui::{Context, CornerRadius, Stroke, Style, Visuals};

use crate::config::AppSettings;
use crate::theme::fonts::apply_font_sizes;
use crate::theme::palette::ThemePalette;

pub fn apply_theme(ctx: &Context, settings: &AppSettings) -> ThemePalette {
    let palette = ThemePalette::for_mode(settings.theme_mode);
    let mut visuals = if palette.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    let r = (settings.card_corner_radius * 0.6).clamp(2.0, 10.0) as u8;
    let corner = CornerRadius::same(r);

    visuals.override_text_color = Some(palette.text_primary);
    visuals.panel_fill = palette.panel_bg;
    visuals.window_fill = palette.panel_bg;
    visuals.extreme_bg_color = palette.canvas_bg;
    visuals.faint_bg_color = palette.elevated_bg;
    visuals.code_bg_color = palette.elevated_bg;
    visuals.window_stroke = Stroke::new(1.0_f32, palette.border);
    visuals.window_corner_radius = CornerRadius::same(settings.card_corner_radius as u8);

    visuals.selection.bg_fill = palette.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, palette.accent);

    visuals.widgets.noninteractive.bg_fill = palette.panel_bg;
    visuals.widgets.noninteractive.weak_bg_fill = palette.elevated_bg;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, palette.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, palette.text_secondary);
    visuals.widgets.noninteractive.corner_radius = corner;

    visuals.widgets.inactive.bg_fill = palette.elevated_bg;
    visuals.widgets.inactive.weak_bg_fill = palette.elevated_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, palette.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);
    visuals.widgets.inactive.corner_radius = corner;

    visuals.widgets.hovered.bg_fill = palette.elevated_bg;
    visuals.widgets.hovered.weak_bg_fill = palette.elevated_bg;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, palette.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);
    visuals.widgets.hovered.corner_radius = corner;

    visuals.widgets.active.bg_fill = palette.accent_soft;
    visuals.widgets.active.weak_bg_fill = palette.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.2_f32, palette.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);
    visuals.widgets.active.corner_radius = corner;

    let mut style = Style {
        visuals,
        ..Style::default()
    };
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = egui::Margin::same(14);
    ctx.set_style(style);

    apply_font_sizes(ctx, settings);
    ctx.set_zoom_factor(settings.ui_scale);

    palette
}
