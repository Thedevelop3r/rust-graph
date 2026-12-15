use std::collections::{BTreeMap, HashMap, HashSet};
use std::f32::consts::{FRAC_PI_2, TAU};

use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Layout, Pos2,
    Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};

use crate::git::{FileDiffStats, GitFileStatus};
use crate::graph::{EdgeKind, GraphAudit, NodeKind, ProjectGraph};
use crate::parser::{SourceLanguage, SymbolKind};
use crate::theme::ThemePalette;
use crate::ui::components::{badge_pill, section_kicker};
use crate::ui::graph_canvas::{CanvasAction, CanvasCamera, PrBlastState};
use crate::ui::graph_views::{AltViewsState, GraphViewMode};

/// Dispatches all canvas-rendered analytics & flow visualizations.
#[allow(clippy::too_many_arguments)]
pub fn show_canvas_analytics_view(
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
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    match mode {
        GraphViewMode::SankeyFlow => {
            show_sankey_flow_view(ui, rect, response, graph, camera, palette)
        }
        GraphViewMode::PrDiffImpact => show_pr_diff_impact_view(
            ui,
            rect,
            response,
            graph,
            camera,
            selected_node,
            pr_blast,
            git_heatmap,
            palette,
        ),
        GraphViewMode::ErrorFlow => {
            show_error_flow_view(ui, rect, response, graph, camera, selected_node, palette)
        }
        GraphViewMode::AsyncTopology => {
            show_async_topology_view(ui, rect, response, graph, camera, selected_node, palette)
        }
        GraphViewMode::DepMatrix => show_dep_matrix_view(
            ui,
            rect,
            response,
            graph,
            camera,
            selected_node,
            state,
            palette,
        ),
        GraphViewMode::Sunburst => {
            show_sunburst_view(ui, rect, response, graph, selected_node, state, palette)
        }
        GraphViewMode::FlameIcicle => {
            show_flame_icicle_view(ui, rect, response, graph, selected_node, state, palette)
        }
        GraphViewMode::CodeCity => show_code_city_view(
            ui,
            rect,
            response,
            graph,
            camera,
            selected_node,
            git_heatmap,
            palette,
        ),
        GraphViewMode::HotspotQuadrant => show_hotspot_quadrant_view(
            ui,
            rect,
            response,
            graph,
            selected_node,
            git_heatmap,
            palette,
        ),
        _ => None,
    }
}

