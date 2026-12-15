use std::collections::{BTreeMap, HashMap, HashSet};
use std::f32::consts::TAU;
use std::path::PathBuf;

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::config::AppSettings;
use crate::git::{FileDiffStats, GitFileStatus};
use crate::graph::{EdgeKind, NodeKind, ProjectGraph};
use crate::parser::SymbolKind;
use crate::theme::ThemePalette;
use crate::ui::graph_canvas::{CanvasAction, CanvasCamera, PrBlastState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GraphViewMode {
    #[default]
    Architecture,
    Containers,
    ExecutionStory,
    Swimlanes,
    Treemap,
    DataModel,
    ModMindMap,
    RadialChord,
    Traits,
    // Additional graph flow views
    SankeyFlow,
    PrDiffImpact,
    ErrorFlow,
    AsyncTopology,
    // Non-graph & analytics views
    DepMatrix,
    Sunburst,
    FlameIcicle,
    CodeCity,
    HotspotQuadrant,
    HealthLedger,
    ApiSurface,
    Dossier,
}

impl GraphViewMode {
    pub fn graph_modes() -> &'static [Self] {
        &[
            Self::Architecture,
            Self::Containers,
            Self::ExecutionStory,
            Self::Swimlanes,
            Self::DataModel,
            Self::ModMindMap,
            Self::RadialChord,
            Self::Traits,
            Self::SankeyFlow,
            Self::PrDiffImpact,
            Self::ErrorFlow,
            Self::AsyncTopology,
        ]
    }

    pub fn non_graph_modes() -> &'static [Self] {
        &[
            Self::Treemap,
            Self::DepMatrix,
            Self::Sunburst,
            Self::FlameIcicle,
            Self::CodeCity,
            Self::HotspotQuadrant,
            Self::HealthLedger,
            Self::ApiSurface,
            Self::Dossier,
        ]
    }

    pub fn is_widget_view(self) -> bool {
        matches!(self, Self::HealthLedger | Self::ApiSurface | Self::Dossier)
    }

    pub fn uses_zoom_controls(self) -> bool {
        !matches!(
            self,
            Self::Treemap
                | Self::RadialChord
                | Self::Sunburst
                | Self::FlameIcicle
                | Self::HotspotQuadrant
                | Self::HealthLedger
                | Self::ApiSurface
                | Self::Dossier
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Architecture => "Architecture",
            Self::Containers => "Containers",
            Self::ExecutionStory => "Call Story",
            Self::Swimlanes => "Swimlanes",
            Self::Treemap => "Treemap",
            Self::DataModel => "Data Model",
            Self::ModMindMap => "Mod Tree",
            Self::RadialChord => "Radial",
            Self::Traits => "Traits",
            Self::SankeyFlow => "Sankey Flow",
            Self::PrDiffImpact => "PR Diff Impact",
            Self::ErrorFlow => "Error Flow",
            Self::AsyncTopology => "Async / Concur.",
            Self::DepMatrix => "Dep Matrix",
            Self::Sunburst => "Sunburst",
            Self::FlameIcicle => "Flame / Icicle",
            Self::CodeCity => "Code City 2.5D",
            Self::HotspotQuadrant => "Hotspot Plot",
            Self::HealthLedger => "Health Ledger",
            Self::ApiSurface => "API Surface",
            Self::Dossier => "Dossier Brief",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TreemapColorBy {
    #[default]
    Complexity,
    Unsafe,
    GitStatus,
    Crate,
}

impl TreemapColorBy {
    pub fn label(self) -> &'static str {
        match self {
            Self::Complexity => "Complexity",
            Self::Unsafe => "Unsafe",
            Self::GitStatus => "Git Diff",
            Self::Crate => "Crate",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AltViewsState {
    pub expanded_crates: HashSet<String>,
    pub treemap_color_by: TreemapColorBy,
    pub treemap_drill_crate: Option<String>,
    pub treemap_cache_key: (u32, u32, usize, Option<String>),
    pub treemap_cached_tiles: Vec<(usize, Rect)>,
    pub story_root_node: Option<usize>,
    pub data_model_crate_filter: Option<String>,
    pub radial_hovered: Option<usize>,
    // Analytics & non-graph view states
    pub sunburst_drill_crate: Option<String>,
    pub icicle_drill_crate: Option<String>,
    pub dsm_by_folder: bool,
    pub ledger_sort_col: usize,
    pub ledger_sort_desc: bool,
    pub ledger_filter: String,
    pub api_filter: String,
    pub api_crate_filter: Option<String>,
}

impl Default for AltViewsState {
    fn default() -> Self {
        Self {
            expanded_crates: HashSet::new(),
            treemap_color_by: TreemapColorBy::default(),
            treemap_drill_crate: None,
            treemap_cache_key: (0, 0, 0, None),
            treemap_cached_tiles: Vec::new(),
            story_root_node: None,
            data_model_crate_filter: None,
            radial_hovered: None,
            sunburst_drill_crate: None,
            icicle_drill_crate: None,
            dsm_by_folder: false,
            ledger_sort_col: 2, // default sort by Complexity descending
            ledger_sort_desc: true,
            ledger_filter: String::new(),
            api_filter: String::new(),
            api_crate_filter: None,
        }
    }
}

/// Dispatches rendering for the 7 new human-readable visualization modes inside `rect`.
#[allow(clippy::too_many_arguments)]
pub fn show_alt_graph_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    mode: GraphViewMode,
    graph: &ProjectGraph,
    camera: &mut CanvasCamera,
    selected_node: &mut Option<usize>,
    state: &mut AltViewsState,
    pr_blast: &PrBlastState,
    git_heatmap: &HashMap<String, FileDiffStats>,
    _settings: &AppSettings,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    match mode {
        GraphViewMode::Containers => show_containers_view(
            ui,
            rect,
            response,
            graph,
            camera,
            selected_node,
            state,
            palette,
        ),
        GraphViewMode::ExecutionStory => show_execution_story_view(
            ui,
            rect,
            response,
            graph,
            camera,
            selected_node,
            state,
            palette,
        ),
        GraphViewMode::Swimlanes => show_swimlanes_view(
            ui,
            rect,
            response,
            graph,
            camera,
            selected_node,
            palette,
        ),
        GraphViewMode::Treemap => show_treemap_view(
            ui,
            rect,
            response,
            graph,
            selected_node,
            state,
            pr_blast,
            git_heatmap,
            palette,
        ),
        GraphViewMode::DataModel => show_data_model_view(
            ui,
            rect,
            response,
            graph,
            camera,
            selected_node,
            state,
            palette,
        ),
        GraphViewMode::ModMindMap => show_mod_mindmap_view(
            ui,
            rect,
            response,
            graph,
            camera,
            selected_node,
            palette,
        ),
        GraphViewMode::RadialChord => show_radial_chord_view(
            ui,
            rect,
            response,
            graph,
            selected_node,
            state,
            palette,
        ),
        GraphViewMode::SankeyFlow
        | GraphViewMode::PrDiffImpact
        | GraphViewMode::ErrorFlow
        | GraphViewMode::AsyncTopology
        | GraphViewMode::DepMatrix
        | GraphViewMode::Sunburst
        | GraphViewMode::FlameIcicle
        | GraphViewMode::CodeCity
        | GraphViewMode::HotspotQuadrant => crate::ui::analytics_views::show_canvas_analytics_view(
            ui,
            rect,
            response,
            mode,
            graph,
            camera,
            selected_node,
            state,
            pr_blast,
            git_heatmap,
            palette,
        ),
        GraphViewMode::Architecture
        | GraphViewMode::Traits
        | GraphViewMode::HealthLedger
        | GraphViewMode::ApiSurface
        | GraphViewMode::Dossier => None,
    }
}

// ---------------------------------------------------------------------------
// 1. Collapsible Crate & Folder Containers (C4 Semantic Zoom)
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn show_containers_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    camera: &mut CanvasCamera,
    selected_node: &mut Option<usize>,
    state: &mut AltViewsState,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    if response.dragged() {
        camera.pan += response.drag_delta();
    }
    let painter = ui.painter_at(rect);
    let hover_pos = ui.input(|i| i.pointer.hover_pos());
    let click_pos = if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };
    let dbl_click_pos = if response.double_clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };

    // Group nodes by crate
    let mut by_crate: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for n in &graph.nodes {
        by_crate.entry(n.crate_name.clone()).or_default().push(n.id);
    }

    let crate_names: Vec<String> = by_crate.keys().cloned().collect();
    if crate_names.is_empty() {
        return None;
    }

    // Inter-crate edges derived from file edges + manifest dependencies (preserving FFI & Symlink kinds)
    let mut crate_edges: HashMap<(String, String), EdgeKind> = HashMap::new();
    for e in &graph.edges {
        if let (Some(a), Some(b)) = (graph.node_by_id(e.from), graph.node_by_id(e.to))
            && a.crate_name != b.crate_name
        {
            let key = (a.crate_name.clone(), b.crate_name.clone());
            crate_edges
                .entry(key)
                .and_modify(|prev| {
                    if e.kind == EdgeKind::Symlink
                        || (e.kind == EdgeKind::FfiBinding && *prev != EdgeKind::Symlink)
                    {
                        *prev = e.kind;
                    }
                })
                .or_insert(e.kind);
        }
    }
    for k in graph.crates.iter().filter(|c| c.is_workspace_member) {
        for d in &k.dependencies {
            if by_crate.contains_key(&d.name) && k.name != d.name {
                crate_edges
                    .entry((k.name.clone(), d.name.clone()))
                    .or_insert(EdgeKind::Import);
            }
        }
    }

    let cols = ((crate_names.len() as f32).sqrt().ceil() as usize).clamp(1, 4);
    let box_w = 270.0f32;
    let gap_x = 90.0f32;
    let gap_y = 70.0f32;

    // Precompute crate card rects in world space
    let mut crate_rects: HashMap<String, Rect> = HashMap::new();
    let mut row_y = 90.0f32;
    for chunk in crate_names.chunks(cols) {
        let mut max_h = 110.0f32;
        for (c_idx, cname) in chunk.iter().enumerate() {
            let ids = &by_crate[cname];
            let expanded = state.expanded_crates.contains(cname);
            let h = if expanded {
                92.0 + (ids.len().min(14) as f32) * 24.0 + 16.0
            } else {
                104.0
            };
            max_h = max_h.max(h);
            let wx = 40.0 + c_idx as f32 * (box_w + gap_x);
            let s_min = camera.world_to_screen(rect, Pos2::new(wx, row_y));
            crate_rects.insert(
                cname.clone(),
                Rect::from_min_size(s_min, Vec2::new(box_w * camera.zoom, h * camera.zoom)),
            );
        }
        row_y += max_h + gap_y;
    }

    // Draw inter-crate curved arrows (adaptive opacity on 100+ crate mega-repos)
    let hovered_crate = hover_pos.and_then(|hp| {
        crate_rects
            .iter()
            .find(|(_, r)| r.contains(hp))
            .map(|(name, _)| name.as_str())
    });
    let dense_crates = crate_edges.len() > 40;
    for ((from_c, to_c), edge_kind) in &crate_edges {
        let (Some(&r1), Some(&r2)) = (crate_rects.get(from_c), crate_rects.get(to_c)) else {
            continue;
        };
        if !rect.intersects(r1.union(r2)) {
            continue;
        }
        let touches_hov = hovered_crate.is_some_and(|h| h == from_c || h == to_c);
        let alpha = if touches_hov {
            225
        } else if matches!(edge_kind, EdgeKind::Symlink | EdgeKind::FfiBinding) {
            210
        } else if dense_crates {
            34
        } else {
            150
        };
        let base_col = match edge_kind {
            EdgeKind::Symlink => palette.symlink_color,
            EdgeKind::FfiBinding => palette.var_color,
            _ if touches_hov => palette.accent,
            _ => palette.crate_color,
        };
        let p1 = r1.center();
        let p2 = r2.center();
        let mid = Pos2::new((p1.x + p2.x) * 0.5, (p1.y + p2.y) * 0.5 - 32.0 * camera.zoom);
        let pts: Vec<Pos2> = (0..=14)
            .map(|i| {
                let t = i as f32 / 14.0;
                let mt = 1.0 - t;
                Pos2::new(
                    mt * mt * p1.x + 2.0 * mt * t * mid.x + t * t * p2.x,
                    mt * mt * p1.y + 2.0 * mt * t * mid.y + t * t * p2.y,
                )
            })
            .collect();
        painter.add(egui::Shape::line(
            pts,
            Stroke::new(
                (if touches_hov { 2.4 } else { 1.6 } * camera.zoom).clamp(1.0, 3.0),
                Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), alpha),
            ),
        ));
    }

    let mut action = None;
    let mut hovering_interactive = false;

    for cname in &crate_names {
        let Some(&crect) = crate_rects.get(cname) else {
            continue;
        };
        if !rect.intersects(crect) {
            continue;
        }
        let ids = &by_crate[cname];
        let total_loc: usize = ids
            .iter()
            .filter_map(|&id| graph.node_by_id(id))
            .map(|n| n.loc)
            .sum();
        let expanded = state.expanded_crates.contains(cname);
        let header_h = (40.0 * camera.zoom).min(crect.height());
        let header_rect = Rect::from_min_size(crect.min, Vec2::new(crect.width(), header_h));

        let is_hov = hover_pos.is_some_and(|p| crect.contains(p));
        if is_hov {
            hovering_interactive = true;
        }

        let corner = CornerRadius::same((10.0 * camera.zoom).clamp(3.0, 12.0) as u8);
        painter.rect_filled(
            crect.translate(Vec2::new(0.0, 3.0 * camera.zoom)),
            corner,
            Color32::from_rgba_unmultiplied(0, 0, 0, if palette.is_dark { 65 } else { 20 }),
        );
        painter.rect_filled(crect, corner, palette.card_bg);
        painter.rect_filled(
            header_rect,
            CornerRadius {
                nw: corner.nw,
                ne: corner.ne,
                sw: 0,
                se: 0,
            },
            palette.card_header_bg,
        );
        painter.rect_stroke(
            crect,
            corner,
            Stroke::new(
                if expanded || is_hov { 2.0_f32 } else { 1.3_f32 },
                if expanded {
                    palette.accent
                } else {
                    palette.entry_color
                },
            ),
            StrokeKind::Inside,
        );

        let cp = painter.with_clip_rect(crect.intersect(rect));
        // Small "1 Layer →" action pill in top-right of crate header for incremental exploration
        let pill_w = (70.0 * camera.zoom).clamp(44.0, 96.0);
        let pill_h = (20.0 * camera.zoom).clamp(14.0, 26.0);
        let pill_rect = Rect::from_min_size(
            Pos2::new(
                header_rect.max.x - pill_w - 8.0 * camera.zoom,
                header_rect.center().y - pill_h * 0.5,
            ),
            Vec2::new(pill_w, pill_h),
        );
        let title_clip = Rect::from_min_max(
            header_rect.min,
            Pos2::new((pill_rect.min.x - 4.0).max(header_rect.min.x), header_rect.max.y),
        )
        .intersect(rect);
        let toggle_glyph = if expanded { "▼" } else { "▶" };
        painter.with_clip_rect(title_clip).text(
            Pos2::new(crect.min.x + 12.0 * camera.zoom, header_rect.center().y),
            Align2::LEFT_CENTER,
            format!("{toggle_glyph}  {cname}"),
            FontId::new((14.0 * camera.zoom).clamp(8.0, 20.0), FontFamily::Monospace),
            palette.text_primary,
        );
        cp.text(
            Pos2::new(
                crect.min.x + 12.0 * camera.zoom,
                header_rect.max.y + 18.0 * camera.zoom,
            ),
            Align2::LEFT_CENTER,
            format!("{} files  •  {} LOC", ids.len(), total_loc),
            FontId::new((11.0 * camera.zoom).clamp(7.0, 16.0), FontFamily::Monospace),
            palette.text_secondary,
        );

        let pill_hov = hover_pos.is_some_and(|p| pill_rect.contains(p));
        cp.rect_filled(
            pill_rect,
            CornerRadius::same(4),
            if pill_hov {
                palette.accent
            } else {
                palette.accent_soft
            },
        );
        cp.rect_stroke(
            pill_rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, palette.accent),
            StrokeKind::Inside,
        );
        cp.text(
            pill_rect.center(),
            Align2::CENTER_CENTER,
            "1 Layer →",
            FontId::new((10.0 * camera.zoom).clamp(7.0, 14.0), FontFamily::Proportional),
            if pill_hov {
                palette.on_accent()
            } else {
                palette.accent
            },
        );

        // Click "1 Layer →" pill to isolate crate incrementally; otherwise click header/card to expand/collapse
        if let Some(pos) = click_pos {
            if pill_rect.contains(pos) {
                action = Some(CanvasAction::IncrementalExploreCrate(cname.clone()));
            } else {
                let toggle_area = if expanded { header_rect } else { crect };
                if toggle_area.contains(pos) {
                    if expanded {
                        state.expanded_crates.remove(cname);
                    } else {
                        state.expanded_crates.insert(cname.clone());
                    }
                }
            }
        }

        if expanded {
            let mut fy = header_rect.max.y + 38.0 * camera.zoom;
            let row_h = 22.0 * camera.zoom;
            for &nid in ids.iter().take(14) {
                let Some(n) = graph.node_by_id(nid) else {
                    continue;
                };
                let frect = Rect::from_min_size(
                    Pos2::new(crect.min.x + 10.0 * camera.zoom, fy),
                    Vec2::new((crect.width() - 20.0 * camera.zoom).max(20.0), row_h - 2.0),
                );
                let f_hov = hover_pos.is_some_and(|p| frect.contains(p));
                let f_sel = *selected_node == Some(nid);
                if f_hov || f_sel {
                    cp.rect_filled(frect, CornerRadius::same(4), palette.accent_soft);
                }
                let short = n.rel_path.rsplit('/').next().unwrap_or(&n.rel_path);
                cp.text(
                    Pos2::new(frect.min.x + 6.0 * camera.zoom, frect.center().y),
                    Align2::LEFT_CENTER,
                    format!("{}  ({} LOC)", short, n.loc),
                    FontId::new((11.0 * camera.zoom).clamp(7.0, 16.0), FontFamily::Monospace),
                    if n.kind == NodeKind::Entry {
                        palette.entry_color
                    } else {
                        palette.text_primary
                    },
                );
                if click_pos.is_some_and(|p| frect.contains(p)) {
                    *selected_node = Some(nid);
                    action = Some(CanvasAction::SelectNode(nid));
                }
                if dbl_click_pos.is_some_and(|p| frect.contains(p)) {
                    action = Some(CanvasAction::OpenInEditor {
                        path: n.file_path.clone(),
                        line: 1,
                    });
                }
                fy += row_h;
            }
            if ids.len() > 14 {
                cp.text(
                    Pos2::new(crect.min.x + 14.0 * camera.zoom, fy + 6.0 * camera.zoom),
                    Align2::LEFT_CENTER,
                    format!("+ {} more files...", ids.len() - 14),
                    FontId::new((10.5 * camera.zoom).clamp(7.0, 14.0), FontFamily::Monospace),
                    palette.text_muted,
                );
            }
        }
    }

    if hovering_interactive {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}

