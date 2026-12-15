use std::path::PathBuf;

use egui::{Align, Color32, CornerRadius, Frame, Key, Layout, RichText, Stroke, Ui, Window};

use crate::cargo_diag::{CargoDiagnostic, DiagLevel};
use crate::config::{
    AppSettings, CanvasGridStyle, DiffViewMode, EdgeStyle, ExternalIdeEntry, LayoutAlgorithm,
    NodeDensity, SidebarFontFamily, ThemeMode,
};
use crate::export::{ExportFormat, ExportOptions};
use crate::graph::{ProjectGraph, SearchCategory, fuzzy_search};
use crate::theme::ThemePalette;

#[derive(Debug, Clone)]
pub struct CommandPaletteState {
    pub open: bool,
    pub query: String,
    pub category: SearchCategory,
    pub selected_idx: usize,
}

impl Default for CommandPaletteState {
    fn default() -> Self {
        Self {
            open: false,
            query: String::new(),
            category: SearchCategory::All,
            selected_idx: 0,
        }
    }
}

pub enum PaletteAction {
    JumpToNode(usize),
    OpenInEditor { path: PathBuf, line: usize },
    OpenInDefaultIde { path: PathBuf, line: usize },
}

pub fn show_command_palette(
    ctx: &egui::Context,
    state: &mut CommandPaletteState,
    graph: &ProjectGraph,
    palette: &ThemePalette,
) -> Option<PaletteAction> {
    if !state.open {
        return None;
    }

    let mut action = None;
    let results = fuzzy_search(graph, &state.query, state.category, 14);
    if !results.is_empty() {
        state.selected_idx = state.selected_idx.min(results.len() - 1);
    } else {
        state.selected_idx = 0;
    }

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.open = false;
        return None;
    }
    if ctx.input(|i| i.key_pressed(Key::ArrowDown)) && !results.is_empty() {
        state.selected_idx = (state.selected_idx + 1) % results.len();
    }
    if ctx.input(|i| i.key_pressed(Key::ArrowUp)) && !results.is_empty() {
        state.selected_idx = (state.selected_idx + results.len() - 1) % results.len();
    }
    let enter = ctx.input(|i| i.key_pressed(Key::Enter));
    let shift = ctx.input(|i| i.modifiers.shift);
    let ctrl_o = ctx.input(|i| i.modifiers.command && i.key_pressed(Key::O));

    if (enter || ctrl_o) && !results.is_empty() {
        let sel = &results[state.selected_idx];
        if ctrl_o {
            if let Some(p) = &sel.file_path {
                action = Some(PaletteAction::OpenInDefaultIde {
                    path: p.clone(),
                    line: sel.line.unwrap_or(1),
                });
            }
        } else if shift {
            if let Some(p) = &sel.file_path {
                action = Some(PaletteAction::OpenInEditor {
                    path: p.clone(),
                    line: sel.line.unwrap_or(1),
                });
            }
        } else if let Some(nid) = sel.node_id {
            action = Some(PaletteAction::JumpToNode(nid));
        } else if let Some(p) = &sel.file_path {
            action = Some(PaletteAction::OpenInEditor {
                path: p.clone(),
                line: sel.line.unwrap_or(1),
            });
        }
        state.open = false;
        return action;
    }

    Window::new("Quick Jump (Ctrl+K)")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 90.0))
        .min_width(640.0)
        .max_width(640.0)
        .show(ctx, |ui| {
            let inner_w = 616.0;
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            let resp = ui.add(
                egui::TextEdit::singleline(&mut state.query)
                    .hint_text("Search files, functions, structs, crates, traits...")
                    .desired_width(inner_w - 4.0),
            );
            resp.request_focus();

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for &cat in SearchCategory::all() {
                    if ui
                        .selectable_label(state.category == cat, cat.label())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        state.category = cat;
                        state.selected_idx = 0;
                    }
                }
            });
            ui.separator();

            if results.is_empty() {
                ui.label(RichText::new("No matching symbols or files.").color(palette.text_muted));
            } else {
                for (i, item) in results.iter().enumerate() {
                    let is_sel = i == state.selected_idx;
                    let fill = if is_sel {
                        palette.accent_soft
                    } else {
                        Color32::TRANSPARENT
                    };
                    let row_resp = Frame::new()
                        .fill(fill)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.set_width(inner_w - 18.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("[{}]", item.badge))
                                        .monospace()
                                        .size(11.0)
                                        .color(palette.accent),
                                );
                                ui.add(
                                    egui::Label::new(RichText::new(&item.label).strong().monospace())
                                        .truncate(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&item.detail)
                                                .small()
                                                .monospace()
                                                .color(palette.text_muted),
                                        )
                                        .truncate(),
                                    );
                                });
                            });
                        })
                        .response
                        .interact(egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if row_resp.clicked() {
                        if let Some(nid) = item.node_id {
                            action = Some(PaletteAction::JumpToNode(nid));
                        } else if let Some(p) = &item.file_path {
                            action = Some(PaletteAction::OpenInEditor {
                                path: p.clone(),
                                line: item.line.unwrap_or(1),
                            });
                        }
                        state.open = false;
                    }
                }
            }

            ui.separator();
            ui.label(
                RichText::new("↑↓ Navigate   •   Enter Focus on Graph   •   Shift+Enter Open Code   •   Ctrl+O Open in IDE   •   Esc Close")
                    .small()
                    .color(palette.text_muted),
            );
        });

    action
}

