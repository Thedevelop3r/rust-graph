use std::collections::HashMap;
use std::path::PathBuf;

use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Frame, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::cargo_diag::CargoRunKind;
use crate::config::AppSettings;
use crate::graph::ProjectGraph;
use crate::parser::DepKind;
use crate::theme::ThemePalette;

#[derive(Debug, Clone)]
pub struct CrateContextMenu {
    pub crate_name: String,
    pub screen_pos: Pos2,
}

#[derive(Debug, Clone)]
pub struct CratesViewState {
    pub show_workspace: bool,
    pub show_direct: bool,
    pub show_dev: bool,
    pub search_query: String,
    pub selected_crate: Option<String>,
    pub context_menu: Option<CrateContextMenu>,
}

impl Default for CratesViewState {
    fn default() -> Self {
        Self {
            show_workspace: true,
            show_direct: true,
            show_dev: true,
            search_query: String::new(),
            selected_crate: None,
            context_menu: None,
        }
    }
}

pub enum CratesAction {
    OpenManifestInEditor(PathBuf),
    OpenManifestInIde {
        ide_id: String,
        path: PathBuf,
    },
    OpenManifestInDefaultIde(PathBuf),
    JumpToCrateOnGraph(String),
    ExploreCrateOneLayer(String),
    RunCargoForCrate {
        kind: CargoRunKind,
        crate_name: String,
    },
    ViewManifestGitHistory(PathBuf),
    RevealCrateFolder(PathBuf),
    CopyText(String),
    OpenUrl(String),
    ConfigureIdes,
}