// ---------------------------------------------------------------------------
// 2. Execution Story / Call-Flow Tree ("Walkthrough from main()")
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn show_execution_story_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    camera: &mut CanvasCamera,
    selected_node: &mut Option<usize>,
    state: &mut AltViewsState,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    if response.dragged() {
        camera.pan += response.drag_delta();
    }
    let painter = ui.painter_at(rect);

    let root_id = state
        .story_root_node
        .filter(|&id| id < graph.nodes.len())
        .or_else(|| {
            graph
                .nodes
                .iter()
                .find(|n| n.rel_path.ends_with("main.rs"))
                .or_else(|| graph.nodes.iter().find(|n| n.kind == NodeKind::Entry))
                .map(|n| n.id)
        })
        .unwrap_or(0);

    // BFS up to 4 levels deep from entry point to build a clean human story
    let mut levels: Vec<Vec<(usize, Option<usize>)>> = vec![vec![(root_id, None)]];
    let mut seen: HashSet<usize> = HashSet::new();
    seen.insert(root_id);

    for _depth in 0..4 {
        let prev = levels.last().cloned().unwrap_or_default();
        let mut next_level = Vec::new();
        for (parent_id, _) in prev {
            for e in graph.outgoing_edges(parent_id) {
                if seen.insert(e.to) {
                    next_level.push((e.to, Some(parent_id)));
                    if next_level.len() >= 14 {
                        break;
                    }
                }
            }
            if next_level.len() >= 14 {
                break;
            }
        }
        if next_level.is_empty() {
            break;
        }
        levels.push(next_level);
    }

    let card_w = 230.0f32;
    let card_h = 62.0f32;
    let col_gap = 100.0f32;
    let row_gap = 20.0f32;

    let mut pos_map: HashMap<usize, Rect> = HashMap::new();
    for (col_idx, col) in levels.iter().enumerate() {
        let total_h = col.len() as f32 * (card_h + row_gap);
        let start_y = 320.0 - total_h * 0.5;
        let wx = 40.0 + col_idx as f32 * (card_w + col_gap);

        // Step header label
        let lbl_pos = camera.world_to_screen(rect, Pos2::new(wx, start_y - 26.0));
        let step_title = match col_idx {
            0 => "STEP 1: ENTRY",
            1 => "STEP 2: DIRECT MODULES",
            2 => "STEP 3: SUBSYSTEMS",
            3 => "STEP 4: CORE HELPERS",
            _ => "STEP 5: LEAVES",
        };
        painter.text(
            lbl_pos,
            Align2::LEFT_CENTER,
            step_title,
            FontId::new((11.0 * camera.zoom).clamp(7.0, 15.0), FontFamily::Proportional),
            palette.accent,
        );

        for (r_idx, &(nid, _)) in col.iter().enumerate() {
            let wy = start_y + r_idx as f32 * (card_h + row_gap);
            let s_min = camera.world_to_screen(rect, Pos2::new(wx, wy));
            pos_map.insert(
                nid,
                Rect::from_min_size(s_min, Vec2::new(card_w * camera.zoom, card_h * camera.zoom)),
            );
        }
    }

    // Draw clean flow edges
    for col in &levels {
        for &(nid, parent) in col {
            if let Some(pid) = parent
                && let (Some(&r1), Some(&r2)) = (pos_map.get(&pid), pos_map.get(&nid))
            {
                let p1 = Pos2::new(r1.max.x, r1.center().y);
                let p2 = Pos2::new(r2.min.x, r2.center().y);
                let cx = (p1.x + p2.x) * 0.5;
                let pts: Vec<Pos2> = (0..=14)
                    .map(|i| {
                        let t = i as f32 / 14.0;
                        let mt = 1.0 - t;
                        Pos2::new(
                            mt * mt * mt * p1.x
                                + 3.0 * mt * mt * t * cx
                                + 3.0 * mt * t * t * cx
                                + t * t * t * p2.x,
                            mt * mt * mt * p1.y
                                + 3.0 * mt * mt * t * p1.y
                                + 3.0 * mt * t * t * p2.y
                                + t * t * t * p2.y,
                        )
                    })
                    .collect();
                painter.add(egui::Shape::line(
                    pts,
                    Stroke::new((1.8 * camera.zoom).clamp(1.0, 2.8), palette.fn_color),
                ));
            }
        }
    }

    let hover_pos = ui.input(|i| i.pointer.hover_pos());
    let click_pos = if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };
    let dbl_click_pos = if response.double_clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };

    let mut action = None;
    let mut any_hov = false;
    let corner = CornerRadius::same((8.0 * camera.zoom).clamp(3.0, 10.0) as u8);

    for (nid, r) in &pos_map {
        if !rect.intersects(*r) {
            continue;
        }
        let Some(n) = graph.node_by_id(*nid) else {
            continue;
        };
        let is_hov = hover_pos.is_some_and(|p| r.contains(p));
        let is_sel = *selected_node == Some(*nid);
        if is_hov {
            any_hov = true;
        }
        let border = if *nid == root_id || is_sel || is_hov {
            palette.accent
        } else {
            palette.fn_color
        };
        painter.rect_filled(*r, corner, palette.card_bg);
        painter.rect_stroke(
            *r,
            corner,
            Stroke::new(if is_sel || is_hov { 2.0_f32 } else { 1.3_f32 }, border),
            StrokeKind::Inside,
        );
        let cp = painter.with_clip_rect(r.intersect(rect));
        let short = n.rel_path.rsplit('/').next().unwrap_or(&n.rel_path);
        cp.text(
            Pos2::new(r.min.x + 10.0 * camera.zoom, r.min.y + 20.0 * camera.zoom),
            Align2::LEFT_CENTER,
            short,
            FontId::new((13.0 * camera.zoom).clamp(7.5, 18.0), FontFamily::Monospace),
            palette.text_primary,
        );
        let first_fn = n
            .symbols
            .iter()
            .find(|s| s.kind == SymbolKind::Function)
            .map(|s| format!("fn {}()", s.name))
            .unwrap_or_else(|| format!("{} symbols", n.symbols.len()));
        cp.text(
            Pos2::new(r.min.x + 10.0 * camera.zoom, r.min.y + 42.0 * camera.zoom),
            Align2::LEFT_CENTER,
            first_fn,
            FontId::new((10.5 * camera.zoom).clamp(6.5, 15.0), FontFamily::Monospace),
            palette.text_muted,
        );

        if click_pos.is_some_and(|p| r.contains(p)) {
            *selected_node = Some(*nid);
            action = Some(CanvasAction::SelectNode(*nid));
        }
        if dbl_click_pos.is_some_and(|p| r.contains(p)) {
            state.story_root_node = Some(*nid);
        }
    }

    if any_hov {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}