pub enum ExportModalAction {
    ExportNow,
}

pub fn show_export_modal(
    ctx: &egui::Context,
    open: &mut bool,
    options: &mut ExportOptions,
    palette: &ThemePalette,
) -> Option<ExportModalAction> {
    if !*open {
        return None;
    }
    let mut action = None;

    Window::new("Export Architecture Diagram")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .min_width(480.0)
        .max_width(480.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new("Save the active Rust architecture graph for documentation or PR reviews.")
                    .color(palette.text_secondary),
            );
            ui.add_space(10.0);
            ui.label(RichText::new("EXPORT FORMAT").size(11.0).strong().color(palette.text_muted));
            ui.horizontal(|ui| {
                for fmt in [ExportFormat::Svg, ExportFormat::Png, ExportFormat::Mermaid] {
                    ui.selectable_value(&mut options.format, fmt, fmt.label());
                }
            });

            ui.add_space(10.0);
            ui.checkbox(&mut options.use_dark_theme, "Use Dark Theme colors");
            ui.checkbox(&mut options.focused_only, "Export Focused Subgraph Only (if active)");
            ui.checkbox(&mut options.include_legend, "Include footer legend");

            ui.add_space(12.0);
            ui.separator();
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let btn = egui::Button::new(
                        RichText::new("Export Diagram...").strong().color(palette.on_accent()),
                    )
                    .fill(palette.accent);
                    if ui
                        .add(btn)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        action = Some(ExportModalAction::ExportNow);
                    }
                    if ui
                        .button("Cancel")
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        *open = false;
                    }
                });
            });
        });

    action
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Appearance,
    FontsAndScales,
    Sidebars,
    GraphAndEditor,
    ExternalIdes,
}

#[derive(Debug, Default)]
pub struct SettingsModalState {
    pub open: bool,
    pub tab: SettingsTab,
    pub draft: Option<AppSettings>,
    pub dirty: bool,
    pub fonts_dirty: bool,
    pub new_ide_name: String,
    pub new_ide_exe: String,
    pub new_ide_args: String,
}

pub enum SettingsModalAction {
    Confirmed { fonts_changed: bool },
    OpenThemeBuilder,
}