/// Dispatches native scrollable widget-based analytics views (Ledger, API Surface, Dossier).
#[allow(clippy::too_many_arguments)]
pub fn show_widget_analytics_view(
    ui: &mut Ui,
    mode: GraphViewMode,
    graph: &ProjectGraph,
    selected_node: &mut Option<usize>,
    state: &mut AltViewsState,
    audit: &GraphAudit,
    git_heatmap: &HashMap<String, FileDiffStats>,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    match mode {
        GraphViewMode::HealthLedger => {
            show_health_ledger_view(ui, graph, selected_node, state, git_heatmap, palette)
        }
        GraphViewMode::ApiSurface => {
            show_api_surface_view(ui, graph, selected_node, state, palette)
        }
        GraphViewMode::Dossier => {
            show_dossier_view(ui, graph, selected_node, audit, git_heatmap, palette)
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// 1. Sankey / Weighted Flow Diagram
// ---------------------------------------------------------------------------
fn show_sankey_flow_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    camera: &mut CanvasCamera,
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

    let multi_crate = graph.workspace_crate_count() > 1;
    let bucket_of = |nid: usize| -> String {
        let Some(n) = graph.node_by_id(nid) else {
            return "unknown".to_owned();
        };
        if multi_crate {
            n.crate_name.clone()
        } else {
            folder_bucket(&n.rel_path)
        }
    };

    // Aggregate weighted flows between buckets
    let mut flows: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut out_weight: HashMap<String, usize> = HashMap::new();
    let mut in_weight: HashMap<String, usize> = HashMap::new();

    for e in &graph.edges {
        let a = bucket_of(e.from);
        let b = bucket_of(e.to);
        if a != b {
            *flows.entry((a.clone(), b.clone())).or_insert(0) += 1;
            *out_weight.entry(a).or_insert(0) += 1;
            *in_weight.entry(b).or_insert(0) += 1;
        }
    }

    let mut left_buckets: Vec<(String, usize)> = out_weight.into_iter().collect();
    left_buckets.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    left_buckets.truncate(16);

    let mut right_buckets: Vec<(String, usize)> = in_weight.into_iter().collect();
    right_buckets.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    right_buckets.truncate(16);

    if left_buckets.is_empty() || right_buckets.is_empty() {
        draw_empty_banner(
            &painter,
            rect,
            "No cross-module dependency flows detected in this project.",
            palette,
        );
        return None;
    }

    let bar_w = 180.0f32;
    let col_span = 420.0f32;
    let total_left: f32 = left_buckets
        .iter()
        .map(|(_, w)| *w as f32)
        .sum::<f32>()
        .max(1.0);
    let total_right: f32 = right_buckets
        .iter()
        .map(|(_, w)| *w as f32)
        .sum::<f32>()
        .max(1.0);
    let chart_h = 560.0f32;
    let gap = 10.0f32;

    let mut left_rects: HashMap<String, Rect> = HashMap::new();
    let mut ly = 60.0f32;
    for (name, w) in &left_buckets {
        let h = ((*w as f32 / total_left) * chart_h).clamp(24.0, 120.0);
        let p = camera.world_to_screen(rect, Pos2::new(60.0, ly));
        left_rects.insert(
            name.clone(),
            Rect::from_min_size(p, Vec2::new(bar_w * camera.zoom, h * camera.zoom)),
        );
        ly += h + gap;
    }

    let mut right_rects: HashMap<String, Rect> = HashMap::new();
    let mut ry = 60.0f32;
    for (name, w) in &right_buckets {
        let h = ((*w as f32 / total_right) * chart_h).clamp(24.0, 120.0);
        let p = camera.world_to_screen(rect, Pos2::new(60.0 + bar_w + col_span, ry));
        right_rects.insert(
            name.clone(),
            Rect::from_min_size(p, Vec2::new(bar_w * camera.zoom, h * camera.zoom)),
        );
        ry += h + gap;
    }

    // Column headers
    let lh_pos = camera.world_to_screen(rect, Pos2::new(60.0, 34.0));
    let rh_pos = camera.world_to_screen(rect, Pos2::new(60.0 + bar_w + col_span, 34.0));
    painter.text(
        lh_pos,
        Align2::LEFT_CENTER,
        if multi_crate {
            "SOURCE CRATES (IMPORTERS)"
        } else {
            "SOURCE FOLDERS (IMPORTERS)"
        },
        FontId::new(
            (11.5 * camera.zoom).clamp(8.0, 15.0),
            FontFamily::Proportional,
        ),
        palette.text_muted,
    );
    painter.text(
        rh_pos,
        Align2::LEFT_CENTER,
        if multi_crate {
            "TARGET CRATES (IMPORTED)"
        } else {
            "TARGET FOLDERS (IMPORTED)"
        },
        FontId::new(
            (11.5 * camera.zoom).clamp(8.0, 15.0),
            FontFamily::Proportional,
        ),
        palette.text_muted,
    );

    let hovered_bucket: Option<String> = hover_pos.and_then(|hp| {
        left_rects
            .iter()
            .chain(right_rects.iter())
            .find(|(_, r)| r.contains(hp))
            .map(|(k, _)| k.clone())
    });

    // Draw weighted Bezier ribbons
    let max_flow = flows.values().copied().max().unwrap_or(1) as f32;
    for ((src, dst), weight) in &flows {
        let (Some(&lr), Some(&rr)) = (left_rects.get(src), right_rects.get(dst)) else {
            continue;
        };
        let touches = hovered_bucket
            .as_deref()
            .is_some_and(|h| h == src || h == dst);
        let alpha = if hovered_bucket.is_some() {
            if touches { 215 } else { 22 }
        } else {
            95
        };
        let col = if touches {
            palette.accent
        } else {
            bucket_color(src, palette)
        };
        let thickness = (2.0 + (*weight as f32 / max_flow) * 18.0) * camera.zoom.clamp(0.5, 1.5);
        let p0 = Pos2::new(lr.max.x, lr.center().y);
        let p3 = Pos2::new(rr.min.x, rr.center().y);
        let dx = (p3.x - p0.x) * 0.45;
        let p1 = Pos2::new(p0.x + dx, p0.y);
        let p2 = Pos2::new(p3.x - dx, p3.y);
        let pts: Vec<Pos2> = (0..=18)
            .map(|i| cubic_bezier(p0, p1, p2, p3, i as f32 / 18.0))
            .collect();
        painter.add(Shape::line(
            pts,
            Stroke::new(
                thickness,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha),
            ),
        ));
    }

    let mut action = None;
    let mut hovering = false;

    for (buckets, rects) in [(&left_buckets, &left_rects), (&right_buckets, &right_rects)] {
        for (name, weight) in buckets {
            let Some(&r) = rects.get(name) else {
                continue;
            };
            let is_hov = hover_pos.is_some_and(|p| r.contains(p));
            if is_hov {
                hovering = true;
            }
            let col = bucket_color(name, palette);
            painter.rect_filled(r, CornerRadius::same(6), palette.card_bg);
            painter.rect_filled(
                Rect::from_min_size(r.min, Vec2::new(5.0 * camera.zoom, r.height())),
                CornerRadius::same(3),
                col,
            );
            painter.rect_stroke(
                r,
                CornerRadius::same(6),
                Stroke::new(if is_hov { 2.0_f32 } else { 1.1_f32 }, col),
                StrokeKind::Inside,
            );
            let cp = painter.with_clip_rect(r.intersect(rect));
            cp.text(
                Pos2::new(r.min.x + 12.0 * camera.zoom, r.center().y),
                Align2::LEFT_CENTER,
                format!("{}  ({weight})", truncate(name, 18)),
                FontId::new((11.5 * camera.zoom).clamp(7.5, 16.0), FontFamily::Monospace),
                palette.text_primary,
            );
            if click_pos.is_some_and(|p| r.contains(p)) && multi_crate {
                action = Some(CanvasAction::IncrementalExploreCrate(name.clone()));
            }
        }
    }

    if hovering {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}

// ---------------------------------------------------------------------------
// 2. PR / Diff Change-Impact Graph
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn show_pr_diff_impact_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    camera: &mut CanvasCamera,
    selected_node: &mut Option<usize>,
    pr_blast: &PrBlastState,
    git_heatmap: &HashMap<String, FileDiffStats>,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    if response.dragged() {
        camera.pan += response.drag_delta();
    }
    let painter = ui.painter_at(rect);

    let using_pr = pr_blast.active && !pr_blast.pr_changed_nodes.is_empty();
    let changed_ids: Vec<usize> = if using_pr {
        let mut ids: Vec<usize> = pr_blast.pr_changed_nodes.iter().copied().collect();
        ids.sort_by(|&a, &b| graph.nodes[a].rel_path.cmp(&graph.nodes[b].rel_path));
        ids.truncate(24);
        ids
    } else {
        graph
            .nodes
            .iter()
            .filter(|n| {
                git_heatmap
                    .get(&n.rel_path)
                    .is_some_and(|s| s.status != GitFileStatus::Unchanged)
            })
            .map(|n| n.id)
            .take(24)
            .collect()
    };

    if changed_ids.is_empty() {
        draw_empty_banner(
            &painter,
            rect,
            "No PR or working-tree diff active. Fetch a PR / Fork PR in Git Operations or edit a file to see PR Change Impact.",
            palette,
        );
        return None;
    }

    let changed_set: HashSet<usize> = changed_ids.iter().copied().collect();
    let mut callers: Vec<usize> = Vec::new();
    let mut callees: Vec<usize> = Vec::new();
    for &cid in &changed_ids {
        for e in graph.incoming_edges(cid) {
            if !changed_set.contains(&e.from) && !callers.contains(&e.from) && callers.len() < 24 {
                callers.push(e.from);
            }
        }
        for e in graph.outgoing_edges(cid) {
            if !changed_set.contains(&e.to)
                && !callers.contains(&e.to)
                && !callees.contains(&e.to)
                && callees.len() < 24
            {
                callees.push(e.to);
            }
        }
    }

    let mid_title = if using_pr {
        format!("PR CHANGED — {}", pr_blast.summary.pr_label)
    } else {
        "CHANGED FILES (GIT DIFF)".to_owned()
    };

    draw_three_column_flow(
        ui,
        rect,
        response,
        graph,
        camera,
        selected_node,
        "AFFECTED BASE CALLERS (1-HOP)",
        &callers,
        &mid_title,
        &changed_ids,
        "DIRECT BASE DEPENDENCIES",
        &callees,
        palette.crate_color,
        palette.pr_changed,
        palette.fn_color,
        palette,
    )
}

// ---------------------------------------------------------------------------
// 3. Error Propagation Flow Graph
// ---------------------------------------------------------------------------
fn show_error_flow_view(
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

    let mut error_defs: Vec<usize> = Vec::new();
    let mut error_handlers: Vec<usize> = Vec::new();
    let mut error_callers: Vec<usize> = Vec::new();

    for n in &graph.nodes {
        let lower_path = n.rel_path.to_lowercase();
        let has_err_type = n.symbols.iter().any(|s| {
            let ln = s.name.to_lowercase();
            matches!(s.kind, SymbolKind::Enum | SymbolKind::Struct | SymbolKind::Trait)
                && (ln.contains("error")
                    || ln.ends_with("err")
                    || ln.contains("exception")
                    || ln.contains("fault"))
        });
        let has_err_fn = n.symbols.iter().any(|s| {
            let ln = s.name.to_lowercase();
            ln.contains("error")
                || ln.contains("err")
                || ln.contains("exception")
                || ln.contains("panic")
                || ln.contains("catch")
                || ln.contains("throw")
                || ln.contains("result")
                || ln.contains("diag")
        });
        if (has_err_type
            || lower_path.contains("error")
            || lower_path.contains("exception")
            || lower_path.contains("diag"))
            && error_defs.len() < 22
        {
            error_defs.push(n.id);
        } else if has_err_fn && error_handlers.len() < 22 {
            error_handlers.push(n.id);
        }
    }

    let def_set: HashSet<usize> = error_defs.iter().copied().collect();
    let handler_set: HashSet<usize> = error_handlers.iter().copied().collect();
    for &id in error_defs.iter().chain(error_handlers.iter()) {
        for e in graph.incoming_edges(id) {
            if !def_set.contains(&e.from)
                && !handler_set.contains(&e.from)
                && !error_callers.contains(&e.from)
                && error_callers.len() < 22
            {
                error_callers.push(e.from);
            }
        }
    }

    if error_defs.is_empty() && error_handlers.is_empty() {
        draw_empty_banner(
            &painter,
            rect,
            "No dedicated Error types or diagnostic modules were detected.",
            palette,
        );
        return None;
    }

    draw_three_column_flow(
        ui,
        rect,
        response,
        graph,
        camera,
        selected_node,
        "ERROR SOURCES & TYPES",
        &error_defs,
        "PROPAGATORS & HANDLERS",
        &error_handlers,
        "UPSTREAM CALLERS",
        &error_callers,
        palette.error,
        palette.warning,
        palette.accent,
        palette,
    )
}

// ---------------------------------------------------------------------------
// 4. Async / Concurrency & Channel Topology
// ---------------------------------------------------------------------------
fn show_async_topology_view(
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

    let mut spawners: Vec<usize> = Vec::new();
    let mut channels: Vec<usize> = Vec::new();
    let mut async_mods: Vec<usize> = Vec::new();

    for n in &graph.nodes {
        let mut is_spawn = false;
        let mut is_chan = false;
        let mut is_async = false;
        let lp = n.rel_path.to_lowercase();
        if lp.contains("worker") || lp.contains("watcher") || lp.contains("thread") {
            is_spawn = true;
        }
        if lp.contains("async") || lp.contains("runtime") || lp.contains("net") || lp.contains("io")
        {
            is_async = true;
        }
        for s in &n.symbols {
            let ln = s.name.to_lowercase();
            let sig = s.signature.to_lowercase();
            if sig.contains("async ")
                || ln.contains("async")
                || ln.contains("poll")
                || ln.contains("promise")
                || ln.contains("future")
                || ln.contains("task")
            {
                is_async = true;
            }
            if ln.contains("spawn")
                || ln.contains("worker")
                || ln.contains("thread")
                || ln.contains("goroutine")
                || ln.contains("watch")
            {
                is_spawn = true;
            }
            if ln.contains("channel")
                || ln.contains("chan")
                || ln.contains("sender")
                || ln.contains("receiver")
                || ln.contains("mutex")
                || ln.contains("rwlock")
                || ln.contains("waitgroup")
                || ln.contains("queue")
                || ln.contains("job")
            {
                is_chan = true;
            }
        }
        if is_spawn && spawners.len() < 20 {
            spawners.push(n.id);
        } else if is_chan && channels.len() < 20 {
            channels.push(n.id);
        } else if is_async && async_mods.len() < 20 {
            async_mods.push(n.id);
        }
    }

    if spawners.is_empty() && channels.is_empty() && async_mods.is_empty() {
        draw_empty_banner(
            &painter,
            rect,
            "No async, thread, worker, or channel concurrency modules detected.",
            palette,
        );
        return None;
    }

    draw_three_column_flow(
        ui,
        rect,
        response,
        graph,
        camera,
        selected_node,
        "WORKERS & THREAD SPAWNERS",
        &spawners,
        "CHANNELS, LOCKS & JOBS",
        &channels,
        "ASYNC & POLL PIPELINES",
        &async_mods,
        palette.entry_color,
        palette.trait_color,
        palette.crate_color,
        palette,
    )
}

// Shared 3-column flow renderer for PR Diff Impact, Error Flow, Async Topology
#[allow(clippy::too_many_arguments)]
fn draw_three_column_flow(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    camera: &CanvasCamera,
    selected_node: &mut Option<usize>,
    left_title: &str,
    left_ids: &[usize],
    mid_title: &str,
    mid_ids: &[usize],
    right_title: &str,
    right_ids: &[usize],
    left_col: Color32,
    mid_col: Color32,
    right_col: Color32,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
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

    let card_w = 225.0f32;
    let card_h = 56.0f32;
    let row_gap = 16.0f32;
    let col_gap = 110.0f32;

    let columns = [
        (left_title, left_ids, left_col, 40.0f32),
        (mid_title, mid_ids, mid_col, 40.0 + card_w + col_gap),
        (
            right_title,
            right_ids,
            right_col,
            40.0 + 2.0 * (card_w + col_gap),
        ),
    ];

    let mut rects: HashMap<usize, (Rect, Color32)> = HashMap::new();
    for (title, ids, col, wx) in &columns {
        let hp = camera.world_to_screen(rect, Pos2::new(*wx, 28.0));
        painter.text(
            hp,
            Align2::LEFT_CENTER,
            format!("{title} ({})", ids.len()),
            FontId::new(
                (11.5 * camera.zoom).clamp(8.0, 15.0),
                FontFamily::Proportional,
            ),
            *col,
        );
        for (i, &nid) in ids.iter().enumerate() {
            let wy = 56.0 + i as f32 * (card_h + row_gap);
            let p = camera.world_to_screen(rect, Pos2::new(*wx, wy));
            rects.insert(
                nid,
                (
                    Rect::from_min_size(p, Vec2::new(card_w * camera.zoom, card_h * camera.zoom)),
                    *col,
                ),
            );
        }
    }

    // Draw edges between visible cards
    for e in &graph.edges {
        let (Some(&(r1, _)), Some(&(r2, _))) = (rects.get(&e.from), rects.get(&e.to)) else {
            continue;
        };
        let p0 = if r1.center().x <= r2.center().x {
            Pos2::new(r1.max.x, r1.center().y)
        } else {
            Pos2::new(r1.min.x, r1.center().y)
        };
        let p3 = if r1.center().x <= r2.center().x {
            Pos2::new(r2.min.x, r2.center().y)
        } else {
            Pos2::new(r2.max.x, r2.center().y)
        };
        let dx = (p3.x - p0.x) * 0.4;
        let pts: Vec<Pos2> = (0..=14)
            .map(|i| {
                cubic_bezier(
                    p0,
                    Pos2::new(p0.x + dx, p0.y),
                    Pos2::new(p3.x - dx, p3.y),
                    p3,
                    i as f32 / 14.0,
                )
            })
            .collect();
        painter.add(Shape::line(
            pts,
            Stroke::new(
                (1.6 * camera.zoom).clamp(1.0, 2.6),
                Color32::from_rgba_unmultiplied(
                    palette.border_strong.r(),
                    palette.border_strong.g(),
                    palette.border_strong.b(),
                    165,
                ),
            ),
        ));
    }

    let mut action = None;
    let mut hovering = false;
    for (&nid, &(r, col)) in &rects {
        if !rect.intersects(r) {
            continue;
        }
        let Some(n) = graph.node_by_id(nid) else {
            continue;
        };
        let is_hov = hover_pos.is_some_and(|p| r.contains(p));
        let is_sel = *selected_node == Some(nid);
        if is_hov {
            hovering = true;
        }
        painter.rect_filled(r, CornerRadius::same(7), palette.card_bg);
        painter.rect_filled(
            Rect::from_min_size(r.min, Vec2::new(4.5 * camera.zoom, r.height())),
            CornerRadius::same(3),
            col,
        );
        painter.rect_stroke(
            r,
            CornerRadius::same(7),
            Stroke::new(
                if is_sel || is_hov { 2.0_f32 } else { 1.1_f32 },
                if is_sel { palette.accent } else { col },
            ),
            StrokeKind::Inside,
        );
        let cp = painter.with_clip_rect(r.intersect(rect));
        cp.text(
            Pos2::new(r.min.x + 12.0 * camera.zoom, r.min.y + 20.0 * camera.zoom),
            Align2::LEFT_CENTER,
            truncate(short_filename(&n.rel_path), 26),
            FontId::new((12.0 * camera.zoom).clamp(8.0, 16.0), FontFamily::Monospace),
            palette.text_primary,
        );
        cp.text(
            Pos2::new(r.min.x + 12.0 * camera.zoom, r.min.y + 39.0 * camera.zoom),
            Align2::LEFT_CENTER,
            format!(
                "{} • {} LOC • {} syms",
                truncate(&n.crate_name, 12),
                n.loc,
                n.symbols.len()
            ),
            FontId::new((10.0 * camera.zoom).clamp(7.0, 13.0), FontFamily::Monospace),
            palette.text_muted,
        );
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

    if hovering {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}

// ---------------------------------------------------------------------------
// 5. Dependency Structure Matrix (DSM / Adjacency Heatmap)
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn show_dep_matrix_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    camera: &mut CanvasCamera,
    selected_node: &mut Option<usize>,
    state: &AltViewsState,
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

    let use_folders = state.dsm_by_folder || graph.workspace_crate_count() <= 1;
    let bucket_of = |nid: usize| -> String {
        let Some(n) = graph.node_by_id(nid) else {
            return "unknown".to_owned();
        };
        if use_folders {
            folder_bucket(&n.rel_path)
        } else {
            n.crate_name.clone()
        }
    };

    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut bucket_first_node: HashMap<String, usize> = HashMap::new();
    for n in &graph.nodes {
        let b = bucket_of(n.id);
        *counts.entry(b.clone()).or_insert(0) += 1;
        bucket_first_node.entry(b).or_insert(n.id);
    }

    let mut buckets: Vec<String> = counts.keys().cloned().collect();
    buckets.sort_by(|a, b| counts[b].cmp(&counts[a]).then_with(|| a.cmp(b)));
    buckets.truncate(26);

    if buckets.is_empty() {
        return None;
    }

    let idx_map: HashMap<&str, usize> = buckets
        .iter()
        .enumerate()
        .map(|(i, b)| (b.as_str(), i))
        .collect();
    let n = buckets.len();
    let mut matrix = vec![vec![0usize; n]; n];
    let mut max_cell = 1usize;

    for e in &graph.edges {
        let a = bucket_of(e.from);
        let b = bucket_of(e.to);
        if let (Some(&ri), Some(&ci)) = (idx_map.get(a.as_str()), idx_map.get(b.as_str()))
            && ri != ci
        {
            matrix[ri][ci] += 1;
            max_cell = max_cell.max(matrix[ri][ci]);
        }
    }

    let label_w = 155.0 * camera.zoom;
    let header_h = 95.0 * camera.zoom;
    let cell_s = (26.0 * camera.zoom).clamp(14.0, 42.0);
    let origin = camera.world_to_screen(rect, Pos2::new(28.0, 24.0));
    let grid_min = Pos2::new(origin.x + label_w, origin.y + header_h);

    // Legend
    painter.text(
        Pos2::new(origin.x, origin.y + 12.0),
        Align2::LEFT_CENTER,
        format!(
            "DEPENDENCY MATRIX ({} {})  •  Rows depend on Columns  •  Red = above-diagonal / cycle risk",
            n,
            if use_folders { "folders" } else { "crates" }
        ),
        FontId::new((11.5 * camera.zoom).clamp(8.5, 15.0), FontFamily::Proportional),
        palette.text_secondary,
    );

    let mut hovered_rc: Option<(usize, usize)> = None;
    if let Some(hp) = hover_pos {
        let gx = ((hp.x - grid_min.x) / cell_s).floor() as isize;
        let gy = ((hp.y - grid_min.y) / cell_s).floor() as isize;
        if gx >= 0 && gy >= 0 && (gx as usize) < n && (gy as usize) < n {
            hovered_rc = Some((gy as usize, gx as usize));
        }
    }

    // Row & column labels
    for (i, name) in buckets.iter().enumerate() {
        let is_row_hov = hovered_rc.is_some_and(|(r, _)| r == i);
        let is_col_hov = hovered_rc.is_some_and(|(_, c)| c == i);
        let short = truncate(name, 18);
        painter.text(
            Pos2::new(grid_min.x - 8.0, grid_min.y + (i as f32 + 0.5) * cell_s),
            Align2::RIGHT_CENTER,
            &short,
            FontId::new((11.0 * camera.zoom).clamp(7.5, 14.0), FontFamily::Monospace),
            if is_row_hov {
                palette.accent
            } else {
                palette.text_primary
            },
        );
        // Compact numeric/abbreviated column headers
        painter.text(
            Pos2::new(grid_min.x + (i as f32 + 0.5) * cell_s, grid_min.y - 12.0),
            Align2::CENTER_CENTER,
            format!("{:>2}", i + 1),
            FontId::new((10.0 * camera.zoom).clamp(7.0, 13.0), FontFamily::Monospace),
            if is_col_hov {
                palette.accent
            } else {
                palette.text_muted
            },
        );
    }

    let mut action = None;
    for r in 0..n {
        for c in 0..n {
            let cell = Rect::from_min_size(
                Pos2::new(
                    grid_min.x + c as f32 * cell_s,
                    grid_min.y + r as f32 * cell_s,
                ),
                Vec2::splat(cell_s - 2.0),
            );
            if !rect.intersects(cell) {
                continue;
            }
            let val = matrix[r][c];
            let is_diag = r == c;
            let is_hov_cross = hovered_rc.is_some_and(|(hr, hc)| hr == r || hc == c);

            let bg = if is_diag {
                palette.elevated_bg
            } else if val > 0 {
                let t = (val as f32 / max_cell as f32).clamp(0.18, 1.0);
                let base = if c > r && matrix[c][r] > 0 {
                    palette.error // mutual cycle!
                } else if c > r {
                    palette.warning // above-diagonal feedback
                } else {
                    palette.accent
                };
                let alpha = (65.0 + t * 185.0) / 255.0;
                let blend = |fg: u8, bg_c: u8| {
                    (fg as f32 * alpha + bg_c as f32 * (1.0 - alpha)).round() as u8
                };
                Color32::from_rgb(
                    blend(base.r(), palette.panel_bg.r()),
                    blend(base.g(), palette.panel_bg.g()),
                    blend(base.b(), palette.panel_bg.b()),
                )
            } else if is_hov_cross {
                palette.accent_soft
            } else {
                palette.panel_bg
            };

            painter.rect_filled(cell, CornerRadius::same(3), bg);
            painter.rect_stroke(
                cell,
                CornerRadius::same(3),
                Stroke::new(0.6_f32, palette.border),
                StrokeKind::Inside,
            );

            if is_diag {
                painter.text(
                    cell.center(),
                    Align2::CENTER_CENTER,
                    format!("{}", r + 1),
                    FontId::new((9.5 * camera.zoom).clamp(6.5, 12.0), FontFamily::Monospace),
                    palette.text_muted,
                );
            } else if val > 0 {
                painter.text(
                    cell.center(),
                    Align2::CENTER_CENTER,
                    val.to_string(),
                    FontId::new((10.0 * camera.zoom).clamp(7.0, 13.0), FontFamily::Monospace),
                    crate::theme::contrast_on(bg),
                );
            }

            if click_pos.is_some_and(|p| cell.contains(p)) {
                if !use_folders {
                    action = Some(CanvasAction::IncrementalExploreCrate(buckets[r].clone()));
                } else if let Some(&nid) = bucket_first_node.get(&buckets[r]) {
                    *selected_node = Some(nid);
                    action = Some(CanvasAction::SelectNode(nid));
                }
            }
        }
    }

    if let Some((hr, hc)) = hovered_rc {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        let tip = if hr == hc {
            format!("#{} {}", hr + 1, buckets[hr])
        } else {
            let v = matrix[hr][hc];
            let rev = matrix[hc][hr];
            if v > 0 && rev > 0 {
                format!(
                    "CYCLE: {} → {} ({v}) and back ({rev})",
                    buckets[hr], buckets[hc]
                )
            } else {
                format!("{} → {} : {} imports", buckets[hr], buckets[hc], v)
            }
        };
        draw_hover_tooltip(
            &painter,
            rect,
            hover_pos.unwrap_or(rect.center()),
            &tip,
            palette,
        );
    }

    action
}

// ---------------------------------------------------------------------------
// 6. Zoomable Sunburst (Workspace -> Crate -> File)
// ---------------------------------------------------------------------------
fn show_sunburst_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    selected_node: &mut Option<usize>,
    state: &mut AltViewsState,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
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

    let center = rect.center();
    let max_r = (rect.width().min(rect.height()) * 0.44).max(90.0);
    let r0 = max_r * 0.24;
    let r1 = max_r * 0.56;
    let r2 = max_r * 0.96;

    // Group files by crate (or by folder if drilled into a crate)
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for n in &graph.nodes {
        if let Some(drill) = &state.sunburst_drill_crate {
            if &n.crate_name != drill {
                continue;
            }
            groups
                .entry(folder_bucket(&n.rel_path))
                .or_default()
                .push(n.id);
        } else {
            groups.entry(n.crate_name.clone()).or_default().push(n.id);
        }
    }

    let total_loc: usize = groups
        .values()
        .flatten()
        .filter_map(|&id| graph.node_by_id(id))
        .map(|n| n.loc.max(1))
        .sum::<usize>()
        .max(1);

    let mut action = None;
    let mut tooltip: Option<String> = None;
    let mut hovering = false;

    // Compute polar coordinates of pointer for hit testing
    let pointer_polar = hover_pos.map(|hp| {
        let d = hp - center;
        let dist = d.length();
        let mut ang = d.y.atan2(d.x) + FRAC_PI_2;
        if ang < 0.0 {
            ang += TAU;
        }
        (dist, ang)
    });

    // Center hub circle (click to zoom back out)
    let center_hov = pointer_polar.is_some_and(|(d, _)| d <= r0);
    if center_hov {
        hovering = true;
    }
    painter.circle_filled(center, r0, palette.panel_bg);
    painter.circle_stroke(
        center,
        r0,
        Stroke::new(if center_hov { 2.0_f32 } else { 1.2_f32 }, palette.accent),
    );
    let center_label = state.sunburst_drill_crate.as_deref().unwrap_or(&graph.name);
    painter.text(
        center - Vec2::new(0.0, 8.0),
        Align2::CENTER_CENTER,
        truncate(center_label, 14),
        FontId::new(12.5, FontFamily::Monospace),
        palette.text_primary,
    );
    painter.text(
        center + Vec2::new(0.0, 10.0),
        Align2::CENTER_CENTER,
        if state.sunburst_drill_crate.is_some() {
            "← Zoom Out"
        } else {
            "Click ring to drill"
        },
        FontId::new(10.0, FontFamily::Proportional),
        palette.text_muted,
    );
    if click_pos.is_some_and(|p| (p - center).length() <= r0) {
        state.sunburst_drill_crate = None;
    }

    let mut angle = 0.0f32;
    let mut drill_target: Option<String> = None;

    for (gname, ids) in &groups {
        let g_loc: usize = ids
            .iter()
            .filter_map(|&id| graph.node_by_id(id))
            .map(|n| n.loc.max(1))
            .sum();
        let span = (g_loc as f32 / total_loc as f32) * TAU;
        if span < 0.012 {
            angle += span;
            continue;
        }
        let col = bucket_color(gname, palette);
        let is_ring1_hov =
            pointer_polar.is_some_and(|(d, a)| d > r0 && d <= r1 && a >= angle && a < angle + span);
        if is_ring1_hov {
            hovering = true;
            tooltip = Some(format!("{gname}  •  {} files  •  {g_loc} LOC", ids.len()));
        }
        draw_ring_sector(
            &painter,
            center,
            r0 + 2.0,
            r1 - 2.0,
            angle,
            angle + span,
            if is_ring1_hov {
                palette.accent
            } else {
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 195)
            },
            palette.canvas_bg,
        );
        if span > 0.22 {
            let mid_a = angle + span * 0.5 - FRAC_PI_2;
            let lp = center + Vec2::new(mid_a.cos(), mid_a.sin()) * ((r0 + r1) * 0.5);
            let sector_bg = if is_ring1_hov { palette.accent } else { col };
            painter.text(
                lp,
                Align2::CENTER_CENTER,
                truncate(gname, 12),
                FontId::new(10.5, FontFamily::Monospace),
                crate::theme::contrast_on(sector_bg),
            );
        }
        if click_pos.is_some() && is_ring1_hov && state.sunburst_drill_crate.is_none() {
            drill_target = Some(gname.clone());
        }

        // Outer ring: files inside this group (top 24 by LOC to keep 60fps)
        let mut sorted_ids = ids.clone();
        sorted_ids
            .sort_by_key(|&id| std::cmp::Reverse(graph.node_by_id(id).map(|n| n.loc).unwrap_or(0)));
        let mut fa = angle;
        for &nid in sorted_ids.iter().take(24) {
            let Some(n) = graph.node_by_id(nid) else {
                continue;
            };
            let fspan = (n.loc.max(1) as f32 / g_loc.max(1) as f32) * span;
            if fspan < 0.01 {
                fa += fspan;
                continue;
            }
            let is_f_hov =
                pointer_polar.is_some_and(|(d, a)| d > r1 && d <= r2 && a >= fa && a < fa + fspan);
            let is_sel = *selected_node == Some(nid);
            if is_f_hov {
                hovering = true;
                tooltip = Some(format!(
                    "{}  •  {} LOC  •  C={}",
                    n.rel_path, n.loc, n.complexity
                ));
            }
            let fcol = if is_sel || is_f_hov {
                palette.accent
            } else if n.unsafe_count > 0 {
                palette.error
            } else {
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 130)
            };
            draw_ring_sector(
                &painter,
                center,
                r1 + 2.0,
                r2,
                fa,
                fa + fspan,
                fcol,
                palette.canvas_bg,
            );
            if click_pos.is_some() && is_f_hov {
                *selected_node = Some(nid);
                action = Some(CanvasAction::SelectNode(nid));
            }
            if dbl_click_pos.is_some() && is_f_hov {
                action = Some(CanvasAction::OpenInEditor {
                    path: n.file_path.clone(),
                    line: 1,
                });
            }
            fa += fspan;
        }
        angle += span;
    }

    if let Some(target) = drill_target {
        state.sunburst_drill_crate = Some(target);
    }
    if let (Some(tip), Some(hp)) = (tooltip, hover_pos) {
        draw_hover_tooltip(&painter, rect, hp, &tip, palette);
    }
    if hovering {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}

