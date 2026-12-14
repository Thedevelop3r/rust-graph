use std::path::PathBuf;

use egui::{Align, CornerRadius, Frame, Layout, RichText, Stroke, Ui, Vec2};

use crate::config::{AppSettings, ThemeMode};
use crate::theme::ThemePalette;

pub enum HubAction {
    OpenFolderDialog,
    OpenProject(PathBuf),
    RemoveRecent(PathBuf),
    TogglePinRecent(PathBuf),
    OpenSettings,
    SettingsChanged,
}

pub fn show_welcome_hub(
    ui: &mut Ui,
    settings: &mut AppSettings,
    palette: &ThemePalette,
) -> Option<HubAction> {
    let mut action = None;

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.add_space(28.0);

        // Centered brand header
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("rust-graph")
                    .size(34.0)
                    .strong()
                    .color(palette.accent),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("Visual Architecture, Built-in Code Explorer & Git Time-Travel for Rust Projects")
                    .size(14.5)
                    .color(palette.text_secondary),
            );
        });

        ui.add_space(28.0);

        let avail = ui.available_width();
        let content_w = avail.min(1060.0);
        let side_pad = ((avail - content_w) * 0.5).max(16.0);

        ui.horizontal(|ui| {
            ui.add_space(side_pad);
            ui.allocate_ui(Vec2::new(content_w, 600.0), |ui| {
                ui.columns(2, |cols| {
                    // Left column: Dropzone + Recent Projects
                    cols[0].vertical(|ui| {
                        Frame::new()
                            .fill(palette.card_bg)
                            .stroke(Stroke::new(1.5_f32, palette.accent))
                            .corner_radius(CornerRadius::same(settings.card_corner_radius as u8))
                            .inner_margin(24.0)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new("+ Add Rust Project")
                                            .size(20.0)
                                            .strong()
                                            .color(palette.text_primary),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new("Drop a Rust workspace folder or Cargo.toml anywhere on this window")
                                            .color(palette.text_secondary),
                                    );
                                    ui.add_space(16.0);
                                    let btn = egui::Button::new(
                                        RichText::new("Browse Folder...")
                                            .strong()
                                            .color(palette.on_accent()),
                                    )
                                    .fill(palette.accent)
                                    .min_size(Vec2::new(170.0, 36.0));
                                    if ui
                                        .add(btn)
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        action = Some(HubAction::OpenFolderDialog);
                                    }
                                });
                            });

                        ui.add_space(20.0);
                        ui.label(
                            RichText::new("RECENT PROJECTS")
                                .size(11.5)
                                .strong()
                                .color(palette.text_muted),
                        );
                        ui.add_space(8.0);

                        if settings.recent_projects.is_empty() {
                            Frame::new()
                                .fill(palette.card_bg)
                                .stroke(Stroke::new(1.0_f32, palette.border))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(16.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(
                                        RichText::new("No recent projects yet. Open any Rust workspace to visualize its architecture.")
                                            .color(palette.text_muted),
                                    );
                                });
                        } else {
                            let recents = settings.recent_projects.clone();
                            for proj in recents {
                                Frame::new()
                                    .fill(palette.card_bg)
                                    .stroke(Stroke::new(1.0_f32, palette.border))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(12.0)
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(&proj.name)
                                                            .strong()
                                                            .size(14.5)
                                                            .color(palette.text_primary),
                                                    );
                                                    if let Some(branch) = &proj.git_branch {
                                                        Frame::new()
                                                            .fill(palette.elevated_bg)
                                                            .stroke(Stroke::new(1.0_f32, palette.border))
                                                            .corner_radius(CornerRadius::same(4))
                                                            .inner_margin(egui::Margin::symmetric(6, 2))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    RichText::new(branch)
                                                                        .monospace()
                                                                        .size(11.0)
                                                                        .color(palette.crate_color),
                                                                );
                                                            });
                                                    }
                                                });
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(proj.path.to_string_lossy())
                                                            .font(egui::FontId::new(
                                                                11.5,
                                                                egui::FontFamily::Monospace,
                                                            ))
                                                            .color(palette.text_muted),
                                                    )
                                                    .truncate(),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} crates • {} files",
                                                        proj.crate_count, proj.file_count
                                                    ))
                                                    .small()
                                                    .color(palette.text_secondary),
                                                );
                                            });
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if ui.button("Open").clicked() {
                                                    action = Some(HubAction::OpenProject(proj.path.clone()));
                                                }
                                                let pin_txt = if proj.pinned { "Unpin" } else { "Pin" };
                                                if ui.small_button(pin_txt).clicked() {
                                                    action = Some(HubAction::TogglePinRecent(proj.path.clone()));
                                                }
                                                if ui.small_button("×").on_hover_text("Remove").clicked() {
                                                    action = Some(HubAction::RemoveRecent(proj.path.clone()));
                                                }
                                            });
                                        });
                                    });
                                ui.add_space(8.0);
                            }
                        }
                    });

                    // Right column: Quick Preferences
                    cols[1].vertical(|ui| {
                        Frame::new()
                            .fill(palette.card_bg)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .corner_radius(CornerRadius::same(settings.card_corner_radius as u8))
                            .inner_margin(20.0)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Quick Preferences")
                                            .size(17.0)
                                            .strong()
                                            .color(palette.text_primary),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui
                                            .button("All Settings...")
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            action = Some(HubAction::OpenSettings);
                                        }
                                    });
                                });
                                ui.add_space(12.0);
                                ui.separator();
                                ui.add_space(10.0);

                                // Theme selector
                                ui.label(RichText::new("Appearance").strong());
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    for &mode in ThemeMode::builtin_modes() {
                                        if ui
                                            .selectable_value(&mut settings.theme_mode, mode, mode.label())
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .changed()
                                        {
                                            settings.active_custom_theme = None;
                                            action = Some(HubAction::SettingsChanged);
                                        }
                                    }
                                    for ct in settings.custom_themes.clone() {
                                        let is_sel = settings.theme_mode == ThemeMode::Custom
                                            && settings.active_custom_theme.as_deref()
                                                == Some(ct.name.as_str());
                                        if ui
                                            .selectable_label(is_sel, format!("★ {}", ct.name))
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            settings.theme_mode = ThemeMode::Custom;
                                            settings.active_custom_theme = Some(ct.name);
                                            action = Some(HubAction::SettingsChanged);
                                        }
                                    }
                                });

                                ui.add_space(14.0);
                                ui.label(RichText::new("Default External IDE").strong());
                                ui.add_space(4.0);
                                let current_ide = settings
                                    .default_ide()
                                    .map(|i| i.name.clone())
                                    .unwrap_or_else(|| "None detected".to_owned());
                                let ide_list: Vec<(String, String)> = settings
                                    .external_ides
                                    .iter()
                                    .map(|i| (i.id.clone(), i.name.clone()))
                                    .collect();
                                egui::ComboBox::from_id_salt("hub_default_ide")
                                    .selected_text(current_ide)
                                    .width(ui.available_width() - 8.0)
                                    .show_ui(ui, |ui| {
                                        for (id, name) in ide_list {
                                            let is_def = settings
                                                .default_ide()
                                                .map(|d| d.id == id)
                                                .unwrap_or(false);
                                            if ui.selectable_label(is_def, name).clicked() {
                                                settings.set_default_ide(&id);
                                                action = Some(HubAction::SettingsChanged);
                                            }
                                        }
                                    });

                                ui.add_space(14.0);
                                if ui
                                    .checkbox(&mut settings.auto_reload_on_save, "Auto-reload graph on file save")
                                    .changed()
                                {
                                    action = Some(HubAction::SettingsChanged);
                                }
                                if ui
                                    .checkbox(&mut settings.show_private_symbols, "Show private functions & variables")
                                    .changed()
                                {
                                    action = Some(HubAction::SettingsChanged);
                                }
                                if ui
                                    .checkbox(&mut settings.enable_git_indexing, "Enable Git commit & heatmap indexing")
                                    .changed()
                                {
                                    action = Some(HubAction::SettingsChanged);
                                }
                                if ui
                                    .checkbox(&mut settings.deep_analysis, "Deep Analysis (full AST on large files)")
                                    .on_hover_text("Enable full syn AST parsing even on large Rust files (up to 4 MB)")
                                    .changed()
                                {
                                    action = Some(HubAction::SettingsChanged);
                                }

                                ui.add_space(14.0);
                                ui.label(RichText::new("UI Scale & Font Size").strong());
                                ui.add_space(4.0);
                                if ui
                                    .add(
                                        egui::Slider::new(&mut settings.ui_scale, 0.75..=1.75)
                                            .text("Scale")
                                            .step_by(0.05),
                                    )
                                    .changed()
                                {
                                    action = Some(HubAction::SettingsChanged);
                                }
                                if ui
                                    .add(
                                        egui::Slider::new(&mut settings.code_font_size, 10.0..=22.0)
                                            .text("Code pt")
                                            .step_by(0.5),
                                    )
                                    .changed()
                                {
                                    action = Some(HubAction::SettingsChanged);
                                }
                            });
                    });
                });
            });
        });
    });

    action
}