// ---------------------------------------------------------------------------
// 3. Architecture Swimlanes (Layered Whiteboard View)
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn show_swimlanes_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    camera: &mut CanvasCamera,
    selected_node: &mut Option<usize>,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    if response.dragged() {
        camera.pan += response.drag_delta();
    }
    let painter = ui.painter_at(rect);

    let lane_defs = [
        ("ENTRY POINTS", palette.entry_color),
        ("UI / PRESENTATION", palette.trait_color),
        ("CORE / ENGINE", palette.crate_color),
        ("DATA / PARSER / IO", palette.fn_color),
        ("UTILITIES & OTHER", palette.text_muted),
    ];

    let mut lanes: [Vec<usize>; 5] = Default::default();
    for n in &graph.nodes {
        let p = n.rel_path.to_lowercase();
        let lane = if n.kind == NodeKind::Entry {
            0
        } else if p.contains("/ui/")
            || p.contains("ui.")
            || p.contains("panel")
            || p.contains("dialog")
            || p.contains("canvas")
            || p.contains("theme")
            || p.contains("view")
        {
            1
        } else if p.contains("parser")
            || p.contains("io")
            || p.contains("git")
            || p.contains("config")
            || p.contains("export")
            || p.contains("storage")
            || p.contains("model")
        {
            3
        } else if p.contains("util") || p.contains("helper") || p.contains("test") {
            4
        } else {
            2
        };
        lanes[lane].push(n.id);
    }

    let lane_w = 240.0f32;
    let lane_gap = 28.0f32;
    let card_h = 46.0f32;
    let hover_pos = ui.input(|i| i.pointer.hover_pos());
    let click_pos = if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };
    let dbl_click_pos = if response.double_clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };

    let mut action = None;
    let mut any_hov = false;

    for (l_idx, (title, color)) in lane_defs.iter().enumerate() {
        let items = &lanes[l_idx];
        let wx = 28.0 + l_idx as f32 * (lane_w + lane_gap);
        let wy = 70.0;
        let lane_h = 56.0 + (items.len().min(18) as f32) * (card_h + 10.0) + 28.0;
        let s_min = camera.world_to_screen(rect, Pos2::new(wx, wy));
        let lrect = Rect::from_min_size(s_min, Vec2::new(lane_w * camera.zoom, lane_h * camera.zoom));
        if !rect.intersects(lrect) {
            continue;
        }

        let corner = CornerRadius::same((10.0 * camera.zoom).clamp(3.0, 12.0) as u8);
        painter.rect_filled(lrect, corner, palette.panel_bg);
        painter.rect_stroke(lrect, corner, Stroke::new(1.2_f32, *color), StrokeKind::Inside);

        let lp = painter.with_clip_rect(lrect.intersect(rect));
        lp.text(
            Pos2::new(lrect.min.x + 12.0 * camera.zoom, lrect.min.y + 22.0 * camera.zoom),
            Align2::LEFT_CENTER,
            format!("{title} ({})", items.len()),
            FontId::new((11.0 * camera.zoom).clamp(7.0, 15.0), FontFamily::Proportional),
            *color,
        );

        for (i, &nid) in items.iter().take(18).enumerate() {
            let Some(n) = graph.node_by_id(nid) else {
                continue;
            };
            let cy = wy + 44.0 + i as f32 * (card_h + 10.0);
            let cmin = camera.world_to_screen(rect, Pos2::new(wx + 10.0, cy));
            let crect = Rect::from_min_size(
                cmin,
                Vec2::new((lane_w - 20.0) * camera.zoom, card_h * camera.zoom),
            );
            let is_hov = hover_pos.is_some_and(|p| crect.contains(p));
            let is_sel = *selected_node == Some(nid);
            if is_hov {
                any_hov = true;
            }
            lp.rect_filled(
                crect,
                CornerRadius::same((6.0 * camera.zoom).clamp(2.0, 8.0) as u8),
                if is_sel || is_hov {
                    palette.accent_soft
                } else {
                    palette.card_bg
                },
            );
            lp.rect_stroke(
                crect,
                CornerRadius::same((6.0 * camera.zoom).clamp(2.0, 8.0) as u8),
                Stroke::new(
                    if is_sel || is_hov { 1.6_f32 } else { 1.0_f32 },
                    if is_sel || is_hov {
                        palette.accent
                    } else {
                        palette.border
                    },
                ),
                StrokeKind::Inside,
            );
            let short = n.rel_path.rsplit('/').next().unwrap_or(&n.rel_path);
            let cp = lp.with_clip_rect(crect.intersect(rect));
            cp.text(
                Pos2::new(crect.min.x + 8.0 * camera.zoom, crect.min.y + 16.0 * camera.zoom),
                Align2::LEFT_CENTER,
                short,
                FontId::new((12.0 * camera.zoom).clamp(7.0, 16.0), FontFamily::Monospace),
                palette.text_primary,
            );
            cp.text(
                Pos2::new(crect.min.x + 8.0 * camera.zoom, crect.min.y + 33.0 * camera.zoom),
                Align2::LEFT_CENTER,
                format!("{} • {} LOC", n.crate_name, n.loc),
                FontId::new((9.5 * camera.zoom).clamp(6.0, 13.0), FontFamily::Monospace),
                palette.text_muted,
            );

            if click_pos.is_some_and(|p| crect.contains(p)) {
                *selected_node = Some(nid);
                action = Some(CanvasAction::SelectNode(nid));
            }
            if dbl_click_pos.is_some_and(|p| crect.contains(p)) {
                action = Some(CanvasAction::OpenInEditor {
                    path: n.file_path.clone(),
                    line: 1,
                });
            }
        }
    }

    if any_hov {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}