// ---------------------------------------------------------------------------
// 7. Flame / Icicle Dependency & Footprint Graph
// ---------------------------------------------------------------------------
fn show_flame_icicle_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    selected_node: &mut Option<usize>,
    state: &mut AltViewsState,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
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

    let pad = 20.0;
    let avail_w = (rect.width() - pad * 2.0).max(200.0);
    let bar_h = 46.0f32;
    let gap = 8.0f32;
    let start_x = rect.min.x + pad;
    let mut y = rect.min.y + pad;

    let mut action = None;
    let mut tooltip: Option<String> = None;
    let mut hovering = false;

    // Row 0: Workspace Root Bar
    let root_nodes: Vec<usize> = graph
        .nodes
        .iter()
        .filter(|n| {
            state
                .icicle_drill_crate
                .as_deref()
                .is_none_or(|c| n.crate_name == c)
        })
        .map(|n| n.id)
        .collect();
    let total_loc: usize = root_nodes
        .iter()
        .filter_map(|&id| graph.node_by_id(id))
        .map(|n| n.loc.max(1))
        .sum::<usize>()
        .max(1);

    let root_rect = Rect::from_min_size(Pos2::new(start_x, y), Vec2::new(avail_w, bar_h));
    let root_hov = hover_pos.is_some_and(|p| root_rect.contains(p));
    painter.rect_filled(root_rect, CornerRadius::same(6), palette.elevated_bg);
    painter.rect_stroke(
        root_rect,
        CornerRadius::same(6),
        Stroke::new(1.3_f32, palette.accent),
        StrokeKind::Inside,
    );
    let title = if let Some(c) = &state.icicle_drill_crate {
        let prefix = if graph.has_rust_cargo { "crate::" } else { "pkg::" };
        format!(
            "← Workspace / {prefix}{c}  ({} files • {total_loc} LOC — click to zoom out)",
            root_nodes.len()
        )
    } else {
        format!(
            "Workspace: {}  ({} files • {total_loc} LOC — click any bar to drill down)",
            graph.name,
            root_nodes.len()
        )
    };
    painter.text(
        root_rect.center(),
        Align2::CENTER_CENTER,
        title,
        FontId::new(12.5, FontFamily::Monospace),
        palette.text_primary,
    );
    if root_hov && state.icicle_drill_crate.is_some() {
        hovering = true;
    }
    if click_pos.is_some_and(|p| root_rect.contains(p)) {
        state.icicle_drill_crate = None;
    }

    y += bar_h + gap;

    // Row 1: Crates (or Folders if drilled)
    let mut row1: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for &nid in &root_nodes {
        if let Some(n) = graph.node_by_id(nid) {
            let key = if state.icicle_drill_crate.is_some() {
                folder_bucket(&n.rel_path)
            } else {
                n.crate_name.clone()
            };
            row1.entry(key).or_default().push(nid);
        }
    }

    let mut x1 = start_x;
    let mut drill_next: Option<String> = None;

    for (name, ids) in &row1 {
        let loc: usize = ids
            .iter()
            .filter_map(|&id| graph.node_by_id(id))
            .map(|n| n.loc.max(1))
            .sum();
        let w = (loc as f32 / total_loc as f32) * avail_w;
        if w < 2.0 {
            x1 += w;
            continue;
        }
        let r1 = Rect::from_min_size(Pos2::new(x1, y), Vec2::new((w - 2.0).max(1.0), bar_h));
        let col = bucket_color(name, palette);
        let is_hov = hover_pos.is_some_and(|p| r1.contains(p));
        if is_hov {
            hovering = true;
            tooltip = Some(format!(
                "{name}  •  {} files  •  {loc} LOC ({:.1}%)",
                ids.len(),
                (loc as f32 / total_loc as f32) * 100.0
            ));
        }
        let bar1_col = if is_hov {
            palette.accent
        } else {
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 200)
        };
        painter.rect_filled(r1, CornerRadius::same(4), bar1_col);
        if w > 54.0 {
            painter.with_clip_rect(r1.intersect(rect)).text(
                r1.center(),
                Align2::CENTER_CENTER,
                truncate(name, (w / 8.0) as usize),
                FontId::new(11.0, FontFamily::Monospace),
                crate::theme::contrast_on(if is_hov { palette.accent } else { col }),
            );
        }
        if click_pos.is_some_and(|p| r1.contains(p)) && state.icicle_drill_crate.is_none() {
            drill_next = Some(name.clone());
        }

        // Row 2: Files inside this crate/folder bar
        let mut sorted = ids.clone();
        sorted
            .sort_by_key(|&id| std::cmp::Reverse(graph.node_by_id(id).map(|n| n.loc).unwrap_or(0)));
        let mut x2 = x1;
        let y2 = y + bar_h + gap;
        for &nid in sorted.iter().take(24) {
            let Some(n) = graph.node_by_id(nid) else {
                continue;
            };
            let fw = (n.loc.max(1) as f32 / loc.max(1) as f32) * w;
            if fw < 2.0 {
                x2 += fw;
                continue;
            }
            let r2 = Rect::from_min_size(Pos2::new(x2, y2), Vec2::new((fw - 1.5).max(1.0), bar_h));
            let f_hov = hover_pos.is_some_and(|p| r2.contains(p));
            let f_sel = *selected_node == Some(nid);
            if f_hov {
                hovering = true;
                tooltip = Some(format!(
                    "{}  •  {} LOC  •  C={}",
                    n.rel_path, n.loc, n.complexity
                ));
            }
            let bar2_col = if f_sel || f_hov {
                palette.accent
            } else {
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 135)
            };
            painter.rect_filled(r2, CornerRadius::same(4), bar2_col);
            if fw > 46.0 {
                painter.with_clip_rect(r2.intersect(rect)).text(
                    r2.center(),
                    Align2::CENTER_CENTER,
                    truncate(short_filename(&n.rel_path), (fw / 7.5) as usize),
                    FontId::new(10.0, FontFamily::Monospace),
                    crate::theme::contrast_on(if f_sel || f_hov { palette.accent } else { col }),
                );
            }
            if click_pos.is_some_and(|p| r2.contains(p)) {
                *selected_node = Some(nid);
                action = Some(CanvasAction::SelectNode(nid));
            }
            if dbl_click_pos.is_some_and(|p| r2.contains(p)) {
                action = Some(CanvasAction::OpenInEditor {
                    path: n.file_path.clone(),
                    line: 1,
                });
            }
            x2 += fw;
        }
        x1 += w;
    }

    if let Some(d) = drill_next {
        state.icicle_drill_crate = Some(d);
    }
    if let (Some(tip), Some(hp)) = (tooltip, hover_pos) {
        draw_hover_tooltip(&painter, rect, hp, &tip, palette);
    }
    if hovering {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}

