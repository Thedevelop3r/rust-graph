use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Layout, Pos2,
    Rect, RichText, Stroke, StrokeKind, Ui, Vec2, Window,
};

use crate::config::ThemeMode;
use crate::theme::{CustomTheme, ThemePalette, color_to_hex};
use crate::ui::components::{primary_button, section_kicker};

#[derive(Debug, Clone)]
pub struct ThemeBuilderState {
    pub open: bool,
    pub name: String,
    pub palette: ThemePalette,
    pub status_msg: Option<(bool, String)>,
}

impl Default for ThemeBuilderState {
    fn default() -> Self {
        Self {
            open: false,
            name: "My Custom Theme".to_owned(),
            palette: ThemePalette::cyber_dark(),
            status_msg: None,
        }
    }
}

pub enum ThemeBuilderAction {
    ApplyCustomTheme(CustomTheme),
    DeleteCustomTheme(String),
    ShowToast(String),
}

pub fn show_theme_builder(
    ctx: &egui::Context,
    state: &mut ThemeBuilderState,
    saved_custom_themes: &[CustomTheme],
    ui_palette: &ThemePalette,
) -> Option<ThemeBuilderAction> {
    if !state.open {
        return None;
    }

    let mut action = None;
    let mut is_open = state.open;
    let mut close_clicked = false;
    let win_w = (ctx.screen_rect().width() - 60.0).clamp(640.0, 860.0);
    let win_h = (ctx.screen_rect().height() - 70.0).clamp(480.0, 620.0);

    Window::new("Theme Builder")
        .open(&mut is_open)
        .collapsible(false)
        .resizable(false)
        .min_width(win_w)
        .max_width(win_w)
        .default_height(win_h)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            let content_w = win_w - 24.0;
            ui.set_width(content_w);
            ui.set_max_width(content_w);

            // Top Bar: Theme Name + Base Polarity + Import / Export JSON
            ui.horizontal(|ui| {
                ui.label(RichText::new("Name:").strong().color(ui_palette.text_secondary));
                ui.add(
                    egui::TextEdit::singleline(&mut state.name)
                        .hint_text("My Custom Theme")
                        .desired_width(190.0),
                );
                ui.add_space(6.0);
                ui.selectable_value(&mut state.palette.is_dark, true, "Dark Base");
                ui.selectable_value(&mut state.palette.is_dark, false, "Light Base");

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button("Export JSON...")
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        let slug = state
                            .name
                            .trim()
                            .to_lowercase()
                            .replace(' ', "-");
                        let default_file = format!(
                            "{}.rust-graph-theme.json",
                            if slug.is_empty() { "custom-theme" } else { &slug }
                        );
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("JSON Theme", &["json"])
                            .set_file_name(&default_file)
                            .save_file()
                        {
                            let theme = CustomTheme {
                                name: if state.name.trim().is_empty() {
                                    "Custom Theme".to_owned()
                                } else {
                                    state.name.trim().to_owned()
                                },
                                palette: state.palette,
                            };
                            match serde_json::to_string_pretty(&theme)
                                .map_err(|e| e.to_string())
                                .and_then(|j| std::fs::write(&path, j).map_err(|e| e.to_string()))
                            {
                                Ok(()) => {
                                    let msg = format!("Exported theme to {}", path.display());
                                    state.status_msg = Some((true, msg.clone()));
                                    action = Some(ThemeBuilderAction::ShowToast(msg));
                                }
                                Err(e) => {
                                    state.status_msg = Some((false, format!("Export failed: {e}")));
                                }
                            }
                        }
                    }

                    if ui
                        .button("Import JSON...")
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                        && let Some(path) = rfd::FileDialog::new()
                            .add_filter("JSON Theme", &["json"])
                            .pick_file()
                    {
                        match std::fs::read_to_string(&path)
                            .map_err(|e| e.to_string())
                            .and_then(|raw| {
                                serde_json::from_str::<CustomTheme>(&raw).map_err(|e| e.to_string())
                            }) {
                            Ok(imported) => {
                                state.name = imported.name.clone();
                                state.palette = imported.palette;
                                let msg = format!("Imported theme '{}'", imported.name);
                                state.status_msg = Some((true, msg.clone()));
                                action = Some(ThemeBuilderAction::ShowToast(msg));
                            }
                            Err(e) => {
                                state.status_msg = Some((false, format!("Invalid theme JSON: {e}")));
                            }
                        }
                    }
                });
            });

            ui.add_space(6.0);
            // Template Strip
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Start from template:").small().color(ui_palette.text_muted));
                for &mode in ThemeMode::builtin_modes() {
                    if ui
                        .small_button(mode.label())
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        state.palette = ThemePalette::for_mode(mode);
                        state.status_msg = Some((true, format!("Loaded '{}' template", mode.label())));
                    }
                }
                for ct in saved_custom_themes {
                    if ui
                        .small_button(format!("★ {}", ct.name))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        state.name = ct.name.clone();
                        state.palette = ct.palette;
                        state.status_msg = Some((true, format!("Loaded custom theme '{}'", ct.name)));
                    }
                }
            });

            ui.separator();

            let body_h = (win_h - 165.0).max(260.0);
            let left_w = (content_w * 0.54).floor();
            let right_w = (content_w - left_w - 16.0).max(240.0);

            ui.horizontal_top(|ui| {
                // LEFT COLUMN: Full Color Editor
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, body_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("theme_builder_colors_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(left_w - 12.0);
                                let p = &mut state.palette;

                                egui::CollapsingHeader::new(RichText::new("Surfaces & Borders").strong())
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        color_row(ui, "Canvas Background", &mut p.canvas_bg, ui_palette);
                                        color_row(ui, "Canvas Grid", &mut p.canvas_grid, ui_palette);
                                        color_row(ui, "Panel / Sidebar Bg", &mut p.panel_bg, ui_palette);
                                        color_row(ui, "Elevated Surface", &mut p.elevated_bg, ui_palette);
                                        color_row(ui, "Node Card Bg", &mut p.card_bg, ui_palette);
                                        color_row(ui, "Node Card Header", &mut p.card_header_bg, ui_palette);
                                        color_row(ui, "Border Subtle", &mut p.border, ui_palette);
                                        color_row(ui, "Border Strong", &mut p.border_strong, ui_palette);
                                    });

                                egui::CollapsingHeader::new(RichText::new("Typography").strong())
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        color_row(ui, "Primary Text", &mut p.text_primary, ui_palette);
                                        color_row(ui, "Secondary Text", &mut p.text_secondary, ui_palette);
                                        color_row(ui, "Muted Text", &mut p.text_muted, ui_palette);
                                    });

                                egui::CollapsingHeader::new(RichText::new("Accents & Status").strong())
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        color_row(ui, "Primary Accent", &mut p.accent, ui_palette);
                                        color_row(ui, "Accent Soft Fill", &mut p.accent_soft, ui_palette);
                                        color_row(ui, "Success", &mut p.success, ui_palette);
                                        color_row(ui, "Success Soft", &mut p.success_soft, ui_palette);
                                        color_row(ui, "Warning", &mut p.warning, ui_palette);
                                        color_row(ui, "Warning Soft", &mut p.warning_soft, ui_palette);
                                        color_row(ui, "Error", &mut p.error, ui_palette);
                                        color_row(ui, "Error Soft", &mut p.error_soft, ui_palette);
                                        color_row(ui, "Diff Added Bg", &mut p.diff_add_bg, ui_palette);
                                        color_row(ui, "Diff Deleted Bg", &mut p.diff_del_bg, ui_palette);
                                        color_row(ui, "Diff Modified Bg", &mut p.diff_mod_bg, ui_palette);
                                        color_row(ui, "PR Changed (Orange)", &mut p.pr_changed, ui_palette);
                                        color_row(ui, "Symlink Accent", &mut p.symlink_color, ui_palette);
                                    });

                                egui::CollapsingHeader::new(RichText::new("Graph Nodes & Symbols").strong())
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        color_row(ui, "Entry Point (main/lib)", &mut p.entry_color, ui_palette);
                                        color_row(ui, "Crate Accent", &mut p.crate_color, ui_palette);
                                        color_row(ui, "Module Accent", &mut p.module_color, ui_palette);
                                        color_row(ui, "Function Accent", &mut p.fn_color, ui_palette);
                                        color_row(ui, "Struct / Enum Accent", &mut p.struct_color, ui_palette);
                                        color_row(ui, "Trait Accent", &mut p.trait_color, ui_palette);
                                        color_row(ui, "Variable / Const Accent", &mut p.var_color, ui_palette);
                                    });

                                egui::CollapsingHeader::new(RichText::new("Code Syntax Highlighting").strong())
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        color_row(ui, "Plain Code", &mut p.syntax.plain, ui_palette);
                                        color_row(ui, "Keywords (fn, pub, match)", &mut p.syntax.keyword, ui_palette);
                                        color_row(ui, "Types (String, Result)", &mut p.syntax.type_name, ui_palette);
                                        color_row(ui, "Functions", &mut p.syntax.function, ui_palette);
                                        color_row(ui, "Strings", &mut p.syntax.string, ui_palette);
                                        color_row(ui, "Numbers", &mut p.syntax.number, ui_palette);
                                        color_row(ui, "Comments", &mut p.syntax.comment, ui_palette);
                                        color_row(ui, "Macros (println!)", &mut p.syntax.macro_call, ui_palette);
                                        color_row(ui, "Lifetimes ('a)", &mut p.syntax.lifetime, ui_palette);
                                        color_row(ui, "Attributes (#[derive])", &mut p.syntax.attribute, ui_palette);
                                    });
                            });
                    },
                );

                ui.add_space(10.0);

                // RIGHT COLUMN: Live Mini-Preview
                ui.allocate_ui_with_layout(
                    Vec2::new(right_w, body_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        section_kicker(ui, "LIVE THEME PREVIEW", ui_palette);
                        ui.add_space(4.0);
                        draw_theme_preview(ui, &state.palette, right_w - 4.0);

                        if let Some((ok, msg)) = &state.status_msg {
                            ui.add_space(8.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(msg).small().color(if *ok {
                                        ui_palette.success
                                    } else {
                                        ui_palette.error
                                    }),
                                )
                                .wrap(),
                            );
                        }
                    },
                );
            });

            // Footer bar
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let exists_saved = saved_custom_themes
                    .iter()
                    .any(|t| t.name.eq_ignore_ascii_case(state.name.trim()));
                if exists_saved
                    && ui
                        .button(RichText::new("Delete Saved Theme").color(ui_palette.error))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                {
                    action = Some(ThemeBuilderAction::DeleteCustomTheme(
                        state.name.trim().to_owned(),
                    ));
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let can_apply = !state.name.trim().is_empty();
                    ui.add_enabled_ui(can_apply, |ui| {
                        if primary_button(
                            ui,
                            "Apply & Save Theme",
                            ui_palette,
                            Some(Vec2::new(148.0, 28.0)),
                        )
                        .clicked()
                        {
                            let custom = CustomTheme {
                                name: state.name.trim().to_owned(),
                                palette: state.palette,
                            };
                            state.status_msg =
                                Some((true, format!("Applied & saved '{}'", custom.name)));
                            action = Some(ThemeBuilderAction::ApplyCustomTheme(custom));
                        }
                    });
                    ui.add_space(6.0);
                    if ui
                        .add(egui::Button::new("Close").min_size(Vec2::new(72.0, 28.0)))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        close_clicked = true;
                    }
                });
            });
        });

    state.open = is_open && !close_clicked;
    action
}

