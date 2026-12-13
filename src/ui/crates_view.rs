use egui::{CornerRadius, Frame, RichText, Stroke, Ui};

use crate::graph::ProjectGraph;
use crate::parser::DepKind;
use crate::theme::ThemePalette;

#[derive(Debug, Clone)]
pub struct CratesViewState {
    pub show_workspace: bool,
    pub show_direct: bool,
    pub show_dev: bool,
    pub selected_crate: Option<String>,
}

impl Default for CratesViewState {
    fn default() -> Self {
        Self {
            show_workspace: true,
            show_direct: true,
            show_dev: true,
            selected_crate: None,
        }
    }
}

pub fn show_crates_view(
    ui: &mut Ui,
    graph: &ProjectGraph,
    state: &mut CratesViewState,
    palette: &ThemePalette,
) {
    if state.selected_crate.is_none() {
        state.selected_crate = graph.crates.first().map(|c| c.name.clone());
    }

    let left_w = 240.0;
    let right_w = 290.0;
    let center_w = (ui.available_width() - left_w - right_w - 24.0).max(280.0);
    let body_h = ui.available_height().max(200.0);

    ui.horizontal_top(|ui| {
        // Left sidebar: Filters & Crate list
        ui.allocate_ui(egui::vec2(left_w, body_h), |ui| {
            ui.label(RichText::new("CRATE FILTERS").size(11.0).strong().color(palette.text_muted));
            ui.checkbox(&mut state.show_workspace, "Workspace Crates");
            ui.checkbox(&mut state.show_direct, "Direct Dependencies");
            ui.checkbox(&mut state.show_dev, "Dev / Build Deps");
            ui.separator();

            egui::ScrollArea::vertical().id_salt("crates_list").show(ui, |ui| {
                for k in &graph.crates {
                    if k.is_workspace_member && !state.show_workspace {
                        continue;
                    }
                    if !k.is_workspace_member && !state.show_direct {
                        continue;
                    }
                    let sel = state.selected_crate.as_deref() == Some(k.name.as_str());
                    let badge_col = if k.is_workspace_member {
                        palette.entry_color
                    } else {
                        palette.crate_color
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("●").color(badge_col));
                        if ui
                            .selectable_label(sel, format!("{}  v{}", k.name, k.version))
                            .clicked()
                        {
                            state.selected_crate = Some(k.name.clone());
                        }
                    });
                }
            });
        });

        ui.separator();

        // Center: Layered Workspace -> External Crates view
        ui.allocate_ui(egui::vec2(center_w, body_h), |ui| {
            egui::ScrollArea::both().id_salt("crates_cards").show(ui, |ui| {
                if state.show_workspace {
                    ui.label(
                        RichText::new("WORKSPACE CRATES")
                            .size(11.5)
                            .strong()
                            .color(palette.entry_color),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for k in graph.crates.iter().filter(|c| c.is_workspace_member) {
                            let sel = state.selected_crate.as_deref() == Some(k.name.as_str());
                            let resp = Frame::new()
                                .fill(palette.card_bg)
                                .stroke(Stroke::new(
                                    if sel { 2.0 } else { 1.3_f32 },
                                    palette.entry_color,
                                ))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(14.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(210.0);
                                    ui.label(RichText::new(&k.name).strong().size(15.0));
                                    ui.label(
                                        RichText::new(format!("v{} • {} deps", k.version, k.dependencies.len()))
                                            .monospace()
                                            .small()
                                            .color(palette.text_secondary),
                                    );
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.clicked() {
                                state.selected_crate = Some(k.name.clone());
                            }
                        }
                    });
                    ui.add_space(20.0);
                }

                if state.show_direct {
                    ui.label(
                        RichText::new("EXTERNAL DEPENDENCIES")
                            .size(11.5)
                            .strong()
                            .color(palette.crate_color),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        for k in graph.crates.iter().filter(|c| !c.is_workspace_member) {
                            let sel = state.selected_crate.as_deref() == Some(k.name.as_str());
                            let resp = Frame::new()
                                .fill(palette.card_bg)
                                .stroke(Stroke::new(
                                    if sel { 2.0 } else { 1.1_f32 },
                                    if sel { palette.accent } else { palette.crate_color },
                                ))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(10.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(155.0);
                                    ui.label(RichText::new(&k.name).strong().monospace());
                                    ui.label(
                                        RichText::new(&k.version)
                                            .small()
                                            .monospace()
                                            .color(palette.text_muted),
                                    );
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.clicked() {
                                state.selected_crate = Some(k.name.clone());
                            }
                        }
                    });
                }
            });
        });

        ui.separator();

        // Right Inspector: Crate Details & Reverse Dependencies
        ui.allocate_ui(egui::vec2(right_w, body_h), |ui| {
            if let Some(sel_name) = state.selected_crate.as_deref() {
                if let Some(k) = graph.crates.iter().find(|c| c.name == sel_name) {
                    ui.label(
                        RichText::new(format!("Crate Details: {}", k.name))
                            .strong()
                            .size(15.0),
                    );
                    ui.label(
                        RichText::new(format!("Version: {}", k.version))
                            .monospace()
                            .color(palette.text_secondary),
                    );
                    if let Some(lic) = &k.license {
                        ui.label(RichText::new(format!("License: {lic}")).small().color(palette.text_muted));
                    }
                    ui.add_space(10.0);
                    ui.separator();
                    ui.label(RichText::new(format!("Direct Dependencies ({})", k.dependencies.len())).strong());
                    egui::ScrollArea::vertical()
                        .id_salt("crate_deps_scroll")
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for d in &k.dependencies {
                                if !state.show_dev && d.kind != DepKind::Normal {
                                    continue;
                                }
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(&d.name).monospace());
                                    ui.label(RichText::new(&d.req).small().color(palette.text_muted));
                                });
                            }
                        });

                    ui.add_space(10.0);
                    ui.separator();
                    let used_by: Vec<&str> = graph
                        .crates
                        .iter()
                        .filter(|c| c.dependencies.iter().any(|d| d.name == k.name))
                        .map(|c| c.name.as_str())
                        .collect();
                    ui.label(RichText::new(format!("Used By ({})", used_by.len())).strong());
                    for u in used_by {
                        ui.label(RichText::new(format!("• {u}")).monospace().color(palette.crate_color));
                    }
                }
            }
        });
    });
}