// ---------------------------------------------------------------------------
// 8. Code City (2.5D Isometric Buildings)
// ---------------------------------------------------------------------------
#[allow(clippy::too_many_arguments)]
fn show_code_city_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    camera: &mut CanvasCamera,
    selected_node: &mut Option<usize>,
    git_heatmap: &HashMap<String, FileDiffStats>,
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

    // Sort top 140 files by crate then LOC so districts stay grouped and 60fps
    let mut ids: Vec<usize> = graph.nodes.iter().map(|n| n.id).collect();
    ids.sort_by(|&a, &b| {
        let na = &graph.nodes[a];
        let nb = &graph.nodes[b];
        na.crate_name
            .cmp(&nb.crate_name)
            .then_with(|| nb.loc.cmp(&na.loc))
    });
    ids.truncate(140);

    let cols = ((ids.len() as f32).sqrt().ceil() as usize).clamp(4, 14);
    let max_loc = ids
        .iter()
        .map(|&id| graph.nodes[id].loc)
        .max()
        .unwrap_or(1)
        .max(1) as f32;

    let origin = camera.world_to_screen(rect, Pos2::new(rect.width() * 0.45, 90.0));
    let tile_w = 34.0 * camera.zoom;
    let tile_h = 18.0 * camera.zoom;

    let mut action = None;
    let mut tooltip: Option<String> = None;
    let mut hovering = false;

    // Painter's algorithm: draw back-to-front (row + col ascending)
    for (idx, &nid) in ids.iter().enumerate() {
        let gx = (idx % cols) as f32;
        let gy = (idx / cols) as f32;
        let n = &graph.nodes[nid];

        let cx = origin.x + (gx - gy) * tile_w;
        let cy = origin.y + (gx + gy) * tile_h;

        let bw = (10.0 + (n.symbols.len().min(20) as f32 * 0.7)) * camera.zoom;
        let bh = bw * 0.52;
        let height = (14.0 + (n.loc as f32 / max_loc).sqrt() * 125.0) * camera.zoom;

        let hit_rect = Rect::from_min_max(
            Pos2::new(cx - bw, cy - height - bh),
            Pos2::new(cx + bw, cy + bh),
        );
        if !rect.intersects(hit_rect) {
            continue;
        }

        let is_hov = hover_pos.is_some_and(|p| hit_rect.contains(p));
        let is_sel = *selected_node == Some(nid);
        if is_hov {
            hovering = true;
            tooltip = Some(format!(
                "{}  •  {} LOC  •  {} syms  •  C={}",
                n.rel_path,
                n.loc,
                n.symbols.len(),
                n.complexity
            ));
        }

        let base = if is_sel || is_hov {
            palette.accent
        } else if n.unsafe_count > 0 {
            palette.error
        } else if git_heatmap
            .get(&n.rel_path)
            .is_some_and(|s| s.status != GitFileStatus::Unchanged)
        {
            palette.warning
        } else {
            bucket_color(&n.crate_name, palette)
        };

        let top_col = shade_color(base, 1.18);
        let left_col = shade_color(base, 0.78);
        let right_col = shade_color(base, 0.58);

        // Isometric vertices
        let top_n = Pos2::new(cx, cy - height - bh);
        let top_e = Pos2::new(cx + bw, cy - height);
        let top_s = Pos2::new(cx, cy - height + bh);
        let top_w = Pos2::new(cx - bw, cy - height);
        let bot_e = Pos2::new(cx + bw, cy);
        let bot_s = Pos2::new(cx, cy + bh);
        let bot_w = Pos2::new(cx - bw, cy);

        // Left face
        painter.add(Shape::convex_polygon(
            vec![top_w, top_s, bot_s, bot_w],
            left_col,
            Stroke::new(0.6_f32, palette.canvas_bg),
        ));
        // Right face
        painter.add(Shape::convex_polygon(
            vec![top_s, top_e, bot_e, bot_s],
            right_col,
            Stroke::new(0.6_f32, palette.canvas_bg),
        ));
        // Roof
        painter.add(Shape::convex_polygon(
            vec![top_n, top_e, top_s, top_w],
            top_col,
            Stroke::new(
                if is_sel { 1.6_f32 } else { 0.6_f32 },
                if is_sel {
                    palette.text_primary
                } else {
                    palette.canvas_bg
                },
            ),
        ));

        if click_pos.is_some_and(|p| hit_rect.contains(p)) {
            *selected_node = Some(nid);
            action = Some(CanvasAction::SelectNode(nid));
        }
        if dbl_click_pos.is_some_and(|p| hit_rect.contains(p)) {
            action = Some(CanvasAction::OpenInEditor {
                path: n.file_path.clone(),
                line: 1,
            });
        }
    }

    let city_legend = if graph.has_rust_cargo {
        "CODE CITY 2.5D  •  Height = LOC  •  Footprint = Symbols  •  Red = unsafe  •  Amber = Git modified"
    } else {
        "CODE CITY 2.5D  •  Height = LOC  •  Footprint = Symbols  •  Amber = Git modified"
    };
    painter.text(
        Pos2::new(rect.min.x + 18.0, rect.min.y + 18.0),
        Align2::LEFT_CENTER,
        city_legend,
        FontId::new(11.5, FontFamily::Proportional),
        palette.text_secondary,
    );

    if let (Some(tip), Some(hp)) = (tooltip, hover_pos) {
        draw_hover_tooltip(&painter, rect, hp, &tip, palette);
    }
    if hovering {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}