pub fn show_crates_view(
    ui: &mut Ui,
    graph: &ProjectGraph,
    state: &mut CratesViewState,
    settings: &AppSettings,
    palette: &ThemePalette,
) -> Option<CratesAction> {
    let mut action = None;

    if state.selected_crate.is_none() {
        state.selected_crate = graph.crates.first().map(|c| c.name.clone());
    }

    // Aggregate per-crate file/LOC/symbol counts from parsed graph nodes
    let mut crate_stats: HashMap<&str, (usize, usize, usize)> = HashMap::new();
    for node in &graph.nodes {
        let entry = crate_stats
            .entry(node.crate_name.as_str())
            .or_insert((0, 0, 0));
        entry.0 += 1;
        entry.1 += node.loc;
        entry.2 += node.symbols.len();
    }

    // Map external crate name -> (DepKind, features) from workspace members
    let mut dep_meta: HashMap<&str, (DepKind, Vec<String>)> = HashMap::new();
    for k in graph.crates.iter().filter(|c| c.is_workspace_member) {
        for d in &k.dependencies {
            dep_meta
                .entry(d.name.as_str())
                .or_insert_with(|| (d.kind, d.features.clone()));
        }
    }

    let q = state.search_query.to_lowercase();
    let left_w = 250.0;
    let right_w = 320.0;
    let center_w = (ui.available_width() - left_w - right_w - 24.0).max(320.0);
    let body_h = ui.available_height().max(260.0);

    ui.horizontal_top(|ui| {
        // Left sidebar: Search, Filters & Crate list
        ui.allocate_ui_with_layout(
            egui::vec2(left_w, body_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
            let ws_count = graph.crates.iter().filter(|c| c.is_workspace_member).count();
            let ext_count = graph.crates.len().saturating_sub(ws_count);

            ui.label(
                RichText::new("CRATES & DEPENDENCIES")
                    .size(11.0)
                    .strong()
                    .color(palette.text_muted),
            );
            ui.label(
                RichText::new(format!("{ws_count} workspace • {ext_count} external"))
                    .small()
                    .color(palette.text_secondary),
            );
            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::singleline(&mut state.search_query)
                    .hint_text("Filter crates...")
                    .desired_width((left_w - 10.0).max(120.0)),
            );
            ui.add_space(4.0);
            ui.checkbox(&mut state.show_workspace, format!("Workspace Crates ({ws_count})"));
            ui.checkbox(&mut state.show_direct, format!("Direct Dependencies ({ext_count})"));
            ui.checkbox(&mut state.show_dev, "Include Dev / Build Deps");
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
                        if !q.is_empty() && !k.name.to_lowercase().contains(&q) {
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
                            let lbl = format!("{}  {}", k.name, k.version);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(&lbl).monospace().size(12.0).color(if sel {
                                            palette.accent
                                        } else {
                                            palette.text_primary
                                        }),
                                    )
                                    .fill(if sel {
                                        palette.accent_soft
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(Stroke::NONE)
                                    .truncate(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(&lbl)
                                .clicked()
                            {
                                state.selected_crate = Some(k.name.clone());
                            }
                        });
                    }
                });
        });

        ui.separator();

        // Center: Layered Visual Crate Dependency Graph with Directional Arrows
        ui.allocate_ui_with_layout(
            egui::vec2(center_w, body_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
            egui::ScrollArea::both()
                .id_salt("crates_canvas_scroll")
                .show(ui, |ui| {
                    let ws_crates: Vec<_> = if state.show_workspace {
                        graph
                            .crates
                            .iter()
                            .filter(|c| c.is_workspace_member)
                            .filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q))
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let ext_crates: Vec<_> = if state.show_direct {
                        graph
                            .crates
                            .iter()
                            .filter(|c| !c.is_workspace_member)
                            .filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q))
                            .filter(|c| {
                                if state.show_dev {
                                    true
                                } else {
                                    dep_meta
                                        .get(c.name.as_str())
                                        .map(|(dk, _)| *dk == DepKind::Normal)
                                        .unwrap_or(true)
                                }
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };

                    let ws_card_w = 240.0f32;
                    let ws_card_h = 84.0f32;
                    let ext_card_w = 195.0f32;
                    let ext_card_h = 74.0f32;
                    let gap_x = 20.0f32;
                    let gap_y = 22.0f32;

                    let ext_cols = ((center_w - 40.0) / (ext_card_w + gap_x))
                        .floor()
                        .max(2.0) as usize;
                    let ws_cols = ((center_w - 40.0) / (ws_card_w + gap_x))
                        .floor()
                        .max(1.0) as usize;

                    let ws_rows = ws_crates.len().div_ceil(ws_cols).max(1);
                    let ext_rows = ext_crates.len().div_ceil(ext_cols).max(1);
                    let ws_section_h = if ws_crates.is_empty() {
                        0.0
                    } else {
                        44.0 + ws_rows as f32 * (ws_card_h + gap_y) + 74.0
                    };
                    let total_h = (ws_section_h
                        + 44.0
                        + ext_rows as f32 * (ext_card_h + gap_y)
                        + 40.0)
                        .max(body_h - 12.0);
                    let total_w =
                        (ext_cols as f32 * (ext_card_w + gap_x) + 48.0).max(center_w - 12.0);

                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::click());
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 0.0, palette.canvas_bg);

                    // Subtle dot grid
                    let step = 28.0f32;
                    let mut gx = rect.min.x + 14.0;
                    while gx < rect.max.x {
                        let mut gy = rect.min.y + 14.0;
                        while gy < rect.max.y {
                            painter.circle_filled(Pos2::new(gx, gy), 1.1, palette.canvas_grid);
                            gy += step;
                        }
                        gx += step;
                    }

                    let mut card_rects: HashMap<&str, Rect> = HashMap::new();

                    // Center-aligned Workspace Crates tier
                    let mut y = rect.min.y + 38.0;
                    if !ws_crates.is_empty() {
                        painter.text(
                            Pos2::new(rect.min.x + 20.0, rect.min.y + 18.0),
                            Align2::LEFT_CENTER,
                            "WORKSPACE CRATES",
                            FontId::new(11.0, FontFamily::Proportional),
                            palette.entry_color,
                        );
                        let row_items = ws_crates.len().min(ws_cols);
                        let row_w = row_items as f32 * ws_card_w
                            + (row_items.saturating_sub(1)) as f32 * gap_x;
                        let start_x = rect.min.x + ((total_w - row_w) * 0.5).max(20.0);

                        for (i, k) in ws_crates.iter().enumerate() {
                            let c = i % ws_cols;
                            let r = i / ws_cols;
                            let pos = Pos2::new(
                                start_x + c as f32 * (ws_card_w + gap_x),
                                y + r as f32 * (ws_card_h + gap_y),
                            );
                            card_rects.insert(
                                k.name.as_str(),
                                Rect::from_min_size(pos, Vec2::new(ws_card_w, ws_card_h)),
                            );
                        }
                        y += ws_rows as f32 * (ws_card_h + gap_y) + 74.0;
                    }

                    // External Dependencies tier
                    if !ext_crates.is_empty() {
                        painter.text(
                            Pos2::new(rect.min.x + 20.0, y - 22.0),
                            Align2::LEFT_CENTER,
                            "EXTERNAL DEPENDENCIES",
                            FontId::new(11.0, FontFamily::Proportional),
                            palette.crate_color,
                        );
                        for (i, k) in ext_crates.iter().enumerate() {
                            let c = i % ext_cols;
                            let r = i / ext_cols;
                            let pos = Pos2::new(
                                rect.min.x + 20.0 + c as f32 * (ext_card_w + gap_x),
                                y + r as f32 * (ext_card_h + gap_y),
                            );
                            card_rects.insert(
                                k.name.as_str(),
                                Rect::from_min_size(pos, Vec2::new(ext_card_w, ext_card_h)),
                            );
                        }
                    }

                    // Draw curved dependency arrows with arrowheads (viewport-culled & budgeted for mega-repos)
                    let clip_rect = ui.clip_rect();
                    let mut drawn_arrows = 0usize;
                    let max_unhighlighted_arrows = 450usize;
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
                            if !clip_rect.intersects(from_r.union(to_r)) {
                                continue;
                            }
                            let to_sel =
                                state.selected_crate.as_deref() == Some(dep.name.as_str());
                            let highlighted = from_sel || to_sel;
                            if !highlighted {
                                if drawn_arrows >= max_unhighlighted_arrows {
                                    continue;
                                }
                                drawn_arrows += 1;
                            }
                            let base_col = if highlighted {
                                palette.accent
                            } else {
                                palette.crate_color
                            };
                            let alpha = if highlighted { 225 } else { 72 };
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
                            let pts: Vec<Pos2> = (0..=16)
                                .map(|s| {
                                    let t = s as f32 / 16.0;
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
                                pts.clone(),
                                Stroke::new(if highlighted { 2.0_f32 } else { 1.2_f32 }, col),
                            ));
                            if highlighted && pts.len() >= 2 {
                                let prev = pts[pts.len() - 2];
                                let dir = (p2 - prev).normalized();
                                let perp = Vec2::new(-dir.y, dir.x);
                                painter.add(egui::Shape::convex_polygon(
                                    vec![p2, p2 - dir * 7.0 + perp * 4.0, p2 - dir * 7.0 - perp * 4.0],
                                    col,
                                    Stroke::NONE,
                                ));
                            }
                        }
                    }

                    // Draw cards & handle click selection + floating options menu
                    let click_pos = if response.clicked() || response.secondary_clicked() {
                        response.interact_pointer_pos()
                    } else {
                        None
                    };
                    let mut clicked_any_card = false;

                    for k in ws_crates.iter().chain(ext_crates.iter()) {
                        let Some(&r) = card_rects.get(k.name.as_str()) else {
                            continue;
                        };
                        if let Some(pos) = click_pos
                            && r.contains(pos)
                        {
                            clicked_any_card = true;
                            state.selected_crate = Some(k.name.clone());
                            state.context_menu = Some(CrateContextMenu {
                                crate_name: k.name.clone(),
                                screen_pos: pos + Vec2::new(8.0, 6.0),
                            });
                        }
                        let sel = state.selected_crate.as_deref() == Some(k.name.as_str());
                        let stroke_col = if sel {
                            palette.accent
                        } else if k.is_workspace_member {
                            palette.entry_color
                        } else {
                            palette.crate_color
                        };

                        // Subtle shadow
                        painter.rect_filled(
                            r.translate(Vec2::new(0.0, 3.0)),
                            CornerRadius::same(8),
                            Color32::from_rgba_unmultiplied(0, 0, 0, if palette.is_dark { 65 } else { 20 }),
                        );
                        painter.rect_filled(r, CornerRadius::same(8), palette.card_bg);
                        painter.rect_stroke(
                            r,
                            CornerRadius::same(8),
                            Stroke::new(if sel { 2.2_f32 } else { 1.2_f32 }, stroke_col),
                            StrokeKind::Inside,
                        );

                        let cp = painter.with_clip_rect(r);
                        // Title + version
                        cp.text(
                            Pos2::new(r.min.x + 12.0, r.min.y + 20.0),
                            Align2::LEFT_CENTER,
                            &k.name,
                            FontId::new(13.5, FontFamily::Monospace),
                            palette.text_primary,
                        );

                        if k.is_workspace_member {
                            let (files, loc, syms) = crate_stats
                                .get(k.name.as_str())
                                .copied()
                                .unwrap_or((0, 0, 0));
                            cp.text(
                                Pos2::new(r.min.x + 12.0, r.min.y + 42.0),
                                Align2::LEFT_CENTER,
                                format!("v{}  •  {} deps", k.version, k.dependencies.len()),
                                FontId::new(10.5, FontFamily::Monospace),
                                palette.entry_color,
                            );
                            cp.text(
                                Pos2::new(r.min.x + 12.0, r.min.y + 64.0),
                                Align2::LEFT_CENTER,
                                format!("{files} files • {loc} LOC • {syms} symbols"),
                                FontId::new(10.0, FontFamily::Monospace),
                                palette.text_muted,
                            );
                        } else {
                            let (dk, feats) = dep_meta
                                .get(k.name.as_str())
                                .cloned()
                                .unwrap_or((DepKind::Normal, Vec::new()));
                            let kind_tag = match dk {
                                DepKind::Normal => "DEP",
                                DepKind::Dev => "DEV",
                                DepKind::Build => "BUILD",
                            };
                            cp.text(
                                Pos2::new(r.min.x + 12.0, r.min.y + 40.0),
                                Align2::LEFT_CENTER,
                                format!("[{kind_tag}]  v{}", k.version),
                                FontId::new(10.5, FontFamily::Monospace),
                                palette.crate_color,
                            );
                            if !feats.is_empty() {
                                cp.text(
                                    Pos2::new(r.min.x + 12.0, r.min.y + 59.0),
                                    Align2::LEFT_CENTER,
                                    format!("features: {}", feats.join(", ")),
                                    FontId::new(9.5, FontFamily::Monospace),
                                    palette.text_muted,
                                );
                            }
                        }
                    }

                    if click_pos.is_some() && !clicked_any_card {
                        state.context_menu = None;
                    }
                });
        });

        ui.separator();

        // Right Inspector: Crate Details, Actions, Feature Flags & Reverse Dependencies
        ui.allocate_ui_with_layout(
            egui::vec2(right_w, body_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
            egui::ScrollArea::vertical()
                .id_salt("crate_inspector_scroll")
                .show(ui, |ui| {
                    if let Some(sel_name) = state.selected_crate.as_deref()
                        && let Some(k) = graph.crates.iter().find(|c| c.name == sel_name)
                    {
                        ui.label(
                            RichText::new(if k.is_workspace_member {
                                "WORKSPACE CRATE"
                            } else {
                                "EXTERNAL CRATE"
                            })
                            .size(10.5)
                            .strong()
                            .color(if k.is_workspace_member {
                                palette.entry_color
                            } else {
                                palette.crate_color
                            }),
                        );
                        ui.label(RichText::new(&k.name).strong().size(17.0).monospace());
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

                        if k.is_workspace_member {
                            let (files, loc, syms) = crate_stats
                                .get(k.name.as_str())
                                .copied()
                                .unwrap_or((0, 0, 0));
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!(
                                    "{files} files  •  {loc} LOC  •  {syms} symbols"
                                ))
                                .small()
                                .color(palette.fn_color),
                            );
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                if k.manifest_path.exists() {
                                    let manifest_name = k
                                        .manifest_path
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("Manifest");
                                    if ui.button(format!("Open {manifest_name}")).clicked() {
                                        action = Some(CratesAction::OpenManifestInEditor(
                                            k.manifest_path.clone(),
                                        ));
                                    }
                                    if ui.button("Open in IDE").clicked() {
                                        action = Some(CratesAction::OpenManifestInDefaultIde(
                                            k.manifest_path.clone(),
                                        ));
                                    }
                                }
                                if ui.button("Show on Graph").clicked() {
                                    action = Some(CratesAction::JumpToCrateOnGraph(k.name.clone()));
                                }
                                if ui
                                    .button(
                                        RichText::new("Go 1 Layer Deep →")
                                            .color(palette.accent),
                                    )
                                    .on_hover_text(
                                        "Isolate this crate on the Architecture Graph and show only its 1-layer connections",
                                    )
                                    .clicked()
                                {
                                    action =
                                        Some(CratesAction::ExploreCrateOneLayer(k.name.clone()));
                                }
                            });
                        } else if let Some((_, feats)) = dep_meta.get(k.name.as_str())
                            && !feats.is_empty()
                        {
                            ui.add_space(8.0);
                            ui.label(RichText::new("Enabled Features").strong());
                            ui.horizontal_wrapped(|ui| {
                                for feat in feats {
                                    Frame::new()
                                        .fill(palette.elevated_bg)
                                        .stroke(Stroke::new(1.0_f32, palette.border))
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(egui::Margin::symmetric(6, 2))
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

                        ui.add_space(10.0);
                        ui.separator();
                        ui.label(
                            RichText::new(format!("Direct Dependencies ({})", k.dependencies.len()))
                                .strong(),
                        );
                        for d in &k.dependencies {
                            if !state.show_dev && d.kind != DepKind::Normal {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(&d.name)
                                                .monospace()
                                                .strong()
                                                .color(palette.text_primary),
                                        )
                                        .sense(Sense::click()),
                                    )
                                    .clicked()
                                {
                                    state.selected_crate = Some(d.name.clone());
                                }
                                ui.label(
                                    RichText::new(&d.req)
                                        .small()
                                        .monospace()
                                        .color(palette.text_muted),
                                );
                            });
                            if !d.features.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.add_space(10.0);
                                    for feat in d.features.iter().take(4) {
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
                        }

                        ui.add_space(10.0);
                        ui.separator();
                        let used_by: Vec<&str> = graph
                            .crates
                            .iter()
                            .filter(|c| c.dependencies.iter().any(|d| d.name == k.name))
                            .map(|c| c.name.as_str())
                            .collect();
                        ui.label(RichText::new(format!("Used By ({})", used_by.len())).strong());
                        if used_by.is_empty() {
                            ui.label(
                                RichText::new("Top-level workspace crate")
                                    .small()
                                    .color(palette.text_muted),
                            );
                        } else {
                            for u in used_by {
                                if ui
                                    .link(RichText::new(format!("• {u}")).monospace())
                                    .clicked()
                                {
                                    state.selected_crate = Some(u.to_owned());
                                }
                            }
                        }
                    }
                });
        });
    });

    // Floating Left/Right-Click Crate Options Menu
    if let Some(menu) = state.context_menu.clone()
        && let Some(k) = graph.crates.iter().find(|c| c.name == menu.crate_name)
    {
        let mut close_menu = false;
        egui::Area::new(egui::Id::new("crate_context_menu"))
            .fixed_pos(menu.screen_pos)
            .constrain_to(ui.ctx().screen_rect())
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(palette.elevated_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border_strong))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.set_min_width(230.0);
                        ui.label(
                            RichText::new(format!("{}  v{}", k.name, k.version))
                                .strong()
                                .monospace()
                                .color(if k.is_workspace_member {
                                    palette.entry_color
                                } else {
                                    palette.crate_color
                                }),
                        );
                        ui.separator();

                        if k.is_workspace_member {
                            let manifest_name = k
                                .manifest_path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("Manifest");
                            let is_cargo_manifest =
                                manifest_name.eq_ignore_ascii_case("Cargo.toml");

                            if k.manifest_path.exists() {
                                ui.menu_button(
                                    RichText::new(format!("Open {manifest_name} With  ▶"))
                                        .strong()
                                        .color(palette.accent),
                                    |ui| {
                                        ui.set_min_width(200.0);
                                        if settings.external_ides.is_empty() {
                                            ui.label("No external IDEs detected");
                                        } else {
                                            for ide in &settings.external_ides {
                                                let lbl = if ide.is_default {
                                                    format!("{}  (Default)", ide.name)
                                                } else {
                                                    ide.name.clone()
                                                };
                                                if ui.button(lbl).clicked() {
                                                    action =
                                                        Some(CratesAction::OpenManifestInIde {
                                                            ide_id: ide.id.clone(),
                                                            path: k.manifest_path.clone(),
                                                        });
                                                    close_menu = true;
                                                    ui.close_menu();
                                                }
                                            }
                                        }
                                        ui.separator();
                                        if ui.button("Configure / Add IDE...").clicked() {
                                            action = Some(CratesAction::ConfigureIdes);
                                            close_menu = true;
                                            ui.close_menu();
                                        }
                                    },
                                );
                                if ui
                                    .button(format!("Open {manifest_name} in Built-in Editor"))
                                    .clicked()
                                {
                                    action = Some(CratesAction::OpenManifestInEditor(
                                        k.manifest_path.clone(),
                                    ));
                                    close_menu = true;
                                }
                                if ui
                                    .button(format!("View {manifest_name} Git History"))
                                    .clicked()
                                {
                                    action = Some(CratesAction::ViewManifestGitHistory(
                                        k.manifest_path.clone(),
                                    ));
                                    close_menu = true;
                                }
                                ui.separator();
                            }

                            if ui
                                .button(
                                    RichText::new("Go 1 Layer Deep (Incremental) →")
                                        .strong()
                                        .color(palette.accent),
                                )
                                .clicked()
                            {
                                action = Some(CratesAction::ExploreCrateOneLayer(k.name.clone()));
                                close_menu = true;
                            }
                            if ui.button("Focus Package on Architecture Graph").clicked() {
                                action = Some(CratesAction::JumpToCrateOnGraph(k.name.clone()));
                                close_menu = true;
                            }
                            if graph.has_rust_cargo && is_cargo_manifest {
                                ui.separator();
                                if ui.button(format!("▶ cargo check -p {}", k.name)).clicked() {
                                    action = Some(CratesAction::RunCargoForCrate {
                                        kind: CargoRunKind::Check,
                                        crate_name: k.name.clone(),
                                    });
                                    close_menu = true;
                                }
                                if ui.button(format!("▶ cargo clippy -p {}", k.name)).clicked() {
                                    action = Some(CratesAction::RunCargoForCrate {
                                        kind: CargoRunKind::Clippy,
                                        crate_name: k.name.clone(),
                                    });
                                    close_menu = true;
                                }
                                if ui.button(format!("▶ cargo test -p {}", k.name)).clicked() {
                                    action = Some(CratesAction::RunCargoForCrate {
                                        kind: CargoRunKind::Test,
                                        crate_name: k.name.clone(),
                                    });
                                    close_menu = true;
                                }
                            }
                            ui.separator();
                            if ui.button("Copy Package Name & Version").clicked() {
                                action = Some(CratesAction::CopyText(format!(
                                    "{} = \"{}\"",
                                    k.name, k.version
                                )));
                                close_menu = true;
                            }
                            if k.root_dir.exists()
                                && ui.button("Reveal Package Folder in Explorer").clicked()
                            {
                                action = Some(CratesAction::RevealCrateFolder(k.root_dir.clone()));
                                close_menu = true;
                            }
                        } else {
                            // External dependency tools — route registry links by parent manifest ecosystem
                            let parent_manifest = graph
                                .crates
                                .iter()
                                .filter(|c| c.is_workspace_member)
                                .find(|c| c.dependencies.iter().any(|d| d.name == k.name))
                                .and_then(|c| c.manifest_path.file_name())
                                .and_then(|n| n.to_str())
                                .map(|s| s.to_ascii_lowercase());

                            match parent_manifest.as_deref() {
                                Some("package.json") => {
                                    if ui
                                        .button(
                                            RichText::new("Open on npmjs.com  ↗")
                                                .strong()
                                                .color(palette.accent),
                                        )
                                        .clicked()
                                    {
                                        action = Some(CratesAction::OpenUrl(format!(
                                            "https://www.npmjs.com/package/{}",
                                            k.name
                                        )));
                                        close_menu = true;
                                    }
                                    ui.separator();
                                    if ui.button("Copy package.json Dependency Line").clicked() {
                                        action = Some(CratesAction::CopyText(format!(
                                            "\"{}\": \"{}\"",
                                            k.name, k.version
                                        )));
                                        close_menu = true;
                                    }
                                }
                                Some("go.mod") => {
                                    if ui
                                        .button(
                                            RichText::new("Open on pkg.go.dev  ↗")
                                                .strong()
                                                .color(palette.accent),
                                        )
                                        .clicked()
                                    {
                                        action = Some(CratesAction::OpenUrl(format!(
                                            "https://pkg.go.dev/{}",
                                            k.name
                                        )));
                                        close_menu = true;
                                    }
                                    ui.separator();
                                    if ui.button("Copy go.mod Require Line").clicked() {
                                        action = Some(CratesAction::CopyText(format!(
                                            "require {} {}",
                                            k.name, k.version
                                        )));
                                        close_menu = true;
                                    }
                                }
                                Some("pyproject.toml") => {
                                    if ui
                                        .button(
                                            RichText::new("Open on PyPI  ↗")
                                                .strong()
                                                .color(palette.accent),
                                        )
                                        .clicked()
                                    {
                                        action = Some(CratesAction::OpenUrl(format!(
                                            "https://pypi.org/project/{}/",
                                            k.name
                                        )));
                                        close_menu = true;
                                    }
                                    ui.separator();
                                    if ui.button("Copy Dependency Spec").clicked() {
                                        action = Some(CratesAction::CopyText(format!(
                                            "{}=={}",
                                            k.name, k.version
                                        )));
                                        close_menu = true;
                                    }
                                }
                                _ => {
                                    if ui
                                        .button(
                                            RichText::new("Open on crates.io  ↗")
                                                .strong()
                                                .color(palette.accent),
                                        )
                                        .clicked()
                                    {
                                        action = Some(CratesAction::OpenUrl(format!(
                                            "https://crates.io/crates/{}",
                                            k.name
                                        )));
                                        close_menu = true;
                                    }
                                    if ui.button("Open Docs on docs.rs  ↗").clicked() {
                                        action = Some(CratesAction::OpenUrl(format!(
                                            "https://docs.rs/{}",
                                            k.name
                                        )));
                                        close_menu = true;
                                    }
                                    ui.separator();
                                    if ui.button("Copy Cargo.toml Dependency Line").clicked() {
                                        let clean_ver = k.version.trim_start_matches('^');
                                        action = Some(CratesAction::CopyText(format!(
                                            "{} = \"{}\"",
                                            k.name, clean_ver
                                        )));
                                        close_menu = true;
                                    }
                                }
                            }
                            if ui.button("Copy Package Name").clicked() {
                                action = Some(CratesAction::CopyText(k.name.clone()));
                                close_menu = true;
                            }
                        }
                    });
            });

        if close_menu || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            state.context_menu = None;
        }
    }

    action
}