// ---------------------------------------------------------------------------
// 4. Codebase Treemap (Proportional Area = LOC, Color = Complexity/Unsafe/Git/Crate)
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn show_treemap_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    selected_node: &mut Option<usize>,
    state: &mut AltViewsState,
    _pr_blast: &PrBlastState,
    git_heatmap: &HashMap<String, FileDiffStats>,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    let painter = ui.painter_at(rect);
    let inner = rect.shrink(12.0);
    if inner.width() < 60.0 || inner.height() < 60.0 {
        return None;
    }

    let cache_key = (
        inner.width() as u32,
        inner.height() as u32,
        graph.nodes.len(),
        state.treemap_drill_crate.clone(),
    );
    if state.treemap_cache_key != cache_key || state.treemap_cached_tiles.is_empty() {
        let mut sorted_nodes: Vec<(usize, f32)> = graph
            .nodes
            .iter()
            .filter(|n| {
                state
                    .treemap_drill_crate
                    .as_deref()
                    .map(|c| n.crate_name == c)
                    .unwrap_or(true)
            })
            .map(|n| (n.id, (n.loc.max(10)) as f32))
            .collect();
        sorted_nodes.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        // Cap to top 280 largest files so mega-repos stay crisp, readable, and instant 60fps
        sorted_nodes.truncate(280);

        let mut tile_rects: Vec<(usize, Rect)> = Vec::with_capacity(sorted_nodes.len());
        layout_treemap_slice(&sorted_nodes, inner, true, &mut tile_rects);
        state.treemap_cached_tiles = tile_rects;
        state.treemap_cache_key = cache_key;
    }

    let tile_rects = &state.treemap_cached_tiles;

    let hover_pos = ui.input(|i| i.pointer.hover_pos());
    let click_pos = if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };
    let dbl_click_pos = if response.double_clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };

    let mut action = None;
    let mut hovered_tip: Option<String> = None;

    for &(nid, trect) in tile_rects {
        let Some(n) = graph.node_by_id(nid) else {
            continue;
        };
        let r = trect.shrink(1.5);
        if r.width() < 2.0 || r.height() < 2.0 {
            continue;
        }
        let is_hov = hover_pos.is_some_and(|p| r.contains(p));
        let is_sel = *selected_node == Some(nid);

        let base_col = match state.treemap_color_by {
            TreemapColorBy::Complexity => {
                if n.complexity >= 35 {
                    palette.error
                } else if n.complexity >= 18 {
                    palette.warning
                } else if n.complexity >= 8 {
                    palette.crate_color
                } else {
                    palette.fn_color
                }
            }
            TreemapColorBy::Unsafe => {
                if n.unsafe_count > 0 {
                    palette.error
                } else {
                    palette.elevated_bg
                }
            }
            TreemapColorBy::GitStatus => match git_heatmap.get(&n.rel_path).map(|d| d.status) {
                Some(GitFileStatus::Added) => palette.success,
                Some(GitFileStatus::Modified) => palette.warning,
                Some(GitFileStatus::Removed) => palette.error,
                _ => palette.elevated_bg,
            },
            TreemapColorBy::Crate => crate_color_hash(&n.crate_name, palette),
        };

        let fill = Color32::from_rgba_unmultiplied(
            base_col.r(),
            base_col.g(),
            base_col.b(),
            if is_hov || is_sel { 185 } else { 115 },
        );
        painter.rect_filled(r, CornerRadius::same(4), fill);
        painter.rect_stroke(
            r,
            CornerRadius::same(4),
            Stroke::new(
                if is_sel || is_hov { 2.0_f32 } else { 1.0_f32 },
                if is_sel || is_hov {
                    palette.accent
                } else {
                    palette.border
                },
            ),
            StrokeKind::Inside,
        );

        if r.width() > 54.0 && r.height() > 22.0 {
            let short = n.rel_path.rsplit('/').next().unwrap_or(&n.rel_path);
            let cp = painter.with_clip_rect(r);
            cp.text(
                Pos2::new(r.min.x + 6.0, r.min.y + 12.0),
                Align2::LEFT_CENTER,
                short,
                FontId::new(11.0, FontFamily::Monospace),
                palette.text_primary,
            );
            if r.height() > 38.0 {
                cp.text(
                    Pos2::new(r.min.x + 6.0, r.min.y + 27.0),
                    Align2::LEFT_CENTER,
                    format!("{} LOC • C:{}", n.loc, n.complexity),
                    FontId::new(9.5, FontFamily::Monospace),
                    palette.text_secondary,
                );
            }
        }

        if is_hov {
            hovered_tip = Some(format!(
                "{}\nCrate: {} • {} LOC • Complexity {} • {} unsafe",
                n.rel_path, n.crate_name, n.loc, n.complexity, n.unsafe_count
            ));
        }
        if click_pos.is_some_and(|p| r.contains(p)) {
            *selected_node = Some(nid);
            action = Some(CanvasAction::SelectNode(nid));
        }
        if dbl_click_pos.is_some_and(|p| r.contains(p)) {
            action = Some(CanvasAction::OpenInEditor {
                path: n.file_path.clone(),
                line: 1,
            });
        }
    }

    if let Some(tip) = hovered_tip {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        response.clone().on_hover_text(tip);
    }

    action
}