// ---------------------------------------------------------------------------
// 9. Hotspot Quadrant (Churn / Coupling vs. Complexity Scatter Plot)
// ---------------------------------------------------------------------------
fn show_hotspot_quadrant_view(
    ui: &mut Ui,
    rect: Rect,
    response: &egui::Response,
    graph: &ProjectGraph,
    selected_node: &mut Option<usize>,
    git_heatmap: &HashMap<String, FileDiffStats>,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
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

    let plot = Rect::from_min_max(
        Pos2::new(rect.min.x + 68.0, rect.min.y + 48.0),
        Pos2::new(rect.max.x - 32.0, rect.max.y - 54.0),
    );
    if plot.width() < 120.0 || plot.height() < 120.0 {
        return None;
    }

    let has_git_churn = git_heatmap.values().any(|s| s.added + s.deleted > 0);
    let y_value = |nid: usize| -> usize {
        let n = &graph.nodes[nid];
        if has_git_churn {
            git_heatmap
                .get(&n.rel_path)
                .map(|s| s.added + s.deleted)
                .unwrap_or(0)
        } else {
            graph.incoming_edges(nid).len() + graph.outgoing_edges(nid).len()
        }
    };

    let max_x = graph
        .nodes
        .iter()
        .map(|n| n.complexity)
        .max()
        .unwrap_or(1)
        .max(10) as f32;
    let max_y = (0..graph.nodes.len())
        .map(y_value)
        .max()
        .unwrap_or(1)
        .max(5) as f32;
    let max_loc = graph.nodes.iter().map(|n| n.loc).max().unwrap_or(1).max(1) as f32;

    // Background & Danger Zone (top-right quadrant)
    painter.rect_filled(plot, CornerRadius::same(6), palette.panel_bg);
    let mid_x = plot.center().x;
    let mid_y = plot.center().y;
    let danger_rect =
        Rect::from_min_max(Pos2::new(mid_x, plot.min.y), Pos2::new(plot.max.x, mid_y));
    painter.rect_filled(
        danger_rect,
        CornerRadius::same(4),
        Color32::from_rgba_unmultiplied(
            palette.error.r(),
            palette.error.g(),
            palette.error.b(),
            26,
        ),
    );
    painter.line_segment(
        [Pos2::new(mid_x, plot.min.y), Pos2::new(mid_x, plot.max.y)],
        Stroke::new(1.0_f32, palette.border_strong),
    );
    painter.line_segment(
        [Pos2::new(plot.min.x, mid_y), Pos2::new(plot.max.x, mid_y)],
        Stroke::new(1.0_f32, palette.border_strong),
    );
    painter.rect_stroke(
        plot,
        CornerRadius::same(6),
        Stroke::new(1.2_f32, palette.border),
        StrokeKind::Inside,
    );

    // Quadrant Labels
    painter.text(
        Pos2::new(plot.max.x - 10.0, plot.min.y + 14.0),
        Align2::RIGHT_CENTER,
        "REFACTOR HOTSPOTS (HIGH COMPLEXITY + HIGH ACTIVITY)",
        FontId::new(10.5, FontFamily::Proportional),
        palette.error,
    );
    painter.text(
        Pos2::new(plot.min.x + 10.0, plot.max.y - 14.0),
        Align2::LEFT_CENTER,
        "STABLE & SIMPLE",
        FontId::new(10.5, FontFamily::Proportional),
        palette.success,
    );
    painter.text(
        Pos2::new(plot.center().x, plot.max.y + 24.0),
        Align2::CENTER_CENTER,
        "Cyclomatic Complexity  →",
        FontId::new(11.5, FontFamily::Proportional),
        palette.text_secondary,
    );
    painter.text(
        Pos2::new(rect.min.x + 16.0, plot.min.y - 18.0),
        Align2::LEFT_CENTER,
        if has_git_churn {
            "↑ Git Churn (lines added + deleted)  •  Bubble size = LOC"
        } else {
            "↑ Coupling (Fan-In + Fan-Out)  •  Bubble size = LOC"
        },
        FontId::new(11.5, FontFamily::Proportional),
        palette.text_secondary,
    );

    let mut action = None;
    let mut tooltip: Option<String> = None;
    let mut hovering = false;

    for n in graph.nodes.iter().take(600) {
        let yv = y_value(n.id) as f32;
        let nx = (n.complexity as f32 / max_x).clamp(0.0, 1.0);
        let ny = (yv / max_y).clamp(0.0, 1.0);
        let px = plot.min.x + 14.0 + nx * (plot.width() - 28.0);
        let py = plot.max.y - 14.0 - ny * (plot.height() - 28.0);
        let pos = Pos2::new(px, py);
        let rad = 5.0 + (n.loc as f32 / max_loc).sqrt() * 14.0;

        let is_hov = hover_pos.is_some_and(|p| p.distance(pos) <= rad + 2.0);
        let is_sel = *selected_node == Some(n.id);
        if is_hov {
            hovering = true;
            tooltip = Some(format!(
                "{}  •  C={}  •  {}={}  •  {} LOC",
                n.rel_path,
                n.complexity,
                if has_git_churn { "Churn" } else { "Coupling" },
                yv as usize,
                n.loc
            ));
        }
        let col = if nx > 0.5 && ny > 0.5 {
            palette.error
        } else if nx > 0.5 || ny > 0.5 {
            palette.warning
        } else {
            palette.accent
        };
        painter.circle_filled(
            pos,
            rad,
            Color32::from_rgba_unmultiplied(
                col.r(),
                col.g(),
                col.b(),
                if is_hov || is_sel { 235 } else { 150 },
            ),
        );
        if is_sel || is_hov {
            painter.circle_stroke(pos, rad + 1.5, Stroke::new(1.8_f32, palette.text_primary));
        }

        if click_pos.is_some_and(|p| p.distance(pos) <= rad + 2.0) {
            *selected_node = Some(n.id);
            action = Some(CanvasAction::SelectNode(n.id));
        }
        if dbl_click_pos.is_some_and(|p| p.distance(pos) <= rad + 2.0) {
            action = Some(CanvasAction::OpenInEditor {
                path: n.file_path.clone(),
                line: 1,
            });
        }
    }

    if let (Some(tip), Some(hp)) = (tooltip, hover_pos) {
        draw_hover_tooltip(&painter, rect, hp, &tip, palette);
    }
    if hovering {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    action
}

// ---------------------------------------------------------------------------
// 10. Architecture Health Ledger (Sortable Table)
// ---------------------------------------------------------------------------
fn show_health_ledger_view(
    ui: &mut Ui,
    graph: &ProjectGraph,
    selected_node: &mut Option<usize>,
    state: &mut AltViewsState,
    git_heatmap: &HashMap<String, FileDiffStats>,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    let mut action = None;

    Frame::new()
        .fill(palette.canvas_bg)
        .inner_margin(14.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                section_kicker(ui, "ARCHITECTURE HEALTH LEDGER", palette);
                ui.add_space(12.0);
                ui.add(
                    egui::TextEdit::singleline(&mut state.ledger_filter)
                        .hint_text("Filter by file or crate...")
                        .desired_width(260.0),
                );
                ui.label(
                    RichText::new(format!("{} files", graph.nodes.len()))
                        .small()
                        .color(palette.text_muted),
                );
            });
            ui.add_space(8.0);

            // Column headers
            let headers = [
                ("File", 0usize, 260.0f32),
                ("LOC", 1, 64.0),
                ("Complx", 2, 68.0),
                ("Fan-In", 3, 62.0),
                ("Fan-Out", 4, 68.0),
                ("Unsafe", 5, 62.0),
                ("Pub %", 6, 60.0),
                ("Git Δ", 7, 64.0),
            ];
            Frame::new()
                .fill(palette.panel_bg)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (title, col_id, w) in headers {
                            let arrow = if state.ledger_sort_col == col_id {
                                if state.ledger_sort_desc {
                                    " ▼"
                                } else {
                                    " ▲"
                                }
                            } else {
                                ""
                            };
                            if ui
                                .add_sized(
                                    Vec2::new(w, 20.0),
                                    egui::Button::new(
                                        RichText::new(format!("{title}{arrow}"))
                                            .strong()
                                            .size(11.5),
                                    )
                                    .frame(false),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                if state.ledger_sort_col == col_id {
                                    state.ledger_sort_desc = !state.ledger_sort_desc;
                                } else {
                                    state.ledger_sort_col = col_id;
                                    state.ledger_sort_desc = true;
                                }
                            }
                        }
                        ui.label(RichText::new("Actions").strong().size(11.5));
                    });
                });
            ui.add_space(4.0);

            let q = state.ledger_filter.to_lowercase();
            struct LedgerRow {
                nid: usize,
                loc: usize,
                comp: usize,
                fin: usize,
                fout: usize,
                uns: usize,
                pub_pct: usize,
                churn: usize,
            }
            let mut rows: Vec<LedgerRow> = graph
                .nodes
                .iter()
                .filter(|n| {
                    q.is_empty()
                        || n.rel_path.to_lowercase().contains(&q)
                        || n.crate_name.to_lowercase().contains(&q)
                })
                .map(|n| {
                    let fin = graph.incoming_edges(n.id).len();
                    let fout = graph.outgoing_edges(n.id).len();
                    let pub_pct = if n.symbols.is_empty() {
                        0
                    } else {
                        (n.symbols.iter().filter(|s| s.is_pub).count() * 100) / n.symbols.len()
                    };
                    let churn = git_heatmap
                        .get(&n.rel_path)
                        .map(|s| s.added + s.deleted)
                        .unwrap_or(0);
                    LedgerRow {
                        nid: n.id,
                        loc: n.loc,
                        comp: n.complexity,
                        fin,
                        fout,
                        uns: n.unsafe_count,
                        pub_pct,
                        churn,
                    }
                })
                .collect();

            rows.sort_by(|a, b| {
                let ord = match state.ledger_sort_col {
                    0 => graph.nodes[a.nid]
                        .rel_path
                        .cmp(&graph.nodes[b.nid].rel_path),
                    1 => a.loc.cmp(&b.loc),
                    2 => a.comp.cmp(&b.comp),
                    3 => a.fin.cmp(&b.fin),
                    4 => a.fout.cmp(&b.fout),
                    5 => a.uns.cmp(&b.uns),
                    6 => a.pub_pct.cmp(&b.pub_pct),
                    _ => a.churn.cmp(&b.churn),
                };
                if state.ledger_sort_desc {
                    ord.reverse()
                } else {
                    ord
                }
            });

            egui::ScrollArea::both()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (idx, row) in rows.iter().take(250).enumerate() {
                        let LedgerRow {
                            nid,
                            loc,
                            comp,
                            fin,
                            fout,
                            uns,
                            pub_pct,
                            churn,
                        } = *row;
                        let n = &graph.nodes[nid];
                        let is_row_selected = *selected_node == Some(nid);
                        let row_bg = if is_row_selected {
                            palette.accent_soft
                        } else if idx % 2 == 1 {
                            palette.panel_bg
                        } else {
                            Color32::TRANSPARENT
                        };
                        Frame::new()
                            .fill(row_bg)
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_sized(
                                            Vec2::new(260.0, 18.0),
                                            egui::Label::new(
                                                RichText::new(truncate(&n.rel_path, 34))
                                                    .monospace()
                                                    .size(11.5)
                                                    .color(if n.kind == NodeKind::Entry {
                                                        palette.entry_color
                                                    } else {
                                                        palette.text_primary
                                                    }),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(&n.rel_path)
                                        .clicked()
                                    {
                                        *selected_node = Some(nid);
                                        action = Some(CanvasAction::SelectNode(nid));
                                    }
                                    ui.add_sized(
                                        Vec2::new(64.0, 18.0),
                                        egui::Label::new(
                                            RichText::new(loc.to_string()).monospace().size(11.5),
                                        ),
                                    );
                                    ui.add_sized(
                                        Vec2::new(68.0, 18.0),
                                        egui::Label::new(
                                            RichText::new(comp.to_string())
                                                .monospace()
                                                .size(11.5)
                                                .color(if comp >= 25 {
                                                    palette.error
                                                } else if comp >= 12 {
                                                    palette.warning
                                                } else {
                                                    palette.text_primary
                                                }),
                                        ),
                                    );
                                    ui.add_sized(
                                        Vec2::new(62.0, 18.0),
                                        egui::Label::new(
                                            RichText::new(fin.to_string()).monospace().size(11.5),
                                        ),
                                    );
                                    ui.add_sized(
                                        Vec2::new(68.0, 18.0),
                                        egui::Label::new(
                                            RichText::new(fout.to_string()).monospace().size(11.5),
                                        ),
                                    );
                                    ui.add_sized(
                                        Vec2::new(62.0, 18.0),
                                        egui::Label::new(
                                            RichText::new(if n.language == SourceLanguage::Rust {
                                                uns.to_string()
                                            } else {
                                                "—".to_owned()
                                            })
                                            .monospace()
                                            .size(11.5)
                                            .color(if uns > 0 {
                                                palette.error
                                            } else {
                                                palette.text_muted
                                            }),
                                        ),
                                    );
                                    ui.add_sized(
                                        Vec2::new(60.0, 18.0),
                                        egui::Label::new(
                                            RichText::new(format!("{pub_pct}%"))
                                                .monospace()
                                                .size(11.5),
                                        ),
                                    );
                                    ui.add_sized(
                                        Vec2::new(64.0, 18.0),
                                        egui::Label::new(
                                            RichText::new(if churn > 0 {
                                                format!("±{churn}")
                                            } else {
                                                "—".to_owned()
                                            })
                                            .monospace()
                                            .size(11.5)
                                            .color(
                                                if churn > 0 {
                                                    palette.warning
                                                } else {
                                                    palette.text_muted
                                                },
                                            ),
                                        ),
                                    );
                                    if is_row_selected {
                                        if ui
                                            .small_button("Code")
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            action = Some(CanvasAction::OpenInEditor {
                                                path: n.file_path.clone(),
                                                line: 1,
                                            });
                                        }
                                        if ui
                                            .small_button("1 Layer")
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            action = Some(
                                                CanvasAction::IncrementalIsolateOneLayer(nid),
                                            );
                                        }
                                    } else {
                                        ui.label(
                                            RichText::new("Select row…")
                                                .small()
                                                .color(palette.text_muted),
                                        );
                                    }
                                });
                            });
                    }
                });
        });

    action
}