pub fn show_settings_modal(
    ctx: &egui::Context,
    state: &mut SettingsModalState,
    live_settings: &mut AppSettings,
    palette: &ThemePalette,
) -> Option<SettingsModalAction> {
    if !state.open {
        state.draft = None;
        state.dirty = false;
        state.fonts_dirty = false;
        return None;
    }

    let settings = state.draft.get_or_insert_with(|| live_settings.clone());
    let mut dirty = state.dirty;
    let mut fonts_dirty = state.fonts_dirty;
    let mut confirm_clicked = false;
    let mut cancel_clicked = false;
    let mut open_theme_builder = false;
    let mut is_open = state.open;

    let win_w = (ctx.screen_rect().width() - 60.0).clamp(500.0, 660.0);
    let win_h = (ctx.screen_rect().height() - 80.0).clamp(440.0, 580.0);

    Window::new("rust-graph Settings")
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

            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.tab, SettingsTab::Appearance, "Appearance");
                ui.selectable_value(&mut state.tab, SettingsTab::FontsAndScales, "Fonts & Scales");
                ui.selectable_value(&mut state.tab, SettingsTab::Sidebars, "Sidebars");
                ui.selectable_value(&mut state.tab, SettingsTab::GraphAndEditor, "Graph & Editor");
                ui.selectable_value(&mut state.tab, SettingsTab::ExternalIdes, "External IDEs");
            });
            ui.separator();

            egui::ScrollArea::vertical()
                .max_height((win_h - 125.0).max(240.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(content_w - 14.0);
                    match state.tab {
                SettingsTab::Appearance => {
                    settings_card(ui, "THEME & COLOR SYSTEM", palette, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for &mode in ThemeMode::builtin_modes() {
                                if ui
                                    .selectable_value(&mut settings.theme_mode, mode, mode.label())
                                    .changed()
                                {
                                    settings.active_custom_theme = None;
                                    dirty = true;
                                }
                            }
                        });
                        if !settings.custom_themes.is_empty() {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("Custom Themes")
                                    .small()
                                    .color(palette.text_secondary),
                            );
                            ui.horizontal_wrapped(|ui| {
                                for ct in &settings.custom_themes {
                                    let is_sel = settings.theme_mode == ThemeMode::Custom
                                        && settings.active_custom_theme.as_deref()
                                            == Some(ct.name.as_str());
                                    if ui
                                        .selectable_label(is_sel, format!("★ {}", ct.name))
                                        .clicked()
                                    {
                                        settings.theme_mode = ThemeMode::Custom;
                                        settings.active_custom_theme = Some(ct.name.clone());
                                        dirty = true;
                                    }
                                }
                            });
                        }
                        ui.add_space(8.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("🎨 Open Theme Builder (Create / Import / Export JSON)...")
                                        .strong()
                                        .color(palette.accent),
                                )
                                .fill(palette.accent_soft)
                                .stroke(Stroke::new(1.0_f32, palette.accent)),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            open_theme_builder = true;
                        }
                    });
                    ui.add_space(10.0);

                    settings_card(ui, "CANVAS & GRAPH STYLE", palette, |ui| {
                        ui.label(RichText::new("Background Grid").small().color(palette.text_secondary));
                        ui.horizontal(|ui| {
                            for g in [CanvasGridStyle::Dots, CanvasGridStyle::Lines, CanvasGridStyle::Solid] {
                                if ui.selectable_value(&mut settings.canvas_grid_style, g, g.label()).changed() {
                                    dirty = true;
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new("Connector Curve").small().color(palette.text_secondary));
                        ui.horizontal(|ui| {
                            for e in [EdgeStyle::Bezier, EdgeStyle::Orthogonal, EdgeStyle::Straight] {
                                if ui.selectable_value(&mut settings.edge_style, e, e.label()).changed() {
                                    dirty = true;
                                }
                            }
                        });
                        ui.add_space(8.0);
                        if ui.add(egui::Slider::new(&mut settings.card_corner_radius, 2.0..=16.0).text("Card Corner Radius")).changed() {
                            dirty = true;
                        }
                        if ui.add(egui::Slider::new(&mut settings.edge_thickness, 1.0..=4.0).text("Edge Thickness")).changed() {
                            dirty = true;
                        }
                        if ui.checkbox(&mut settings.enable_glow, "Enable selection & entry glow").changed() {
                            dirty = true;
                        }
                        if ui.checkbox(&mut settings.reduced_motion, "Reduced motion (instant camera jumps)").changed() {
                            dirty = true;
                        }
                    });
                }
                SettingsTab::FontsAndScales => {
                    settings_card(ui, "TYPOGRAPHY & SCALE", palette, |ui| {
                        if ui.add(egui::Slider::new(&mut settings.ui_scale, 0.75..=2.0).step_by(0.05).text("Global UI Scale")).changed() {
                            dirty = true;
                        }
                        if ui.add(egui::Slider::new(&mut settings.ui_font_size, 10.0..=20.0).step_by(0.5).text("UI Font Size (pt)")).changed() {
                            dirty = true;
                        }
                        if ui.add(egui::Slider::new(&mut settings.code_font_size, 10.0..=24.0).step_by(0.5).text("Code Editor Font Size (pt)")).changed() {
                            dirty = true;
                        }
                        if ui.add(egui::Slider::new(&mut settings.graph_title_font_size, 10.0..=20.0).step_by(0.5).text("Graph Node Title Size (pt)")).changed() {
                            dirty = true;
                        }
                        if ui.add(egui::Slider::new(&mut settings.graph_body_font_size, 9.0..=16.0).step_by(0.5).text("Graph Node Body Size (pt)")).changed() {
                            dirty = true;
                        }
                        if ui.add(egui::Slider::new(&mut settings.zoom_sensitivity, 0.5..=2.5).step_by(0.1).text("Canvas Zoom Sensitivity")).changed() {
                            dirty = true;
                        }
                    });

                    ui.add_space(10.0);
                    settings_card(ui, "NODE DENSITY & CUSTOM FONTS", palette, |ui| {
                        ui.horizontal(|ui| {
                            for d in [NodeDensity::Compact, NodeDensity::Comfortable, NodeDensity::Expanded] {
                                if ui.selectable_value(&mut settings.node_density, d, d.label()).changed() {
                                    dirty = true;
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Choose UI Font...").clicked()
                                && let Some(p) = rfd::FileDialog::new().add_filter("Font", &["ttf", "otf"]).pick_file()
                            {
                                settings.custom_ui_font_path = Some(p);
                                dirty = true;
                                fonts_dirty = true;
                            }
                            if ui.button("Choose Code Font...").clicked()
                                && let Some(p) = rfd::FileDialog::new().add_filter("Font", &["ttf", "otf"]).pick_file()
                            {
                                settings.custom_code_font_path = Some(p);
                                dirty = true;
                                fonts_dirty = true;
                            }
                            if ui.button("Reset Visual Defaults").clicked() {
                                settings.reset_visual_defaults();
                                settings.custom_ui_font_path = None;
                                settings.custom_code_font_path = None;
                                dirty = true;
                                fonts_dirty = true;
                            }
                        });
                    });
                }
                SettingsTab::Sidebars => {
                    let mut sidebar_controls =
                        |ui: &mut Ui,
                         title: &str,
                         cfg: &mut crate::config::SidebarStyleSettings,
                         w_range: std::ops::RangeInclusive<f32>| {
                            settings_card(ui, title, palette, |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(&mut cfg.width, w_range)
                                            .step_by(2.0)
                                            .suffix(" px")
                                            .text("Sidebar Width"),
                                    )
                                    .changed()
                                {
                                    dirty = true;
                                }
                                if ui
                                    .add(
                                        egui::Slider::new(&mut cfg.font_size, 9.0..=18.0)
                                            .step_by(0.5)
                                            .suffix(" pt")
                                            .text("Font Size"),
                                    )
                                    .changed()
                                {
                                    dirty = true;
                                }
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Font Style:")
                                            .small()
                                            .color(palette.text_secondary),
                                    );
                                    for fam in [
                                        SidebarFontFamily::Proportional,
                                        SidebarFontFamily::Monospace,
                                    ] {
                                        if ui
                                            .selectable_value(
                                                &mut cfg.font_family,
                                                fam,
                                                fam.label(),
                                            )
                                            .changed()
                                        {
                                            dirty = true;
                                        }
                                    }
                                });
                            });
                        };

                    sidebar_controls(
                        ui,
                        "PROJECT EXPLORER SIDEBAR (LEFT)",
                        &mut settings.explorer_sidebar,
                        190.0..=440.0,
                    );
                    ui.add_space(10.0);
                    sidebar_controls(
                        ui,
                        "NODE INSPECTOR SIDEBAR (RIGHT)",
                        &mut settings.inspector_sidebar,
                        220.0..=520.0,
                    );
                }
                SettingsTab::GraphAndEditor => {
                    ui.label(RichText::new("Default Layout Algorithm").strong());
                    ui.horizontal(|ui| {
                        for l in [LayoutAlgorithm::Hierarchical, LayoutAlgorithm::LayeredCrates, LayoutAlgorithm::ForceDirected] {
                            if ui.selectable_value(&mut settings.default_layout, l, l.label()).changed() {
                                dirty = true;
                            }
                        }
                    });
                    ui.add_space(8.0);
                    if ui.add(egui::Slider::new(&mut settings.blast_radius_hops, 1..=4).text("Blast Radius Hops")).changed() {
                        dirty = true;
                    }
                    if ui.checkbox(&mut settings.show_private_symbols, "Show private functions, structs & variables").changed() {
                        dirty = true;
                    }
                    if ui.checkbox(&mut settings.include_tests_and_examples, "Include tests/, benches/, examples/ when parsing (slower on mega-repos)").changed() {
                        dirty = true;
                    }
                    if ui
                        .checkbox(
                            &mut settings.deep_analysis,
                            "Deep Analysis (full syn AST parsing on large files up to 4 MB, 32 MB worker stacks)",
                        )
                        .changed()
                    {
                        dirty = true;
                    }
                    if ui.checkbox(&mut settings.auto_reload_on_save, "Auto-reload graph when files change on disk").changed() {
                        dirty = true;
                    }
                    if ui.checkbox(&mut settings.enable_git_indexing, "Enable Git branch & heatmap indexing").changed() {
                        dirty = true;
                    }
                    ui.separator();
                    ui.label(RichText::new("Built-in Code Editor").strong());
                    if ui.checkbox(&mut settings.show_line_numbers, "Show line numbers").changed() {
                        dirty = true;
                    }
                    if ui.checkbox(&mut settings.show_inline_blame, "Show inline Git blame").changed() {
                        dirty = true;
                    }
                    if ui.checkbox(&mut settings.word_wrap, "Word wrap").changed() {
                        dirty = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label("Default Diff Mode:");
                        for m in [DiffViewMode::SideBySide, DiffViewMode::Unified, DiffViewMode::FullFile] {
                            if ui.selectable_value(&mut settings.default_diff_mode, m, m.label()).changed() {
                                dirty = true;
                            }
                        }
                    });
                    ui.add_space(10.0);
                    settings_card(ui, "KEYBOARD SHORTCUTS", palette, |ui| {
                        for (keys, desc) in [
                            ("Ctrl + 1..5", "Switch between Graph, Code, Git History, Crates, Symbols"),
                            ("Ctrl + K", "Open Fuzzy Command Palette"),
                            ("Ctrl + F / H", "Find / Replace in Code Editor or Git History"),
                            ("Ctrl + G", "Go to Line in Code Editor or Git History"),
                            ("Ctrl + Scroll", "Zoom Code Font Size smoothly"),
                            ("Ctrl + S", "Save active file atomically"),
                            ("Ctrl + Shift + T", "Toggle Dark / Light Theme"),
                            ("Ctrl + ,", "Open / Close Settings"),
                        ] {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{keys:<18}"))
                                        .font(egui::FontId::new(11.5, egui::FontFamily::Monospace))
                                        .strong()
                                        .color(palette.accent),
                                );
                                ui.label(RichText::new(desc).small().color(palette.text_secondary));
                            });
                        }
                    });
                }
                SettingsTab::ExternalIdes => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Configured External IDEs").strong());
                        if ui.button("Re-detect Installed IDEs").clicked() {
                            crate::ide::merge_detected_ides(&mut settings.external_ides);
                            dirty = true;
                        }
                    });
                    ui.add_space(6.0);

                    let mut remove_idx = None;
                    let mut set_default_id = None;
                    for (i, ide) in settings.external_ides.iter().enumerate() {
                        Frame::new()
                            .fill(palette.elevated_bg)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&ide.name).strong());
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(ide.executable.to_string_lossy())
                                                .small()
                                                .monospace()
                                                .color(palette.text_muted),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.small_button("Remove").clicked() {
                                            remove_idx = Some(i);
                                        }
                                        if ide.is_default {
                                            ui.label(RichText::new("Default").color(palette.accent));
                                        } else if ui.small_button("Set Default").clicked() {
                                            set_default_id = Some(ide.id.clone());
                                        }
                                    });
                                });
                            });
                    }
                    if let Some(i) = remove_idx {
                        settings.external_ides.remove(i);
                        dirty = true;
                    }
                    if let Some(id) = set_default_id {
                        settings.set_default_ide(&id);
                        dirty = true;
                    }

                    ui.add_space(10.0);
                    ui.separator();
                    ui.label(RichText::new("Add Custom IDE / Editor").strong());
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        ui.text_edit_singleline(&mut state.new_ide_name);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Executable:");
                        ui.text_edit_singleline(&mut state.new_ide_exe);
                        if ui.button("Browse...").clicked()
                            && let Some(p) = rfd::FileDialog::new().pick_file() {
                                state.new_ide_exe = p.to_string_lossy().into_owned();
                            }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Args template:");
                        ui.add(
                            egui::TextEdit::singleline(&mut state.new_ide_args)
                                .hint_text("-g {file}:{line}"),
                        );
                    });
                    if ui.button("+ Add IDE").clicked()
                        && !state.new_ide_name.trim().is_empty()
                        && !state.new_ide_exe.trim().is_empty()
                    {
                        let args: Vec<String> = if state.new_ide_args.trim().is_empty() {
                            vec!["{file}".to_owned()]
                        } else {
                            state
                                .new_ide_args
                                .split_whitespace()
                                .map(ToOwned::to_owned)
                                .collect()
                        };
                        settings.external_ides.push(ExternalIdeEntry {
                            id: format!("custom_{}", settings.external_ides.len() + 1),
                            name: state.new_ide_name.trim().to_owned(),
                            executable: PathBuf::from(state.new_ide_exe.trim()),
                            args_template: args,
                            is_default: settings.external_ides.is_empty(),
                            detected: false,
                        });
                        state.new_ide_name.clear();
                        state.new_ide_exe.clear();
                        state.new_ide_args.clear();
                        dirty = true;
                    }
                }
            }});

            // Sticky Confirm / Cancel Footer
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if dirty {
                    ui.label(
                        RichText::new("● Unsaved changes")
                            .small()
                            .strong()
                            .color(palette.accent),
                    );
                } else {
                    ui.label(
                        RichText::new("No pending changes")
                            .small()
                            .color(palette.text_muted),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if crate::ui::components::primary_button(
                        ui,
                        "Confirm",
                        palette,
                        Some(egui::vec2(92.0, 28.0)),
                    )
                    .clicked()
                    {
                        confirm_clicked = true;
                    }
                    ui.add_space(6.0);
                    if ui
                        .add(
                            egui::Button::new("Cancel")
                                .min_size(egui::vec2(80.0, 28.0)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        cancel_clicked = true;
                    }
                });
            });
        });

    state.dirty = dirty;
    state.fonts_dirty = fonts_dirty;

    if open_theme_builder {
        return Some(SettingsModalAction::OpenThemeBuilder);
    }

    if confirm_clicked {
        if let Some(mut confirmed) = state.draft.take() {
            confirmed.clamp_values();
            *live_settings = confirmed;
        }
        state.draft = Some(live_settings.clone());
        let fonts_changed = state.fonts_dirty;
        state.dirty = false;
        state.fonts_dirty = false;
        return Some(SettingsModalAction::Confirmed { fonts_changed });
    }

    if cancel_clicked || !is_open {
        state.open = false;
        state.draft = None;
        state.dirty = false;
        state.fonts_dirty = false;
        return None;
    }

    state.open = is_open;
    None
}