fn layout_treemap_slice(
    items: &[(usize, f32)],
    bounds: Rect,
    horizontal: bool,
    out: &mut Vec<(usize, Rect)>,
) {
    if items.is_empty() {
        return;
    }
    if items.len() == 1 {
        out.push((items[0].0, bounds));
        return;
    }
    let total: f32 = items.iter().map(|(_, w)| *w).sum::<f32>().max(1.0);
    let mut acc = 0.0f32;
    let mut split = 1usize;
    for (i, (_, w)) in items.iter().enumerate() {
        acc += *w;
        if acc >= total * 0.5 {
            split = (i + 1).min(items.len() - 1);
            break;
        }
    }
    let left_sum: f32 = items[..split].iter().map(|(_, w)| *w).sum();
    let ratio = (left_sum / total).clamp(0.05, 0.95);

    let (r1, r2) = if horizontal {
        let mid_x = bounds.min.x + bounds.width() * ratio;
        (
            Rect::from_min_max(bounds.min, Pos2::new(mid_x, bounds.max.y)),
            Rect::from_min_max(Pos2::new(mid_x, bounds.min.y), bounds.max),
        )
    } else {
        let mid_y = bounds.min.y + bounds.height() * ratio;
        (
            Rect::from_min_max(bounds.min, Pos2::new(bounds.max.x, mid_y)),
            Rect::from_min_max(Pos2::new(bounds.min.x, mid_y), bounds.max),
        )
    };

    layout_treemap_slice(&items[..split], r1, !horizontal, out);
    layout_treemap_slice(&items[split..], r2, !horizontal, out);
}