// ---------------------------------------------------------------------------
// 11. Public API Surface Explorer (Interactive Contract Outline)
// ---------------------------------------------------------------------------
fn show_api_surface_view(
    ui: &mut Ui,
    graph: &ProjectGraph,
    selected_node: &mut Option<usize>,
    state: &mut AltViewsState,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    let mut action = None;

    Frame::new()
        .fill(palette.canvas_bg)
        .inner_margin(14.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                section_kicker(ui, "PUBLIC API SURFACE (LIVE CONTRACT)", palette);
                ui.add_space(12.0);
                ui.add(
                    egui::TextEdit::singleline(&mut state.api_filter)
                        .hint_text("Filter pub structs, traits, fns...")
                        .desired_width(260.0),
                );
            });
            ui.add_space(6.0);
            ui.separator();

            let q = state.api_filter.to_lowercase();
            let mut by_crate: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
            for n in &graph.nodes {
                if n.symbols.iter().any(|s| s.is_pub) {
                    by_crate
                        .entry(n.crate_name.as_str())
                        .or_default()
                        .push(n.id);
                }
            }

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let mut shown_syms = 0usize;
                    for (crate_name, node_ids) in by_crate {
                        if let Some(cf) = &state.api_crate_filter
                            && cf != crate_name
                        {
                            continue;
                        }
                        let prefix = if graph.has_rust_cargo { "crate::" } else { "pkg::" };
                        let unit_word = if graph.has_rust_cargo { "modules" } else { "files" };
                        egui::CollapsingHeader::new(
                            RichText::new(format!(
                                "{prefix}{crate_name}  ({} {unit_word} with pub API)",
                                node_ids.len()
                            ))
                            .strong()
                            .color(palette.entry_color),
                        )
                        .id_salt(("api_crate", crate_name))
                        .default_open(true)
                        .show(ui, |ui| {
                            for nid in node_ids {
                                if shown_syms >= 400 {
                                    break;
                                }
                                let n = &graph.nodes[nid];
                                let pub_syms: Vec<_> = n
                                    .symbols
                                    .iter()
                                    .filter(|s| s.is_pub)
                                    .filter(|s| {
                                        q.is_empty()
                                            || s.name.to_lowercase().contains(&q)
                                            || n.rel_path.to_lowercase().contains(&q)
                                    })
                                    .collect();
                                if pub_syms.is_empty() {
                                    continue;
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "pub mod {}  ({})",
                                        n.module_path, n.rel_path
                                    ))
                                    .monospace()
                                    .size(11.5)
                                    .color(palette.text_secondary),
                                );
                                for sym in pub_syms {
                                    shown_syms += 1;
                                    ui.horizontal(|ui| {
                                        ui.add_space(14.0);
                                        badge_pill(
                                            ui,
                                            sym.kind.badge(),
                                            palette.accent,
                                            palette.accent_soft,
                                            None,
                                        );
                                        if ui
                                            .add(
                                                egui::Label::new(
                                                    RichText::new(format!("pub {}", sym.name))
                                                        .monospace()
                                                        .size(12.0)
                                                        .color(palette.text_primary),
                                                )
                                                .sense(Sense::click()),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            *selected_node = Some(nid);
                                            action = Some(CanvasAction::OpenInEditor {
                                                path: n.file_path.clone(),
                                                line: sym.line,
                                            });
                                        }
                                        ui.label(
                                            RichText::new(format!(":{}", sym.line))
                                                .monospace()
                                                .small()
                                                .color(palette.text_muted),
                                        );
                                    });
                                }
                                ui.add_space(6.0);
                            }
                        });
                    }
                });
        });

    action
}