fn settings_card(ui: &mut Ui, title: &str, palette: &ThemePalette, add_contents: impl FnOnce(&mut Ui)) {
    let card_w = (ui.available_width() - 26.0).max(200.0);
    Frame::new()
        .fill(palette.canvas_bg)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(card_w);
            ui.label(
                RichText::new(title)
                    .size(10.5)
                    .strong()
                    .color(palette.text_muted),
            );
            ui.add_space(6.0);
            add_contents(ui);
        });
}

pub enum DiagDrawerAction {
    JumpToFile { rel_path: String, line: usize },
    CancelRun,
}

pub fn show_diagnostics_drawer(
    ui: &mut Ui,
    diagnostics: &[CargoDiagnostic],
    raw_output: &str,
    running: bool,
    show_raw: &mut bool,
    palette: &ThemePalette,
) -> Option<DiagDrawerAction> {
    let mut action = None;
    let err_count = diagnostics.iter().filter(|d| d.level == DiagLevel::Error).count();
    let warn_count = diagnostics.iter().filter(|d| d.level == DiagLevel::Warning).count();

    ui.horizontal(|ui| {
        ui.label(RichText::new("Cargo Diagnostics").strong());
        if running {
            ui.spinner();
            ui.label(
                RichText::new(format!("Running... ({err_count} err, {warn_count} warn)"))
                    .color(palette.accent),
            );
            if ui
                .small_button(RichText::new("Cancel ×").color(palette.error))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                action = Some(DiagDrawerAction::CancelRun);
            }
        } else {
            ui.label(RichText::new(format!("{err_count} errors")).color(palette.error));
            ui.label(RichText::new(format!("{warn_count} warnings")).color(palette.warning));
        }
        ui.separator();
        ui.toggle_value(show_raw, "Raw Output");
    });
    ui.separator();

    egui::ScrollArea::vertical().max_height(155.0).show(ui, |ui| {
        if *show_raw {
            ui.label(RichText::new(raw_output).monospace().size(11.5));
        } else if diagnostics.is_empty() && !running {
            ui.label(RichText::new("No compiler errors or warnings.").color(palette.success));
        } else {
            for d in diagnostics {
                let col = if d.level == DiagLevel::Error {
                    palette.error
                } else {
                    palette.warning
                };
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if d.level == DiagLevel::Error { "ERR" } else { "WARN" })
                            .monospace()
                            .strong()
                            .color(col),
                    );
                    if let Some(rel) = &d.file_rel {
                        let ln = d.line.unwrap_or(1);
                        if ui
                            .link(RichText::new(format!("{rel}:{ln}")).monospace())
                            .clicked()
                        {
                            action = Some(DiagDrawerAction::JumpToFile {
                                rel_path: rel.clone(),
                                line: ln,
                            });
                        }
                    }
                    ui.label(RichText::new(&d.message).color(palette.text_primary));
                });
            }
        }
    });

    action
}