fn color_row(ui: &mut Ui, label: &str, color: &mut Color32, ui_palette: &ThemePalette) {
    ui.horizontal(|ui| {
        ui.color_edit_button_srgba(color);
        ui.label(RichText::new(label).size(12.0).color(ui_palette.text_primary));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(color_to_hex(*color))
                    .font(FontId::new(10.5, FontFamily::Monospace))
                    .color(ui_palette.text_muted),
            );
        });
    });
}

fn draw_theme_preview(ui: &mut Ui, p: &ThemePalette, width: f32) {
    let preview_h = 310.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, preview_h), egui::Sense::hover());
    let painter = ui.painter_at(rect);

    // Canvas background + dots
    painter.rect_filled(rect, CornerRadius::same(10), p.canvas_bg);
    painter.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.2_f32, p.border_strong), StrokeKind::Inside);

    let mut gx = rect.min.x + 14.0;
    while gx < rect.max.x - 6.0 {
        let mut gy = rect.min.y + 14.0;
        while gy < rect.max.y - 6.0 {
            painter.circle_filled(Pos2::new(gx, gy), 1.0, p.canvas_grid);
            gy += 18.0;
        }
        gx += 18.0;
    }

    // Mini top bar strip
    let top_bar = Rect::from_min_size(
        Pos2::new(rect.min.x + 8.0, rect.min.y + 8.0),
        Vec2::new(rect.width() - 16.0, 26.0),
    );
    painter.rect_filled(top_bar, CornerRadius::same(6), p.panel_bg);
    painter.rect_stroke(top_bar, CornerRadius::same(6), Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
    painter.text(
        Pos2::new(top_bar.min.x + 10.0, top_bar.center().y),
        Align2::LEFT_CENTER,
        "rust-graph  •  Graph  Code  Git",
        FontId::new(10.5, FontFamily::Proportional),
        p.text_primary,
    );
    let accent_pill = Rect::from_min_size(
        Pos2::new(top_bar.max.x - 62.0, top_bar.min.y + 4.0),
        Vec2::new(54.0, 18.0),
    );
    painter.rect_filled(accent_pill, CornerRadius::same(4), p.accent);
    painter.text(
        accent_pill.center(),
        Align2::CENTER_CENTER,
        "Accent",
        FontId::new(9.5, FontFamily::Proportional),
        p.on_accent(),
    );

    // Two mini graph node cards + connecting edge (responsive width so they never overlap)
    let node_w = ((rect.width() - 48.0) * 0.46).clamp(96.0, 136.0);
    let n1 = Rect::from_min_size(Pos2::new(rect.min.x + 14.0, rect.min.y + 52.0), Vec2::new(node_w, 74.0));
    let n2 = Rect::from_min_size(Pos2::new(rect.max.x - node_w - 14.0, rect.min.y + 66.0), Vec2::new(node_w, 74.0));

    painter.line_segment(
        [Pos2::new(n1.max.x, n1.center().y), Pos2::new(n2.min.x, n2.center().y)],
        Stroke::new(2.0_f32, p.accent),
    );

    for (r, title, sub, bar_col) in [
        (n1, "★ main.rs", "fn main() • 42 LOC", p.entry_color),
        (n2, "▪ engine.rs", "struct Graph • 180", p.struct_color),
    ] {
        painter.rect_filled(r, CornerRadius::same(7), p.card_bg);
        let hdr = Rect::from_min_size(r.min, Vec2::new(r.width(), 24.0));
        painter.rect_filled(hdr, CornerRadius::same(7), p.card_header_bg);
        painter.rect_stroke(r, CornerRadius::same(7), Stroke::new(1.2_f32, bar_col), StrokeKind::Inside);
        painter.text(
            Pos2::new(r.min.x + 8.0, hdr.center().y),
            Align2::LEFT_CENTER,
            title,
            FontId::new(10.5, FontFamily::Monospace),
            bar_col,
        );
        painter.text(
            Pos2::new(r.min.x + 8.0, r.min.y + 44.0),
            Align2::LEFT_CENTER,
            sub,
            FontId::new(9.5, FontFamily::Monospace),
            p.text_secondary,
        );
    }

    // Status pills row (dynamically sized to fit any preview width)
    let py = rect.min.y + 154.0;
    let pills = [
        ("OK", p.success, p.success_soft),
        ("WARN", p.warning, p.warning_soft),
        ("ERR", p.error, p.error_soft),
        ("CRATE", p.crate_color, p.elevated_bg),
        ("TRAIT", p.trait_color, p.elevated_bg),
    ];
    let gap = 5.0;
    let avail_pills_w = (rect.width() - 28.0).max(160.0);
    let pill_w = ((avail_pills_w - gap * (pills.len() as f32 - 1.0)) / pills.len() as f32).clamp(32.0, 56.0);
    for (idx, (lbl, fg, bg)) in pills.into_iter().enumerate() {
        let pill = Rect::from_min_size(
            Pos2::new(rect.min.x + 14.0 + idx as f32 * (pill_w + gap), py),
            Vec2::new(pill_w, 20.0),
        );
        painter.rect_filled(pill, CornerRadius::same(4), bg);
        painter.rect_stroke(pill, CornerRadius::same(4), Stroke::new(0.8_f32, fg), StrokeKind::Inside);
        painter.with_clip_rect(pill).text(
            pill.center(),
            Align2::CENTER_CENTER,
            lbl,
            FontId::new(8.5, FontFamily::Monospace),
            fg,
        );
    }

    // Mini Code Syntax Preview Card
    let code_r = Rect::from_min_size(
        Pos2::new(rect.min.x + 12.0, rect.min.y + 186.0),
        Vec2::new(rect.width() - 24.0, 112.0),
    );
    painter.rect_filled(code_r, CornerRadius::same(7), p.panel_bg);
    painter.rect_stroke(code_r, CornerRadius::same(7), Stroke::new(1.0_f32, p.border), StrokeKind::Inside);

    let mono = FontId::new(10.5, FontFamily::Monospace);
    let mut ly = code_r.min.y + 16.0;
    painter.text(Pos2::new(code_r.min.x + 10.0, ly), Align2::LEFT_CENTER, "// Cosmic Rust preview", mono.clone(), p.syntax.comment);
    ly += 18.0;
    painter.text(Pos2::new(code_r.min.x + 10.0, ly), Align2::LEFT_CENTER, "#[derive(Debug)]", mono.clone(), p.syntax.attribute);
    ly += 18.0;
    painter.text(Pos2::new(code_r.min.x + 10.0, ly), Align2::LEFT_CENTER, "pub fn ", mono.clone(), p.syntax.keyword);
    painter.text(Pos2::new(code_r.min.x + 56.0, ly), Align2::LEFT_CENTER, "launch", mono.clone(), p.syntax.function);
    painter.text(Pos2::new(code_r.min.x + 98.0, ly), Align2::LEFT_CENTER, "(id: usize)", mono.clone(), p.syntax.type_name);
    ly += 18.0;
    painter.text(Pos2::new(code_r.min.x + 22.0, ly), Align2::LEFT_CENTER, "println!", mono.clone(), p.syntax.macro_call);
    painter.text(Pos2::new(code_r.min.x + 76.0, ly), Align2::LEFT_CENTER, "(\"ready {}\", ", mono.clone(), p.syntax.string);
    painter.text(Pos2::new(code_r.min.x + 162.0, ly), Align2::LEFT_CENTER, "42", mono.clone(), p.syntax.number);
    painter.text(Pos2::new(code_r.min.x + 178.0, ly), Align2::LEFT_CENTER, ");", mono.clone(), p.syntax.plain);
    ly += 18.0;
    painter.text(Pos2::new(code_r.min.x + 10.0, ly), Align2::LEFT_CENTER, "}", mono, p.syntax.plain);
}