// ---------------------------------------------------------------------------
// 12. File & Module Dossier (Plain-English Architecture Brief)
// ---------------------------------------------------------------------------
fn show_dossier_view(
    ui: &mut Ui,
    graph: &ProjectGraph,
    selected_node: &mut Option<usize>,
    audit: &GraphAudit,
    git_heatmap: &HashMap<String, FileDiffStats>,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    let mut action = None;
    let target_id = selected_node
        .or_else(|| {
            graph
                .nodes
                .iter()
                .find(|n| n.kind == NodeKind::Entry)
                .map(|n| n.id)
        })
        .or_else(|| graph.nodes.first().map(|n| n.id));

    let nid = target_id?;
    let n = &graph.nodes[nid];
    let inc = graph.incoming_edges(nid);
    let out = graph.outgoing_edges(nid);
    let pub_count = n.symbols.iter().filter(|s| s.is_pub).count();
    let type_count = n
        .symbols
        .iter()
        .filter(|s| {
            matches!(
                s.kind,
                SymbolKind::Struct | SymbolKind::Enum | SymbolKind::Trait | SymbolKind::TypeAlias
            )
        })
        .count();
    let fn_count = n
        .symbols
        .iter()
        .filter(|s| matches!(s.kind, SymbolKind::Function))
        .count();
    let ffi_count = inc
        .iter()
        .chain(out.iter())
        .filter(|e| e.kind == EdgeKind::FfiBinding)
        .count();
    let is_rust = n.language == SourceLanguage::Rust;
    let lang_label = n.language.label();
    let container_kind = if is_rust { "crate" } else { "package" };
    let unit_kind = if is_rust { "module" } else { "file" };
    let in_cycle = audit.cyclic_nodes.contains(&nid);
    let is_orphan = audit.orphan_nodes.contains(&nid);
    let git_stat = git_heatmap.get(&n.rel_path);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            Frame::new()
                .fill(palette.canvas_bg)
                .inner_margin(20.0)
                .show(ui, |ui| {
                    section_kicker(ui, "PLAIN-ENGLISH FILE DOSSIER", palette);
                    ui.add_space(4.0);
                    ui.label(RichText::new(&n.rel_path).size(20.0).strong().color(palette.text_primary));
                    let subtitle = if is_rust {
                        format!("{lang_label}  •  crate::{}  •  module {}", n.crate_name, n.module_path)
                    } else {
                        format!("{lang_label}  •  package {}  •  {}", n.crate_name, n.module_path)
                    };
                    ui.label(
                        RichText::new(subtitle)
                            .monospace()
                            .color(palette.text_secondary),
                    );
                    ui.add_space(12.0);

                    // Plain-English narrative card tailored to the file's language
                    let role = if n.kind == NodeKind::Entry {
                        "serves as an entry point"
                    } else if inc.len() >= 5 {
                        "acts as a heavily shared core dependency"
                    } else if out.len() >= 5 {
                        "acts as a high-level orchestrator"
                    } else if is_rust {
                        "is a focused internal module"
                    } else {
                        "is a focused source file"
                    };
                    let mut lang_note = match n.language {
                        SourceLanguage::Rust => {
                            if n.unsafe_count > 0 {
                                format!(
                                    "Contains {} unsafe block(s) requiring careful review.",
                                    n.unsafe_count
                                )
                            } else {
                                "100% safe Rust (0 unsafe blocks).".to_owned()
                            }
                        }
                        SourceLanguage::C | SourceLanguage::Cpp => {
                            let is_header = n
                                .rel_path
                                .rsplit('.')
                                .next()
                                .is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "h" | "hpp" | "hh" | "hxx"));
                            if is_header {
                                format!("Native {lang_label} header file declaring interfaces and symbols.")
                            } else {
                                format!("Native {lang_label} implementation file.")
                            }
                        }
                        _ => format!("Written in {lang_label}."),
                    };
                    if ffi_count > 0 {
                        lang_note.push_str(&format!(
                            " Bridges {ffi_count} cross-language FFI binding edge(s)."
                        ));
                    }
                    let narrative = format!(
                        "This {lang_label} file {role} in {container_kind} `{}` ({} LOC). It defines {} types/interfaces and {} functions ({} public/exported), depends on {} {unit_kind}(s), and is imported by {} caller(s). {}",
                        n.crate_name, n.loc, type_count, fn_count, pub_count, out.len(), inc.len(), lang_note
                    );
                    Frame::new()
                        .fill(palette.panel_bg)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(14.0)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.label(RichText::new(narrative).size(13.5).color(palette.text_primary));
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                badge_pill(
                                    ui,
                                    &lang_label.to_ascii_uppercase(),
                                    palette.accent,
                                    palette.accent_soft,
                                    None,
                                );
                                if ffi_count > 0 {
                                    badge_pill(
                                        ui,
                                        &format!("FFI BRIDGE ({ffi_count})"),
                                        palette.warning,
                                        palette.elevated_bg,
                                        Some(palette.warning),
                                    );
                                }
                                if in_cycle {
                                    badge_pill(ui, "CIRCULAR DEP", palette.error, palette.elevated_bg, Some(palette.error));
                                }
                                if is_orphan {
                                    badge_pill(ui, "UNUSED / ORPHAN", palette.warning, palette.elevated_bg, Some(palette.warning));
                                }
                                if n.complexity >= 20 {
                                    badge_pill(ui, "HIGH COMPLEXITY", palette.warning, palette.elevated_bg, Some(palette.warning));
                                } else {
                                    badge_pill(ui, "CLEAN COMPLEXITY", palette.success, palette.elevated_bg, Some(palette.success));
                                }
                                if let Some(gs) = git_stat
                                    && gs.status != GitFileStatus::Unchanged
                                {
                                    badge_pill(
                                        ui,
                                        &format!("GIT +{} / -{}", gs.added, gs.deleted),
                                        palette.accent,
                                        palette.accent_soft,
                                        None,
                                    );
                                }
                            });
                        });

                    ui.add_space(12.0);
                    ui.columns(4, |cols| {
                        dossier_stat_tile(&mut cols[0], "LINES OF CODE", &n.loc.to_string(), palette.text_primary, palette);
                        dossier_stat_tile(&mut cols[1], "COMPLEXITY", &n.complexity.to_string(), if n.complexity >= 20 { palette.warning } else { palette.fn_color }, palette);
                        dossier_stat_tile(&mut cols[2], "CALLERS (FAN-IN)", &inc.len().to_string(), palette.crate_color, palette);
                        dossier_stat_tile(&mut cols[3], "DEPS (FAN-OUT)", &out.len().to_string(), palette.accent, palette);
                    });

                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Open in Built-in Editor").on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            action = Some(CanvasAction::OpenInEditor {
                                path: n.file_path.clone(),
                                line: 1,
                            });
                        }
                        if ui
                            .button(RichText::new("Go 1 Layer Deep (Incremental)").color(palette.accent))
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            action = Some(CanvasAction::IncrementalIsolateOneLayer(nid));
                        }
                        if ui.button("View Git History").on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            action = Some(CanvasAction::ViewGitHistory(n.rel_path.clone()));
                        }
                    });

                    ui.add_space(14.0);
                    ui.columns(2, |cols| {
                        cols[0].vertical(|ui| {
                            section_kicker(ui, &format!("IMPORTED BY ({})", inc.len()), palette);
                            ui.add_space(4.0);
                            if inc.is_empty() {
                                ui.label(RichText::new("No direct callers.").small().color(palette.text_muted));
                            } else {
                                for e in inc.iter().take(15) {
                                    if let Some(cn) = graph.node_by_id(e.from) {
                                        let label = if e.kind == EdgeKind::FfiBinding {
                                            format!("[FFI] {}", cn.rel_path)
                                        } else {
                                            cn.rel_path.clone()
                                        };
                                        if ui
                                            .link(RichText::new(label).monospace().size(11.5))
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            *selected_node = Some(cn.id);
                                            action = Some(CanvasAction::SelectNode(cn.id));
                                        }
                                    }
                                }
                            }
                        });
                        cols[1].vertical(|ui| {
                            section_kicker(ui, &format!("DEPENDS ON ({})", out.len()), palette);
                            ui.add_space(4.0);
                            if out.is_empty() {
                                ui.label(RichText::new("No outgoing imports or bindings.").small().color(palette.text_muted));
                            } else {
                                for e in out.iter().take(15) {
                                    if let Some(tn) = graph.node_by_id(e.to) {
                                        let label = if e.kind == EdgeKind::FfiBinding {
                                            format!("[FFI] {}", tn.rel_path)
                                        } else {
                                            tn.rel_path.clone()
                                        };
                                        if ui
                                            .link(RichText::new(label).monospace().size(11.5))
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            *selected_node = Some(tn.id);
                                            action = Some(CanvasAction::SelectNode(tn.id));
                                        }
                                    }
                                }
                            }
                        });
                    });

                    ui.add_space(12.0);
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.label(
                            RichText::new("Tip: Click any file in the Project Explorer or links above to switch the Dossier target.")
                                .small()
                                .color(palette.text_muted),
                        );
                    });
                });
        });

    action
}