fn crate_color_hash(name: &str, palette: &ThemePalette) -> Color32 {
    let colors = [
        palette.entry_color,
        palette.crate_color,
        palette.fn_color,
        palette.struct_color,
        palette.trait_color,
        palette.warning,
    ];
    let sum: usize = name.bytes().map(|b| b as usize).sum();
    colors[sum % colors.len()]
}

// ---------------------------------------------------------------------------
// 5. Rust Data Model (Struct / Enum / Trait UML-style Grid)
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn show_data_model_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    camera: &mut CanvasCamera,
    selected_node: &mut Option<usize>,
    state: &mut AltViewsState,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    if response.dragged() {
        camera.pan += response.drag_delta();
    }
    let painter = ui.painter_at(rect);

    struct TypeCard {
        name: String,
        kind: SymbolKind,
        node_id: usize,
        file_path: PathBuf,
        rel_path: String,
        line: usize,
        impl_traits: Vec<String>,
    }

    let mut impl_map: HashMap<String, Vec<String>> = HashMap::new();
    for ti in &graph.trait_impls {
        impl_map
            .entry(ti.target_type.clone())
            .or_default()
            .push(ti.trait_name.clone());
    }

    let mut cards = Vec::new();
    for n in &graph.nodes {
        if let Some(ref cf) = state.data_model_crate_filter
            && &n.crate_name != cf
        {
            continue;
        }
        for sym in &n.symbols {
            if matches!(sym.kind, SymbolKind::Struct | SymbolKind::Enum | SymbolKind::Trait)
                && sym.is_pub
            {
                cards.push(TypeCard {
                    name: sym.name.clone(),
                    kind: sym.kind,
                    node_id: n.id,
                    file_path: n.file_path.clone(),
                    rel_path: n.rel_path.clone(),
                    line: sym.line,
                    impl_traits: impl_map.get(&sym.name).cloned().unwrap_or_default(),
                });
            }
        }
    }
    cards.truncate(120);

    let card_w = 225.0f32;
    let card_h = 84.0f32;
    let gap = 26.0f32;
    let cols = 5usize;

    let hover_pos = ui.input(|i| i.pointer.hover_pos());
    let click_pos = if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };
    let dbl_click_pos = if response.double_clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };

    let mut action = None;
    let mut any_hov = false;
    let corner = CornerRadius::same((8.0 * camera.zoom).clamp(3.0, 10.0) as u8);

    for (idx, tc) in cards.iter().enumerate() {
        let c = idx % cols;
        let r = idx / cols;
        let wx = 30.0 + c as f32 * (card_w + gap);
        let wy = 78.0 + r as f32 * (card_h + gap);
        let s_min = camera.world_to_screen(rect, Pos2::new(wx, wy));
        let crect = Rect::from_min_size(s_min, Vec2::new(card_w * camera.zoom, card_h * camera.zoom));
        if !rect.intersects(crect) {
            continue;
        }
        let is_hov = hover_pos.is_some_and(|p| crect.contains(p));
        if is_hov {
            any_hov = true;
        }
        let accent = match tc.kind {
            SymbolKind::Trait => palette.trait_color,
            SymbolKind::Enum => palette.warning,
            _ => palette.struct_color,
        };
        painter.rect_filled(crect, corner, palette.card_bg);
        painter.rect_stroke(
            crect,
            corner,
            Stroke::new(if is_hov { 2.0_f32 } else { 1.3_f32 }, if is_hov { palette.accent } else { accent }),
            StrokeKind::Inside,
        );

        let cp = painter.with_clip_rect(crect.intersect(rect));
        cp.text(
            Pos2::new(crect.min.x + 10.0 * camera.zoom, crect.min.y + 20.0 * camera.zoom),
            Align2::LEFT_CENTER,
            format!("[{}] {}", tc.kind.badge(), tc.name),
            FontId::new((12.5 * camera.zoom).clamp(7.0, 18.0), FontFamily::Monospace),
            palette.text_primary,
        );
        let short = tc.rel_path.rsplit('/').next().unwrap_or(&tc.rel_path);
        cp.text(
            Pos2::new(crect.min.x + 10.0 * camera.zoom, crect.min.y + 42.0 * camera.zoom),
            Align2::LEFT_CENTER,
            format!("{short} : {}", tc.line),
            FontId::new((10.0 * camera.zoom).clamp(6.5, 14.0), FontFamily::Monospace),
            palette.text_muted,
        );
        if !tc.impl_traits.is_empty() {
            cp.text(
                Pos2::new(crect.min.x + 10.0 * camera.zoom, crect.min.y + 64.0 * camera.zoom),
                Align2::LEFT_CENTER,
                format!("impl: {}", tc.impl_traits.join(", ")),
                FontId::new((10.0 * camera.zoom).clamp(6.5, 14.0), FontFamily::Monospace),
                palette.trait_color,
            );
        }

        if click_pos.is_some_and(|p| crect.contains(p)) {
            *selected_node = Some(tc.node_id);
            action = Some(CanvasAction::SelectNode(tc.node_id));
        }
        if dbl_click_pos.is_some_and(|p| crect.contains(p)) {
            action = Some(CanvasAction::OpenInEditor {
                path: tc.file_path.clone(),
                line: tc.line,
            });
        }
    }

    if any_hov {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}

