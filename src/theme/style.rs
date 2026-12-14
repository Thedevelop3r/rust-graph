use egui::{Context, CornerRadius, Margin, Stroke, Style, Theme, Visuals, vec2};

use crate::config::AppSettings;
use crate::theme::fonts::apply_font_sizes;
use crate::theme::palette::ThemePalette;

pub fn apply_theme(ctx: &Context, settings: &AppSettings) -> ThemePalette {
    let palette = ThemePalette::for_settings(settings);
    let egui_theme = if palette.is_dark {
        Theme::Dark
    } else {
        Theme::Light
    };

    // Synchronize egui's active theme with AppSettings so Windows OS Light/Dark
    // never overrides modals, buttons, sliders, checkboxes, or text contrast.
    ctx.set_theme(egui_theme);

    let mut visuals = if palette.is_dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    let r = (settings.card_corner_radius * 0.65).clamp(3.0, 10.0) as u8;
    let corner = CornerRadius::same(r);
    let modal_corner = CornerRadius::same(settings.card_corner_radius.clamp(6.0, 14.0) as u8);

    visuals.override_text_color = Some(palette.text_primary);
    visuals.hyperlink_color = palette.crate_color;
    visuals.panel_fill = palette.panel_bg;
    visuals.window_fill = palette.panel_bg;
    visuals.extreme_bg_color = palette.canvas_bg;
    visuals.faint_bg_color = palette.elevated_bg;
    visuals.code_bg_color = palette.elevated_bg;
    visuals.window_stroke = Stroke::new(1.0_f32, palette.border_strong);
    visuals.window_corner_radius = modal_corner;
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 18,
        spread: 0,
        color: egui::Color32::from_rgba_unmultiplied(
            0,
            0,
            0,
            if palette.is_dark { 120 } else { 32 },
        ),
    };
    visuals.window_shadow = visuals.popup_shadow;

    visuals.selection.bg_fill = palette.accent_soft;
    visuals.selection.stroke = Stroke::new(1.2_f32, palette.accent);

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

    visuals.widgets.hovered.bg_fill = if palette.is_dark {
        egui::Color32::from_rgb(
            palette.elevated_bg.r().saturating_add(14),
            palette.elevated_bg.g().saturating_add(16),
            palette.elevated_bg.b().saturating_add(20),
        )
    } else {
        egui::Color32::from_rgb(
            palette.elevated_bg.r().saturating_sub(12),
            palette.elevated_bg.g().saturating_sub(10),
            palette.elevated_bg.b().saturating_sub(6),
        )
    };
    visuals.widgets.hovered.weak_bg_fill = visuals.widgets.hovered.bg_fill;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, palette.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);
    visuals.widgets.hovered.corner_radius = corner;

    visuals.widgets.active.bg_fill = palette.accent_soft;
    visuals.widgets.active.weak_bg_fill = palette.accent_soft;
    visuals.widgets.active.bg_stroke = Stroke::new(1.3_f32, palette.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);
    visuals.widgets.active.corner_radius = corner;

    visuals.widgets.open.bg_fill = palette.elevated_bg;
    visuals.widgets.open.weak_bg_fill = palette.elevated_bg;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, palette.accent);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, palette.text_primary);
    visuals.widgets.open.corner_radius = corner;

    let mut style = Style {
        visuals,
        ..Style::default()
    };
    style.spacing.item_spacing = vec2(8.0, 7.0);
    style.spacing.button_padding = vec2(11.0, 5.5);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.slider_width = 180.0;
    style.spacing.scroll = egui::style::ScrollStyle {
        floating: true,
        bar_width: 7.0,
        ..egui::style::ScrollStyle::default()
    };

    ctx.set_style_of(egui_theme, style);
    apply_font_sizes(ctx, settings);
    ctx.set_zoom_factor(settings.ui_scale);

    palette
}