// ---------------------------------------------------------------------------
// Geometry & Color Helpers
// ---------------------------------------------------------------------------
fn folder_bucket(rel_path: &str) -> String {
    let mut parts = rel_path.split('/');
    match (parts.next(), parts.next()) {
        (Some(a), Some(b)) if b.contains('.') => a.to_owned(),
        (Some(a), Some(b)) => format!("{a}/{b}"),
        (Some(a), None) => a.to_owned(),
        _ => "root".to_owned(),
    }
}

fn short_filename(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn cubic_bezier(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let mt = 1.0 - t;
    let mt2 = mt * mt;
    let t2 = t * t;
    Pos2::new(
        mt2 * mt * p0.x + 3.0 * mt2 * t * p1.x + 3.0 * mt * t2 * p2.x + t2 * t * p3.x,
        mt2 * mt * p0.y + 3.0 * mt2 * t * p1.y + 3.0 * mt * t2 * p2.y + t2 * t * p3.y,
    )
}

fn bucket_color(name: &str, palette: &ThemePalette) -> Color32 {
    let hash: usize = name.bytes().fold(0usize, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(b as usize)
    });
    let swatches = [
        palette.accent,
        palette.crate_color,
        palette.fn_color,
        palette.struct_color,
        palette.trait_color,
        palette.entry_color,
    ];
    swatches[hash % swatches.len()]
}

fn shade_color(c: Color32, factor: f32) -> Color32 {
    Color32::from_rgb(
        (c.r() as f32 * factor).clamp(0.0, 255.0) as u8,
        (c.g() as f32 * factor).clamp(0.0, 255.0) as u8,
        (c.b() as f32 * factor).clamp(0.0, 255.0) as u8,
    )
}

#[allow(clippy::too_many_arguments)]
fn draw_ring_sector(
    painter: &egui::Painter,
    center: Pos2,
    inner_r: f32,
    outer_r: f32,
    start_a: f32,
    end_a: f32,
    fill: Color32,
    stroke_col: Color32,
) {
    let segs = (((end_a - start_a) * 14.0).ceil() as usize).clamp(3, 36);
    let mut mesh = egui::Mesh::default();
    for i in 0..=segs {
        let a = start_a + (end_a - start_a) * (i as f32 / segs as f32) - FRAC_PI_2;
        let (s, c) = a.sin_cos();
        let p_in = center + Vec2::new(c, s) * inner_r;
        let p_out = center + Vec2::new(c, s) * outer_r;
        mesh.colored_vertex(p_in, fill);
        mesh.colored_vertex(p_out, fill);
        if i > 0 {
            let base = (i as u32 - 1) * 2;
            mesh.add_triangle(base, base + 1, base + 3);
            mesh.add_triangle(base, base + 3, base + 2);
        }
    }
    painter.add(Shape::mesh(mesh));
    // Radial divider line
    let (s0, c0) = (start_a - FRAC_PI_2).sin_cos();
    painter.line_segment(
        [
            center + Vec2::new(c0, s0) * inner_r,
            center + Vec2::new(c0, s0) * outer_r,
        ],
        Stroke::new(1.0_f32, stroke_col),
    );
}

fn draw_empty_banner(painter: &egui::Painter, rect: Rect, msg: &str, palette: &ThemePalette) {
    let card = Rect::from_center_size(rect.center(), Vec2::new(rect.width().min(540.0), 86.0));
    painter.rect_filled(card, CornerRadius::same(10), palette.panel_bg);
    painter.rect_stroke(
        card,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, palette.border),
        StrokeKind::Inside,
    );
    painter.text(
        card.center(),
        Align2::CENTER_CENTER,
        msg,
        FontId::new(12.5, FontFamily::Proportional),
        palette.text_secondary,
    );
}

fn dossier_stat_tile(
    ui: &mut Ui,
    label: &str,
    value: &str,
    val_color: Color32,
    palette: &ThemePalette,
) {
    Frame::new()
        .fill(palette.panel_bg)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(label)
                    .size(10.0)
                    .strong()
                    .color(palette.text_muted),
            );
            ui.label(RichText::new(value).size(18.0).strong().color(val_color));
        });
}

fn draw_hover_tooltip(
    painter: &egui::Painter,
    bounds: Rect,
    pos: Pos2,
    text: &str,
    palette: &ThemePalette,
) {
    let est_w = (text.chars().count() as f32 * 7.2 + 20.0).clamp(120.0, 440.0);
    let h = 28.0;
    let x = (pos.x + 14.0)
        .min(bounds.max.x - est_w - 8.0)
        .max(bounds.min.x + 8.0);
    let y = (pos.y - 34.0).max(bounds.min.y + 8.0);
    let r = Rect::from_min_size(Pos2::new(x, y), Vec2::new(est_w, h));
    painter.rect_filled(r, CornerRadius::same(6), palette.elevated_bg);
    painter.rect_stroke(
        r,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, palette.accent),
        StrokeKind::Inside,
    );
    painter.with_clip_rect(r).text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::new(11.0, FontFamily::Monospace),
        palette.text_primary,
    );
}
