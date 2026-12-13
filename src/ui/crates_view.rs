use std::collections::HashMap;

use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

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
    let right_w = 300.0;
    let center_w = (ui.available_width() - left_w - right_w - 24.0).max(300.0);
    let body_h = ui.available_height().max(240.0);

    ui.horizontal_top(|ui| {
        // Left sidebar: Filters & Crate list
        ui.allocate_ui(egui::vec2(left_w, body_h), |ui| {
            ui.label(
                RichText::new("CRATE FILTERS")
                    .size(11.0)
                    .strong()
                    .color(palette.text_muted),
            );
            ui.checkbox(&mut state.show_workspace, "Workspace Crates");
            ui.checkbox(&mut state.show_direct, "Direct Dependencies");
            ui.checkbox(&mut state.show_dev, "Dev / Build Deps");
            ui.separator();

            egui::ScrollArea::vertical()
                .id_salt("crates_list")
                .show(ui, |ui| {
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

        // Center: Visual Layered Crate Dependency Graph with Directional Arrows
        ui.allocate_ui(egui::vec2(center_w, body_h), |ui| {
            egui::ScrollArea::both()
                .id_salt("crates_canvas_scroll")
                .show(ui, |ui| {
                    let ws_crates: Vec<_> = if state.show_workspace {
                        graph
                            .crates
                            .iter()
                            .filter(|c| c.is_workspace_member)
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let ext_crates: Vec<_> = if state.show_direct {
                        graph
                            .crates
                            .iter()
                            .filter(|c| !c.is_workspace_member)
                            .collect()
                    } else {
                        Vec::new()
                    };

                    let card_w = 185.0f32;
                    let card_h = 62.0f32;
                    let gap_x = 24.0f32;
                    let gap_y = 22.0f32;
                    let cols = ((center_w - 40.0) / (card_w + gap_x)).floor().max(2.0) as usize;

                    let ws_rows = ws_crates.len().div_ceil(cols).max(1);
                    let ext_rows = ext_crates.len().div_ceil(cols).max(1);
                    let ws_section_h = if ws_crates.is_empty() {
                        0.0
                    } else {
                        44.0 + ws_rows as f32 * (card_h + gap_y) + 56.0
                    };
                    let total_h = (ws_section_h
                        + 44.0
                        + ext_rows as f32 * (card_h + gap_y)
                        + 40.0)
                        .max(body_h - 12.0);
                    let total_w = (cols as f32 * (card_w + gap_x) + 48.0).max(center_w - 12.0);

                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::click());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 0.0, palette.canvas_bg);

                    let mut card_rects: HashMap<&str, Rect> = HashMap::new();

                    // Compute workspace crate rects
                    let mut y = rect.min.y + 38.0;
                    if !ws_crates.is_empty() {
                        painter.text(
                            Pos2::new(rect.min.x + 20.0, rect.min.y + 18.0),
                            Align2::LEFT_CENTER,
                            "WORKSPACE CRATES",
                            FontId::new(11.0, FontFamily::Proportional),
                            palette.entry_color,
                        );
                        for (i, k) in ws_crates.iter().enumerate() {
                            let c = i % cols;
                            let r = i / cols;
                            let pos = Pos2::new(
                                rect.min.x + 20.0 + c as f32 * (card_w + gap_x),
                                y + r as f32 * (card_h + gap_y),
                            );
                            card_rects.insert(
                                k.name.as_str(),
                                Rect::from_min_size(pos, Vec2::new(card_w, card_h)),
                            );
                        }
                        y += ws_rows as f32 * (card_h + gap_y) + 56.0;
                    }

                    // Compute external crate rects
                    if !ext_crates.is_empty() {
                        painter.text(
                            Pos2::new(rect.min.x + 20.0, y - 20.0),
                            Align2::LEFT_CENTER,
                            "EXTERNAL DEPENDENCIES",
                            FontId::new(11.0, FontFamily::Proportional),
                            palette.crate_color,
                        );
                        for (i, k) in ext_crates.iter().enumerate() {
                            let c = i % cols;
                            let r = i / cols;
                            let pos = Pos2::new(
                                rect.min.x + 20.0 + c as f32 * (card_w + gap_x),
                                y + r as f32 * (card_h + gap_y),
                            );
                            card_rects.insert(
                                k.name.as_str(),
                                Rect::from_min_size(pos, Vec2::new(card_w, card_h)),
                            );
                        }
                    }

                    // Draw directional dependency curves (behind cards)
                    for k in &ws_crates {
                        let Some(&from_r) = card_rects.get(k.name.as_str()) else {
                            continue;
                        };
                        let from_sel = state.selected_crate.as_deref() == Some(k.name.as_str());
                        for dep in &k.dependencies {
                            if !state.show_dev && dep.kind != DepKind::Normal {
                                continue;
                            }
                            let Some(&to_r) = card_rects.get(dep.name.as_str()) else {
                                continue;
                            };
                            let to_sel =
                                state.selected_crate.as_deref() == Some(dep.name.as_str());
                            let highlighted = from_sel || to_sel;
                            let base_col = if highlighted {
                                palette.accent
                            } else {
                                palette.crate_color
                            };
                            let alpha = if highlighted { 220 } else { 75 };
                            let col = Color32::from_rgba_unmultiplied(
                                base_col.r(),
                                base_col.g(),
                                base_col.b(),
                                alpha,
                            );
                            let p1 = Pos2::new(from_r.center().x, from_r.max.y);
                            let p2 = Pos2::new(to_r.center().x, to_r.min.y);
                            let mid_y = (p1.y + p2.y) * 0.5;
                            let c1 = Pos2::new(p1.x, mid_y);
                            let c2 = Pos2::new(p2.x, mid_y);
                            let pts: Vec<Pos2> = (0..=14)
                                .map(|s| {
                                    let t = s as f32 / 14.0;
                                    let mt = 1.0 - t;
                                    Pos2::new(
                                        mt * mt * mt * p1.x
                                            + 3.0 * mt * mt * t * c1.x
                                            + 3.0 * mt * t * t * c2.x
                                            + t * t * t * p2.x,
                                        mt * mt * mt * p1.y
                                            + 3.0 * mt * mt * t * c1.y
                                            + 3.0 * mt * t * t * c2.y
                                            + t * t * t * p2.y,
                                    )
                                })
                                .collect();
                            painter.add(egui::Shape::line(
                                pts,
                                Stroke::new(if highlighted { 2.0_f32 } else { 1.2_f32 }, col),
                            ));
                        }
                    }

                    // Draw cards & handle click selection
                    let click_pos = if response.clicked() {
                        response.interact_pointer_pos()
                    } else {
                        None
                    };

                    for k in ws_crates.iter().chain(ext_crates.iter()) {
                        let Some(&r) = card_rects.get(k.name.as_str()) else {
                            continue;
                        };
                        if let Some(pos) = click_pos
                            && r.contains(pos) {
                                state.selected_crate = Some(k.name.clone());
                            }
                        let sel = state.selected_crate.as_deref() == Some(k.name.as_str());
                        let stroke_col = if sel {
                            palette.accent
                        } else if k.is_workspace_member {
                            palette.entry_color
                        } else {
                            palette.crate_color
                        };
                        painter.rect_filled(r, CornerRadius::same(8), palette.card_bg);
                        painter.rect_stroke(
                            r,
                            CornerRadius::same(8),
                            Stroke::new(if sel { 2.2_f32 } else { 1.2_f32 }, stroke_col),
                            StrokeKind::Inside,
                        );

                        let cp = painter.with_clip_rect(r);
                        cp.text(
                            Pos2::new(r.min.x + 12.0, r.min.y + 22.0),
                            Align2::LEFT_CENTER,
                            &k.name,
                            FontId::new(13.0, FontFamily::Monospace),
                            palette.text_primary,
                        );
                        cp.text(
                            Pos2::new(r.min.x + 12.0, r.min.y + 44.0),
                            Align2::LEFT_CENTER,
                            if k.is_workspace_member {
                                format!("v{} • {} deps", k.version, k.dependencies.len())
                            } else {
                                format!("v{}", k.version)
                            },
                            FontId::new(10.5, FontFamily::Monospace),
                            palette.text_muted,
                        );
                    }
                });
        });

        ui.separator();

        // Right Inspector: Crate Details, Feature Flags & Reverse Dependencies
        ui.allocate_ui(egui::vec2(right_w, body_h), |ui| {
            if let Some(sel_name) = state.selected_crate.as_deref()
                && let Some(k) = graph.crates.iter().find(|c| c.name == sel_name) {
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
                        ui.label(
                            RichText::new(format!("License: {lic}"))
                                .small()
                                .color(palette.text_muted),
                        );
                    }
                    ui.add_space(10.0);
                    ui.separator();
                    ui.label(
                        RichText::new(format!("Direct Dependencies ({})", k.dependencies.len()))
                            .strong(),
                    );
                    egui::ScrollArea::vertical()
                        .id_salt("crate_deps_scroll")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            for d in &k.dependencies {
                                if !state.show_dev && d.kind != DepKind::Normal {
                                    continue;
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(&d.name).monospace().strong());
                                    ui.label(
                                        RichText::new(&d.req)
                                            .small()
                                            .monospace()
                                            .color(palette.text_muted),
                                    );
                                    for feat in d.features.iter().take(3) {
                                        Frame::new()
                                            .fill(palette.elevated_bg)
                                            .stroke(Stroke::new(1.0_f32, palette.border))
                                            .corner_radius(CornerRadius::same(4))
                                            .inner_margin(egui::Margin::symmetric(5, 1))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(feat)
                                                        .small()
                                                        .monospace()
                                                        .color(palette.crate_color),
                                                );
                                            });
                                    }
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
                        ui.label(
                            RichText::new(format!("• {u}"))
                                .monospace()
                                .color(palette.crate_color),
                        );
                    }
                }
        });
    });
}