// ---------------------------------------------------------------------------
// 6. Clean `mod` Mind-Map (Ownership Tree without `use` noise)
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn show_mod_mindmap_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    camera: &mut CanvasCamera,
    selected_node: &mut Option<usize>,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    if response.dragged() {
        camera.pan += response.drag_delta();
    }
    let painter = ui.painter_at(rect);

    // Pure `mod` declaration tree
    let mut children: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut has_parent: HashSet<usize> = HashSet::new();
    for e in &graph.edges {
        if e.kind == EdgeKind::ModuleDecl {
            children.entry(e.from).or_default().push(e.to);
            has_parent.insert(e.to);
        }
    }

    let roots: Vec<usize> = graph
        .nodes
        .iter()
        .filter(|n| n.kind == NodeKind::Entry || !has_parent.contains(&n.id))
        .map(|n| n.id)
        .take(18)
        .collect();

    let card_w = 210.0f32;
    let card_h = 38.0f32;
    let col_gap = 90.0f32;
    let row_gap = 12.0f32;

    let mut pos_map: HashMap<usize, Rect> = HashMap::new();
    let mut tree_edges: Vec<(usize, usize)> = Vec::new();
    let mut y_cursor = 80.0f32;
    let mut visited = HashSet::new();

    #[allow(clippy::too_many_arguments)]
    fn place_subtree(
        nid: usize,
        depth: usize,
        y_cursor: &mut f32,
        children: &HashMap<usize, Vec<usize>>,
        visited: &mut HashSet<usize>,
        pos_map: &mut HashMap<usize, Rect>,
        tree_edges: &mut Vec<(usize, usize)>,
        rect: Rect,
        camera: &CanvasCamera,
        card_w: f32,
        card_h: f32,
        col_gap: f32,
        row_gap: f32,
    ) {
        if !visited.insert(nid) || depth > 5 {
            return;
        }
        let wy = *y_cursor;
        *y_cursor += card_h + row_gap;
        let wx = 36.0 + depth as f32 * (card_w + col_gap);
        let s_min = camera.world_to_screen(rect, Pos2::new(wx, wy));
        pos_map.insert(
            nid,
            Rect::from_min_size(s_min, Vec2::new(card_w * camera.zoom, card_h * camera.zoom)),
        );
        if let Some(kids) = children.get(&nid) {
            for &k in kids.iter().take(16) {
                tree_edges.push((nid, k));
                place_subtree(
                    k,
                    depth + 1,
                    y_cursor,
                    children,
                    visited,
                    pos_map,
                    tree_edges,
                    rect,
                    camera,
                    card_w,
                    card_h,
                    col_gap,
                    row_gap,
                );
            }
        }
    }

    for r in roots {
        place_subtree(
            r,
            0,
            &mut y_cursor,
            &children,
            &mut visited,
            &mut pos_map,
            &mut tree_edges,
            rect,
            camera,
            card_w,
            card_h,
            col_gap,
            row_gap,
        );
        y_cursor += 18.0;
    }

    for (p, c) in &tree_edges {
        if let (Some(&r1), Some(&r2)) = (pos_map.get(p), pos_map.get(c)) {
            let p1 = Pos2::new(r1.max.x, r1.center().y);
            let p2 = Pos2::new(r2.min.x, r2.center().y);
            let mid_x = (p1.x + p2.x) * 0.5;
            painter.add(egui::Shape::line(
                vec![p1, Pos2::new(mid_x, p1.y), Pos2::new(mid_x, p2.y), p2],
                Stroke::new((1.6 * camera.zoom).clamp(1.0, 2.5), palette.accent),
            ));
        }
    }

    let hover_pos = ui.input(|i| i.pointer.hover_pos());
    let click_pos = if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };
    let dbl_click_pos = if response.double_clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };
    let mut action = None;
    let mut any_hov = false;
    let corner = CornerRadius::same((6.0 * camera.zoom).clamp(2.0, 8.0) as u8);

    for (nid, r) in &pos_map {
        if !rect.intersects(*r) {
            continue;
        }
        let Some(n) = graph.node_by_id(*nid) else {
            continue;
        };
        let is_hov = hover_pos.is_some_and(|p| r.contains(p));
        let is_sel = *selected_node == Some(*nid);
        if is_hov {
            any_hov = true;
        }
        painter.rect_filled(
            *r,
            corner,
            if is_sel || is_hov {
                palette.accent_soft
            } else {
                palette.card_bg
            },
        );
        painter.rect_stroke(
            *r,
            corner,
            Stroke::new(
                if is_sel || is_hov { 1.8_f32 } else { 1.2_f32 },
                if n.kind == NodeKind::Entry {
                    palette.entry_color
                } else {
                    palette.module_color
                },
            ),
            StrokeKind::Inside,
        );
        let short = n.rel_path.rsplit('/').next().unwrap_or(&n.rel_path);
        painter.with_clip_rect(r.intersect(rect)).text(
            Pos2::new(r.min.x + 10.0 * camera.zoom, r.center().y),
            Align2::LEFT_CENTER,
            short,
            FontId::new((12.0 * camera.zoom).clamp(7.0, 16.0), FontFamily::Monospace),
            palette.text_primary,
        );
        if click_pos.is_some_and(|p| r.contains(p)) {
            *selected_node = Some(*nid);
            action = Some(CanvasAction::SelectNode(*nid));
        }
        if dbl_click_pos.is_some_and(|p| r.contains(p)) {
            action = Some(CanvasAction::OpenInEditor {
                path: n.file_path.clone(),
                line: 1,
            });
        }
    }

    if any_hov {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}

// ---------------------------------------------------------------------------
// 7. Radial / Chord Coupling Ring
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn show_radial_chord_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    selected_node: &mut Option<usize>,
    state: &mut AltViewsState,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    let painter = ui.painter_at(rect);

    // Group by crate if multi-crate workspace; otherwise top-level modules
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let multi_crate = graph.workspace_crate_count() > 1;
    for n in &graph.nodes {
        let key = if multi_crate {
            n.crate_name.clone()
        } else {
            n.rel_path
                .strip_prefix("src/")
                .unwrap_or(&n.rel_path)
                .split('/')
                .next()
                .unwrap_or(&n.rel_path)
                .to_owned()
        };
        groups.entry(key).or_default().push(n.id);
    }

    let names: Vec<String> = groups.keys().cloned().collect();
    let count = names.len();
    if count == 0 {
        return None;
    }

    let name_to_idx: HashMap<&str, usize> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i))
        .collect();

    let mut coupling: HashMap<(usize, usize), (usize, EdgeKind)> = HashMap::new();
    for e in &graph.edges {
        let (Some(a), Some(b)) = (graph.node_by_id(e.from), graph.node_by_id(e.to)) else {
            continue;
        };
        let ka = if multi_crate {
            a.crate_name.as_str()
        } else {
            a.rel_path
                .strip_prefix("src/")
                .unwrap_or(&a.rel_path)
                .split('/')
                .next()
                .unwrap_or(&a.rel_path)
        };
        let kb = if multi_crate {
            b.crate_name.as_str()
        } else {
            b.rel_path
                .strip_prefix("src/")
                .unwrap_or(&b.rel_path)
                .split('/')
                .next()
                .unwrap_or(&b.rel_path)
        };
        if let (Some(&ia), Some(&ib)) = (name_to_idx.get(ka), name_to_idx.get(kb))
            && ia != ib
        {
            coupling
                .entry((ia, ib))
                .and_modify(|(w, k)| {
                    *w += 1;
                    if e.kind == EdgeKind::Symlink
                        || (e.kind == EdgeKind::FfiBinding && *k != EdgeKind::Symlink)
                    {
                        *k = e.kind;
                    }
                })
                .or_insert((1, e.kind));
        }
    }

    let center = rect.center();
    let radius = (rect.width().min(rect.height()) * 0.38).clamp(110.0, 340.0);

    let ring_pts: Vec<Pos2> = (0..count)
        .map(|i| {
            let angle = (i as f32 / count as f32) * TAU - std::f32::consts::FRAC_PI_2;
            Pos2::new(center.x + radius * angle.cos(), center.y + radius * angle.sin())
        })
        .collect();

    // Subtle outer guide ring
    painter.circle_stroke(center, radius, Stroke::new(1.0_f32, palette.border));

    let hover_pos = ui.input(|i| i.pointer.hover_pos());
    let click_pos = if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };

    state.radial_hovered = hover_pos.and_then(|hp| {
        ring_pts
            .iter()
            .enumerate()
            .find(|(_, p)| p.distance(hp) <= 22.0)
            .map(|(i, _)| i)
    });

    // Draw inward quadratic bezier coupling arcs
    for (&(ia, ib), &(weight, edge_kind)) in &coupling {
        let p1 = ring_pts[ia];
        let p2 = ring_pts[ib];
        let active = state
            .radial_hovered
            .map(|h| h == ia || h == ib)
            .unwrap_or(true);
        let alpha = if state.radial_hovered.is_some() {
            if active { 230 } else { 22 }
        } else if matches!(edge_kind, EdgeKind::Symlink | EdgeKind::FfiBinding) {
            195
        } else {
            115
        };
        let base_col = match edge_kind {
            EdgeKind::Symlink => palette.symlink_color,
            EdgeKind::FfiBinding => palette.var_color,
            _ if active && state.radial_hovered.is_some() => palette.accent,
            _ => palette.crate_color,
        };
        let col = Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), alpha);
        let pts: Vec<Pos2> = (0..=18)
            .map(|s| {
                let t = s as f32 / 18.0;
                let mt = 1.0 - t;
                Pos2::new(
                    mt * mt * p1.x + 2.0 * mt * t * center.x + t * t * p2.x,
                    mt * mt * p1.y + 2.0 * mt * t * center.y + t * t * p2.y,
                )
            })
            .collect();
        let width = (1.0 + (weight as f32).ln_1p() * 1.1).clamp(1.2, 5.0);
        painter.add(egui::Shape::line(pts, Stroke::new(width, col)));
    }

    let mut action = None;
    for (i, p) in ring_pts.iter().enumerate() {
        let is_hov = state.radial_hovered == Some(i);
        let col = crate_color_hash(&names[i], palette);
        let r_dot = if is_hov { 11.0 } else { 8.0 };
        painter.circle_filled(*p, r_dot, col);
        painter.circle_stroke(*p, r_dot, Stroke::new(2.0_f32, palette.canvas_bg));

        // Outward radial label
        let dir = (*p - center).normalized();
        let lbl_pos = *p + dir * 20.0;
        let align = if dir.x >= 0.0 {
            Align2::LEFT_CENTER
        } else {
            Align2::RIGHT_CENTER
        };
        painter.text(
            lbl_pos,
            align,
            format!("{} ({})", names[i], groups[&names[i]].len()),
            FontId::new(if is_hov { 12.5 } else { 11.0 }, FontFamily::Monospace),
            if is_hov {
                palette.accent
            } else {
                palette.text_primary
            },
        );

        if click_pos.is_some_and(|cp| p.distance(cp) <= 22.0)
            && let Some(&first_nid) = groups[&names[i]].first()
        {
            *selected_node = Some(first_nid);
            action = Some(CanvasAction::SelectNode(first_nid));
        }
    }

    if state.radial_hovered.is_some() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}
