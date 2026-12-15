use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};

use crate::cargo_diag::{CargoDiagnostic, DiagLevel};
use crate::config::{AppSettings, CanvasGridStyle, EdgeStyle};
use crate::git::{FileDiffStats, GitFileStatus, PrDiffSummary};
use crate::graph::{BlastRadius, EdgeKind, GraphAudit, NodeKind, ProjectGraph};
use crate::theme::ThemePalette;
use crate::ui::graph_views::{AltViewsState, GraphViewMode, show_alt_graph_view};

#[derive(Debug, Clone, Default)]
pub struct IncrementalExplorerState {
    pub active: bool,
    pub visible_nodes: HashSet<usize>,
    pub history: Vec<HashSet<usize>>,
    pub saved_positions: HashMap<usize, Pos2>,
    pub return_view_mode: Option<GraphViewMode>,
    pub center_node: Option<usize>,
    pub depth_steps: usize,
    pub label: String,
}

impl IncrementalExplorerState {
    /// Replaces everything on canvas with `node_id` + its direct 1-layer connections
    /// and arranges callers (left), selected node (center), and callees (right).
    pub fn focus_node_one_layer(
        &mut self,
        graph: &mut ProjectGraph,
        node_id: usize,
        card_w: f32,
    ) {
        if self.active && !self.visible_nodes.is_empty() {
            self.history.push(self.visible_nodes.clone());
            if self.history.len() > 25 {
                self.history.remove(0);
            }
        }
        let callers: Vec<usize> = graph
            .incoming_edges(node_id)
            .into_iter()
            .map(|e| e.from)
            .filter(|&id| id != node_id)
            .take(24)
            .collect();
        let callees: Vec<usize> = graph
            .outgoing_edges(node_id)
            .into_iter()
            .map(|e| e.to)
            .filter(|&id| id != node_id && !callers.contains(&id))
            .take(24)
            .collect();

        let mut vis = HashSet::new();
        vis.insert(node_id);
        vis.extend(&callers);
        vis.extend(&callees);

        // Save original positions before repositioning so exiting restores the full layout
        let col_gap = card_w + 130.0;
        let row_gap = 195.0;
        if let Some(center) = graph.nodes.get_mut(node_id) {
            self.saved_positions.entry(node_id).or_insert(center.pos);
            center.pos = Pos2::new(0.0, 0.0);
        }
        let caller_start_y = -((callers.len().saturating_sub(1)) as f32 * row_gap) * 0.5;
        for (i, &cid) in callers.iter().enumerate() {
            if let Some(n) = graph.nodes.get_mut(cid) {
                self.saved_positions.entry(cid).or_insert(n.pos);
                n.pos = Pos2::new(-col_gap, caller_start_y + i as f32 * row_gap);
            }
        }
        let callee_start_y = -((callees.len().saturating_sub(1)) as f32 * row_gap) * 0.5;
        for (i, &tid) in callees.iter().enumerate() {
            if let Some(n) = graph.nodes.get_mut(tid) {
                self.saved_positions.entry(tid).or_insert(n.pos);
                n.pos = Pos2::new(col_gap, callee_start_y + i as f32 * row_gap);
            }
        }

        self.active = true;
        self.visible_nodes = vis;
        self.center_node = Some(node_id);
        self.depth_steps = 1;
        self.label = graph
            .node_by_id(node_id)
            .map(|n| n.rel_path.clone())
            .unwrap_or_else(|| format!("Node #{node_id}"));
    }

    /// Isolates a crate's entry/root file(s) and expands 1 layer of direct connections.
    pub fn focus_crate_one_layer(
        &mut self,
        graph: &mut ProjectGraph,
        crate_name: &str,
        card_w: f32,
    ) -> Option<usize> {
        let entry_id = graph
            .nodes
            .iter()
            .find(|n| n.crate_name == crate_name && n.kind == NodeKind::Entry)
            .or_else(|| graph.nodes.iter().find(|n| n.crate_name == crate_name))
            .map(|n| n.id)?;
        self.focus_node_one_layer(graph, entry_id, card_w);
        self.label = format!("crate::{crate_name}");
        Some(entry_id)
    }

    /// Expands `node_id` by +1 layer while keeping existing visible nodes on canvas.
    pub fn expand_node_one_layer(
        &mut self,
        graph: &mut ProjectGraph,
        node_id: usize,
        include_in: bool,
        include_out: bool,
        card_w: f32,
    ) -> usize {
        if !self.active {
            self.focus_node_one_layer(graph, node_id, card_w);
            return self.visible_nodes.len().saturating_sub(1);
        }
        self.history.push(self.visible_nodes.clone());
        if self.history.len() > 25 {
            self.history.remove(0);
        }

        let base_pos = graph
            .node_by_id(node_id)
            .map(|n| n.pos)
            .unwrap_or(Pos2::ZERO);
        let col_gap = card_w + 130.0;
        let row_gap = 195.0;

        let mut new_in = Vec::new();
        if include_in {
            for e in graph.incoming_edges(node_id) {
                if !self.visible_nodes.contains(&e.from) && new_in.len() < 20 {
                    new_in.push(e.from);
                }
            }
        }
        let mut new_out = Vec::new();
        if include_out {
            for e in graph.outgoing_edges(node_id) {
                if !self.visible_nodes.contains(&e.to)
                    && !new_in.contains(&e.to)
                    && new_out.len() < 20
                {
                    new_out.push(e.to);
                }
            }
        }

        let start_in_y = base_pos.y - ((new_in.len().saturating_sub(1)) as f32 * row_gap) * 0.5;
        for (i, &nid) in new_in.iter().enumerate() {
            if let Some(n) = graph.nodes.get_mut(nid) {
                self.saved_positions.entry(nid).or_insert(n.pos);
                n.pos = Pos2::new(base_pos.x - col_gap, start_in_y + i as f32 * row_gap);
            }
            self.visible_nodes.insert(nid);
        }
        let start_out_y = base_pos.y - ((new_out.len().saturating_sub(1)) as f32 * row_gap) * 0.5;
        for (i, &nid) in new_out.iter().enumerate() {
            if let Some(n) = graph.nodes.get_mut(nid) {
                self.saved_positions.entry(nid).or_insert(n.pos);
                n.pos = Pos2::new(base_pos.x + col_gap, start_out_y + i as f32 * row_gap);
            }
            self.visible_nodes.insert(nid);
        }

        let added = new_in.len() + new_out.len();
        if added > 0 {
            self.depth_steps += 1;
        }
        added
    }

    pub fn step_back(&mut self) -> bool {
        if let Some(prev) = self.history.pop() {
            self.visible_nodes = prev;
            self.depth_steps = self.depth_steps.saturating_sub(1).max(1);
            true
        } else {
            false
        }
    }

    pub fn exit_and_restore(&mut self, graph: &mut ProjectGraph) -> Option<GraphViewMode> {
        for (nid, orig_pos) in self.saved_positions.drain() {
            if let Some(n) = graph.nodes.get_mut(nid) {
                n.pos = orig_pos;
            }
        }
        let prev_mode = self.return_view_mode.take();
        self.exit();
        prev_mode
    }

    pub fn exit(&mut self) {
        self.active = false;
        self.visible_nodes.clear();
        self.history.clear();
        self.saved_positions.clear();
        self.return_view_mode = None;
        self.center_node = None;
        self.depth_steps = 0;
        self.label.clear();
    }
}

#[derive(Debug, Clone, Default)]
pub struct PrBlastState {
    pub active: bool,
    pub summary: PrDiffSummary,
    pub pr_changed_nodes: HashSet<usize>,
    pub pr_added_nodes: HashSet<usize>,
    pub direct_base_nodes: HashSet<usize>,
    pub downstream_base_nodes: HashSet<usize>,
    pub visible_nodes: HashSet<usize>,
    pub saved_positions: HashMap<usize, Pos2>,
    pub symlink_edge_count: usize,
    pub direct_diff_edge_count: usize,
    pub dependency_edge_count: usize,
}

impl PrBlastState {
    /// Activates PR / Fork-PR Blast-Radius mode: clears unrelated files from view,
    /// isolates PR-changed/added nodes (highlighted in orange) alongside impacted
    /// base-branch files and symlink targets, and lays them out in 3 structural columns.
    pub fn activate(
        &mut self,
        graph: &mut ProjectGraph,
        summary: PrDiffSummary,
        card_w: f32,
    ) {
        if self.active {
            self.exit(graph);
        }

        let mut pr_changed = HashSet::new();
        let mut pr_added = HashSet::new();
        for (rel, stats) in &summary.changed_files {
            if let Some(&nid) = graph.rel_to_node.get(rel) {
                pr_changed.insert(nid);
                if stats.status == GitFileStatus::Added {
                    pr_added.insert(nid);
                }
            }
        }

        // 1-hop base-branch files directly connected to PR-changed files (callers, callees, symlinks)
        let mut direct_base = HashSet::new();
        for &pid in &pr_changed {
            for e in graph.incoming_edges(pid) {
                if !pr_changed.contains(&e.from) {
                    direct_base.insert(e.from);
                }
            }
            for e in graph.outgoing_edges(pid) {
                if !pr_changed.contains(&e.to) {
                    direct_base.insert(e.to);
                }
            }
        }

        // 2-hop cascading downstream base-branch files (callers & symlinks of direct base nodes)
        let mut downstream_base = HashSet::new();
        for &bid in &direct_base {
            for e in graph.incoming_edges(bid) {
                if !pr_changed.contains(&e.from)
                    && !direct_base.contains(&e.from)
                    && downstream_base.len() < 32
                {
                    downstream_base.insert(e.from);
                }
            }
            for e in graph.outgoing_edges(bid) {
                if e.kind == EdgeKind::Symlink
                    && !pr_changed.contains(&e.to)
                    && !direct_base.contains(&e.to)
                    && downstream_base.len() < 32
                {
                    downstream_base.insert(e.to);
                }
            }
        }

        let mut visible = HashSet::new();
        visible.extend(&pr_changed);
        visible.extend(&direct_base);
        visible.extend(&downstream_base);

        // Count edge categories within the visible blast-radius subgraph
        let mut symlink_edges = 0usize;
        let mut direct_diff_edges = 0usize;
        let mut dep_edges = 0usize;
        for e in &graph.edges {
            if !visible.contains(&e.from) || !visible.contains(&e.to) {
                continue;
            }
            if e.kind == EdgeKind::Symlink {
                symlink_edges += 1;
            } else if e.kind == EdgeKind::PrDiff
                || (pr_changed.contains(&e.from) && !pr_changed.contains(&e.to))
                || (!pr_changed.contains(&e.from) && pr_changed.contains(&e.to))
            {
                direct_diff_edges += 1;
            } else {
                dep_edges += 1;
            }
        }

        // Structural 3-column layout:
        // Left: PR-changed/added (orange) | Center: Direct base-branch impact | Right: Downstream cascade
        let col_gap = card_w + 150.0;
        let row_gap = 195.0;

        let mut pr_list: Vec<usize> = pr_changed.iter().copied().collect();
        pr_list.sort_by(|&a, &b| graph.nodes[a].rel_path.cmp(&graph.nodes[b].rel_path));
        let mut direct_list: Vec<usize> = direct_base.iter().copied().collect();
        direct_list.sort_by(|&a, &b| graph.nodes[a].rel_path.cmp(&graph.nodes[b].rel_path));
        let mut down_list: Vec<usize> = downstream_base.iter().copied().collect();
        down_list.sort_by(|&a, &b| graph.nodes[a].rel_path.cmp(&graph.nodes[b].rel_path));

        let mut place_col = |ids: &[usize], x: f32| {
            let start_y = -((ids.len().saturating_sub(1)) as f32 * row_gap) * 0.5;
            for (i, &nid) in ids.iter().enumerate() {
                if let Some(node) = graph.nodes.get_mut(nid) {
                    self.saved_positions.entry(nid).or_insert(node.pos);
                    node.pos = Pos2::new(x, start_y + i as f32 * row_gap);
                }
            }
        };

        if direct_list.is_empty() && down_list.is_empty() {
            place_col(&pr_list, 0.0);
        } else {
            place_col(&pr_list, -col_gap);
            place_col(&direct_list, 0.0);
            place_col(&down_list, col_gap);
        }

        self.active = true;
        self.summary = summary;
        self.pr_changed_nodes = pr_changed;
        self.pr_added_nodes = pr_added;
        self.direct_base_nodes = direct_base;
        self.downstream_base_nodes = downstream_base;
        self.visible_nodes = visible;
        self.symlink_edge_count = symlink_edges;
        self.direct_diff_edge_count = direct_diff_edges;
        self.dependency_edge_count = dep_edges;
    }

    pub fn exit(&mut self, graph: &mut ProjectGraph) {
        for (nid, orig_pos) in self.saved_positions.drain() {
            if let Some(node) = graph.nodes.get_mut(nid) {
                node.pos = orig_pos;
            }
        }
        self.active = false;
        self.pr_changed_nodes.clear();
        self.pr_added_nodes.clear();
        self.direct_base_nodes.clear();
        self.downstream_base_nodes.clear();
        self.visible_nodes.clear();
        self.symlink_edge_count = 0;
        self.direct_diff_edge_count = 0;
        self.dependency_edge_count = 0;
    }

    pub fn base_affected_count(&self) -> usize {
        self.direct_base_nodes.len() + self.downstream_base_nodes.len()
    }
}

#[derive(Debug, Clone, Default)]
pub struct GraphOverlayState {
    pub view_mode: GraphViewMode,
    pub alt_views: AltViewsState,
    pub incremental: IncrementalExplorerState,
    pub pr_blast: PrBlastState,
    pub blast_radius_active: bool,
    pub blast_radius: Option<BlastRadius>,
    pub git_heatmap_active: bool,
    pub audit_unsafe: bool,
    pub audit_complexity: bool,
    pub audit_cycles: bool,
    pub audit_orphans: bool,
    pub show_legend: bool,
}

#[derive(Debug, Clone)]
pub struct CanvasCamera {
    pub pan: Vec2,
    pub zoom: f32,
    pub target_pan: Option<Vec2>,
    pub target_zoom: Option<f32>,
}

impl Default for CanvasCamera {
    fn default() -> Self {
        Self {
            pan: Vec2::new(80.0, 260.0),
            zoom: 0.92,
            target_pan: None,
            target_zoom: None,
        }
    }
}

impl CanvasCamera {
    pub fn world_to_screen(&self, canvas_rect: Rect, world: Pos2) -> Pos2 {
        Pos2::new(
            canvas_rect.min.x + self.pan.x + world.x * self.zoom,
            canvas_rect.min.y + self.pan.y + world.y * self.zoom,
        )
    }

    pub fn screen_to_world(&self, canvas_rect: Rect, screen: Pos2) -> Pos2 {
        Pos2::new(
            (screen.x - canvas_rect.min.x - self.pan.x) / self.zoom,
            (screen.y - canvas_rect.min.y - self.pan.y) / self.zoom,
        )
    }

    pub fn fly_to(&mut self, canvas_rect: Rect, world: Pos2, zoom: f32) {
        let clamped_zoom = zoom.clamp(0.25, 2.2);
        self.target_zoom = Some(clamped_zoom);
        self.target_pan = Some(Vec2::new(
            canvas_rect.width() * 0.5 - world.x * clamped_zoom,
            canvas_rect.height() * 0.5 - world.y * clamped_zoom,
        ));
    }

    pub fn fit_graph(&mut self, canvas_rect: Rect, graph: &ProjectGraph, card_w: f32) {
        self.fit_subset(canvas_rect, graph, None, card_w);
    }

    pub fn fit_subset(
        &mut self,
        canvas_rect: Rect,
        graph: &ProjectGraph,
        subset: Option<&HashSet<usize>>,
        card_w: f32,
    ) {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut count = 0usize;

        for n in &graph.nodes {
            if let Some(s) = subset
                && !s.contains(&n.id)
            {
                continue;
            }
            min_x = min_x.min(n.pos.x);
            min_y = min_y.min(n.pos.y);
            max_x = max_x.max(n.pos.x + card_w);
            max_y = max_y.max(n.pos.y + 150.0);
            count += 1;
        }
        if count == 0 {
            return;
        }

        let gw = (max_x - min_x).max(200.0);
        let gh = (max_y - min_y).max(200.0);
        let pad = 64.0;
        let zx = (canvas_rect.width() - pad * 2.0) / gw;
        let zy = (canvas_rect.height() - pad * 2.0) / gh;
        let z = zx.min(zy).clamp(0.2, 1.15);

        let cx = (min_x + max_x) * 0.5;
        let cy = (min_y + max_y) * 0.5;
        self.zoom = z;
        self.pan = Vec2::new(
            canvas_rect.width() * 0.5 - cx * z,
            canvas_rect.height() * 0.5 - cy * z,
        );
        self.target_pan = None;
        self.target_zoom = None;
    }

    pub fn step_animation(&mut self, reduced_motion: bool) -> bool {
        let mut animating = false;
        let factor = if reduced_motion { 1.0 } else { 0.22 };
        if let Some(tp) = self.target_pan {
            let diff = tp - self.pan;
            if diff.length() < 1.0 {
                self.pan = tp;
                self.target_pan = None;
            } else {
                self.pan += diff * factor;
                animating = true;
            }
        }
        if let Some(tz) = self.target_zoom {
            let diff = tz - self.zoom;
            if diff.abs() < 0.005 {
                self.zoom = tz;
                self.target_zoom = None;
            } else {
                self.zoom += diff * factor;
                animating = true;
            }
        }
        animating
    }
}

#[derive(Debug, Clone)]
pub struct NodeContextMenu {
    pub node_id: usize,
    pub screen_pos: Pos2,
}

pub enum CanvasAction {
    SelectNode(usize),
    OpenInIde { ide_id: String, path: PathBuf, line: usize },
    OpenInEditor { path: PathBuf, line: usize },
    FocusBlastRadius(usize),
    IncrementalIsolateOneLayer(usize),
    IncrementalExpandOneLayer(usize),
    IncrementalExploreCrate(String),
    IncrementalStepBack,
    IncrementalExit,
    PrBlastExit,
    ViewGitHistory(String),
    CopyPath(String),
    RevealInExplorer(PathBuf),
    ChooseAnotherIde,
}

#[allow(clippy::too_many_arguments)]
pub fn show_graph_canvas(
    ui: &mut Ui,
    graph: &mut ProjectGraph,
    camera: &mut CanvasCamera,
    selected_node: &mut Option<usize>,
    dragging_node: &mut Option<usize>,
    context_menu: &mut Option<NodeContextMenu>,
    overlays: &mut GraphOverlayState,
    audit: &GraphAudit,
    git_heatmap: &HashMap<String, FileDiffStats>,
    diagnostics: &[CargoDiagnostic],
    settings: &AppSettings,
    palette: &ThemePalette,
) -> Option<CanvasAction> {
    let mut action = None;

    // Native scrollable widget-based analytics views (Health Ledger, API Surface, Dossier)
    // must render before allocating a full-canvas click_and_drag surface.
    if overlays.view_mode.is_widget_view() {
        return crate::ui::analytics_views::show_widget_analytics_view(
            ui,
            overlays.view_mode,
            graph,
            selected_node,
            &mut overlays.alt_views,
            audit,
            git_heatmap,
            palette,
        );
    }

    let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
    let painter = ui.painter_at(rect);

    // Background & Grid
    painter.rect_filled(rect, 0.0, palette.canvas_bg);
    draw_grid(&painter, rect, camera, settings.canvas_grid_style, palette);

    if camera.step_animation(settings.reduced_motion) {
        ui.ctx().request_repaint();
    }

    // Zoom toward cursor
    if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let factor = (1.0 + scroll * 0.0018 * settings.zoom_sensitivity).clamp(0.75, 1.35);
            let old_zoom = camera.zoom;
            let new_zoom = (old_zoom * factor).clamp(0.15, 3.0);
            if let Some(pointer) = ui.input(|i| i.pointer.hover_pos()) {
                let world_before = camera.screen_to_world(rect, pointer);
                camera.zoom = new_zoom;
                camera.pan.x = pointer.x - rect.min.x - world_before.x * new_zoom;
                camera.pan.y = pointer.y - rect.min.y - world_before.y * new_zoom;
                camera.target_pan = None;
                camera.target_zoom = None;
            }
        }
    }

    // Dispatch alternate human-readable visualization modes (controls live in the docked left tool rail)
    if overlays.view_mode == GraphViewMode::Traits {
        draw_traits_view(&painter, rect, graph, camera, settings, palette);
        if response.dragged() {
            camera.pan += response.drag_delta();
        }
        draw_zoom_controls(ui, rect, camera, graph, None, settings, palette);
        return action;
    }

    if overlays.view_mode != GraphViewMode::Architecture {
        let mode = overlays.view_mode;
        let alt_action = show_alt_graph_view(
            ui,
            rect,
            &response,
            mode,
            graph,
            camera,
            selected_node,
            &mut overlays.alt_views,
            git_heatmap,
            settings,
            palette,
        );
        if mode.uses_zoom_controls() {
            draw_zoom_controls(ui, rect, camera, graph, None, settings, palette);
        }
        return alt_action.or(action);
    }

    // Precompute diagnostic counts per rel_path
    let mut diag_counts: HashMap<&str, (usize, usize)> = HashMap::new();
    for d in diagnostics {
        if let Some(rel) = d.file_rel.as_deref() {
            let entry = diag_counts.entry(rel).or_insert((0, 0));
            match d.level {
                DiagLevel::Error => entry.0 += 1,
                DiagLevel::Warning => entry.1 += 1,
                DiagLevel::Note => {}
            }
        }
    }

    let card_w = settings.node_density.card_width();
    let max_syms = settings.node_density.max_symbols_shown();

    // Compute visible world bounds FIRST so mega-repos (10k+ files) only lay out visible nodes O(visible)
    let world_min = camera.screen_to_world(rect, rect.min) - Vec2::new(card_w + 60.0, 260.0);
    let world_max = camera.screen_to_world(rect, rect.max) + Vec2::new(60.0, 60.0);

    let mut node_rects: Vec<(usize, Rect)> = Vec::new();
    let mut rect_map: HashMap<usize, Rect> = HashMap::new();
    let inc_active = overlays.incremental.active;
    let pr_active = overlays.pr_blast.active;
    for node in &graph.nodes {
        if pr_active && !overlays.pr_blast.visible_nodes.contains(&node.id) {
            continue;
        }
        if !pr_active && inc_active && !overlays.incremental.visible_nodes.contains(&node.id) {
            continue;
        }
        let is_focused = *selected_node == Some(node.id) || *dragging_node == Some(node.id);
        if !is_focused
            && (node.pos.x < world_min.x
                || node.pos.x > world_max.x
                || node.pos.y < world_min.y
                || node.pos.y > world_max.y)
        {
            continue;
        }
        let shown_syms = if camera.zoom < 0.45 {
            0
        } else {
            node.symbols
                .iter()
                .filter(|s| settings.show_private_symbols || s.is_pub)
                .count()
                .min(max_syms)
        };
        let card_h = if camera.zoom < 0.45 {
            72.0
        } else {
            82.0 + (shown_syms as f32) * 18.0
        };
        let min = camera.world_to_screen(rect, node.pos);
        let r = Rect::from_min_size(min, Vec2::new(card_w * camera.zoom, card_h * camera.zoom));
        node_rects.push((node.id, r));
        rect_map.insert(node.id, r);
    }

    // Pointer interaction for nodes & canvas pan (only when canvas itself is hovered, preventing Area/popup bleed)
    let pointer_pos = ui.input(|i| i.pointer.interact_pos());
    let hovered_node = if response.hovered() || dragging_node.is_some() {
        pointer_pos.and_then(|pos| {
            node_rects
                .iter()
                .rev()
                .find(|(_, r)| r.contains(pos))
                .map(|(id, _)| *id)
        })
    } else {
        None
    };

    if response.drag_started()
        && let Some(nid) = hovered_node {
            *dragging_node = Some(nid);
            *selected_node = Some(nid);
            *context_menu = None;
        }
    if response.dragged() {
        let delta = response.drag_delta();
        if let Some(nid) = *dragging_node {
            if let Some(node) = graph.nodes.get_mut(nid) {
                node.pos += delta / camera.zoom;
                node.pinned = true;
            }
        } else {
            camera.pan += delta;
            camera.target_pan = None;
        }
    }
    if response.drag_stopped() {
        *dragging_node = None;
    }

    if response.clicked() {
        if let Some(nid) = hovered_node {
            *selected_node = Some(nid);
            action = Some(CanvasAction::SelectNode(nid));
            if let Some(pos) = pointer_pos {
                let clamped = Pos2::new(
                    pos.x.min((rect.max.x - 240.0).max(rect.min.x)),
                    pos.y.min((rect.max.y - 240.0).max(rect.min.y)),
                );
                *context_menu = Some(NodeContextMenu {
                    node_id: nid,
                    screen_pos: clamped,
                });
            }
        } else {
            *context_menu = None;
        }
    }
    if response.secondary_clicked() {
        if let Some(nid) = hovered_node {
            *selected_node = Some(nid);
            if let Some(pos) = pointer_pos {
                let clamped = Pos2::new(
                    pos.x.min((rect.max.x - 240.0).max(rect.min.x)),
                    pos.y.min((rect.max.y - 240.0).max(rect.min.y)),
                );
                *context_menu = Some(NodeContextMenu {
                    node_id: nid,
                    screen_pos: clamped,
                });
            }
        } else {
            *context_menu = None;
        }
    }

    // Draw edges (viewport-culled + background edge budget for 60fps on mega-repos)
    let is_dense_graph = graph.edges.len() > 100;
    let active_focus_node = hovered_node.or(*selected_node);
    let max_bg_edges: usize = if graph.edges.len() > 600 { 420 } else { usize::MAX };
    let mut bg_edges_drawn = 0usize;

    for edge in &graph.edges {
        let (Some(&r_from), Some(&r_to)) = (rect_map.get(&edge.from), rect_map.get(&edge.to))
        else {
            continue;
        };
        if !rect.intersects(r_from.union(r_to)) {
            continue;
        }

        let is_cycle = overlays.audit_cycles && audit.cyclic_edges.contains(&(edge.from, edge.to));
        let touches_active = active_focus_node
            .map(|nid| edge.from == nid || edge.to == nid)
            .unwrap_or(false);
        if !touches_active && !is_cycle {
            if bg_edges_drawn >= max_bg_edges {
                continue;
            }
            bg_edges_drawn += 1;
        }
        let mut alpha = if touches_active {
            0.95f32
        } else if is_dense_graph {
            0.16f32
        } else {
            0.70f32
        };
        let is_pr_direct_edge = pr_active
            && (edge.kind == EdgeKind::PrDiff
                || (overlays.pr_blast.pr_changed_nodes.contains(&edge.from)
                    && !overlays.pr_blast.pr_changed_nodes.contains(&edge.to))
                || (!overlays.pr_blast.pr_changed_nodes.contains(&edge.from)
                    && overlays.pr_blast.pr_changed_nodes.contains(&edge.to)));

        let mut color = match edge.kind {
            EdgeKind::ModuleDecl => palette.accent,
            EdgeKind::Import => palette.crate_color,
            EdgeKind::Call => palette.fn_color,
            EdgeKind::TraitImpl => palette.trait_color,
            EdgeKind::FfiBinding => palette.var_color,
            EdgeKind::Symlink => palette.symlink_color,
            EdgeKind::PrDiff => palette.pr_changed,
        };
        if is_pr_direct_edge && edge.kind != EdgeKind::Symlink {
            color = palette.pr_changed;
            alpha = 0.92;
        }
        if edge.kind == EdgeKind::Symlink {
            alpha = 0.95;
        }

        if let (true, Some(blast)) = (overlays.blast_radius_active, &overlays.blast_radius) {
            if edge.to == blast.center || blast.callers.contains(&edge.from) && blast.contains(edge.to) {
                color = palette.crate_color;
                alpha = 0.95;
            } else if edge.from == blast.center || blast.callees.contains(&edge.to) && blast.contains(edge.from) {
                color = palette.fn_color;
                alpha = 0.95;
            } else {
                alpha = 0.12;
            }
        }

        if is_cycle {
            color = palette.error;
            alpha = 0.95;
        }

        let start = Pos2::new(r_from.max.x, r_from.center().y);
        let end = Pos2::new(r_to.min.x, r_to.center().y);
        let stroke_color = Color32::from_rgba_unmultiplied(
            color.r(),
            color.g(),
            color.b(),
            (alpha * 255.0) as u8,
        );
        let base_thickness = (settings.edge_thickness * camera.zoom.clamp(0.5, 1.4)).max(1.0);
        let thickness = if is_pr_direct_edge || edge.kind == EdgeKind::Symlink {
            base_thickness * 1.35
        } else {
            base_thickness
        };
        let dashed = is_cycle
            || matches!(
                edge.kind,
                EdgeKind::TraitImpl | EdgeKind::FfiBinding | EdgeKind::Symlink
            );
        draw_edge(
            &painter,
            start,
            end,
            Stroke::new(thickness, stroke_color),
            settings.edge_style,
            dashed,
        );
        // Render explicit midpoint badge for Symlink edges so redirected targets are unmistakable
        if edge.kind == EdgeKind::Symlink && camera.zoom >= 0.45 {
            let mid = Pos2::new((start.x + end.x) * 0.5, (start.y + end.y) * 0.5);
            let pill = Rect::from_center_size(mid, Vec2::new(56.0 * camera.zoom, 15.0 * camera.zoom));
            painter.rect_filled(pill, CornerRadius::same(4), palette.elevated_bg);
            painter.rect_stroke(
                pill,
                CornerRadius::same(4),
                Stroke::new(1.0_f32, palette.symlink_color),
                StrokeKind::Inside,
            );
            painter.text(
                mid,
                Align2::CENTER_CENTER,
                "SYMLINK",
                FontId::new((8.5 * camera.zoom).clamp(6.0, 12.0), FontFamily::Monospace),
                palette.symlink_color,
            );
        }
    }

    // Draw nodes (with viewport frustum culling, soft shadows, header pills, ports & clipped text)
    let corner = CornerRadius::same((settings.card_corner_radius * camera.zoom).clamp(2.0, 14.0) as u8);
    let mut hovering_any_node = false;
    for (nid, nrect) in &node_rects {
        if !rect.intersects(*nrect) {
            continue;
        }
        let Some(node) = graph.nodes.get(*nid) else {
            continue;
        };

        let is_selected = *selected_node == Some(*nid);
        let is_hovered = hovered_node == Some(*nid);
        if is_hovered {
            hovering_any_node = true;
        }
        let mut dimmed = false;
        let mut border_color = match node.kind {
            NodeKind::Entry => palette.entry_color,
            NodeKind::Crate => palette.crate_color,
            NodeKind::Module => palette.module_color,
            NodeKind::File => palette.border_strong,
        };

        if let (true, Some(blast)) = (overlays.blast_radius_active, &overlays.blast_radius) {
            if *nid == blast.center {
                border_color = palette.accent;
            } else if blast.callers.contains(nid) {
                border_color = palette.crate_color;
            } else if blast.callees.contains(nid) {
                border_color = palette.fn_color;
            } else {
                dimmed = true;
            }
        }

        if overlays.git_heatmap_active
            && let Some(diff) = git_heatmap.get(&node.rel_path)
        {
            border_color = match diff.status {
                GitFileStatus::Added => palette.success,
                GitFileStatus::Modified => palette.warning,
                GitFileStatus::Removed => palette.error,
                GitFileStatus::Unchanged => palette.border,
            };
        }

        if overlays.audit_unsafe && node.unsafe_count > 0 {
            border_color = palette.error;
        } else if overlays.audit_complexity && node.complexity >= 20 {
            border_color = palette.warning;
        } else if overlays.audit_orphans && audit.orphan_nodes.contains(nid) {
            dimmed = true;
        }

        let is_pr_changed = pr_active && overlays.pr_blast.pr_changed_nodes.contains(nid);
        let is_pr_added = pr_active && overlays.pr_blast.pr_added_nodes.contains(nid);
        let is_symlink_node = node.symlink_target.is_some();

        if is_pr_changed {
            border_color = palette.pr_changed;
        } else if is_symlink_node {
            border_color = palette.symlink_color;
        }

        if is_selected || (is_hovered && !dimmed) {
            border_color = if is_pr_changed {
                palette.pr_changed
            } else {
                palette.accent
            };
        }

        let card_bg = if dimmed {
            Color32::from_rgba_unmultiplied(
                palette.card_bg.r(),
                palette.card_bg.g(),
                palette.card_bg.b(),
                105,
            )
        } else if is_pr_changed {
            palette.pr_card_bg()
        } else {
            palette.card_bg
        };

        // Soft elevation shadow
        if !dimmed {
            let shadow_alpha = if palette.is_dark { 72 } else { 22 };
            let shadow_offset = Vec2::new(0.0, (4.0 * camera.zoom).clamp(2.0, 8.0));
            painter.rect_filled(
                nrect
                    .translate(shadow_offset)
                    .expand((1.5 * camera.zoom).clamp(0.5, 3.0)),
                corner,
                Color32::from_rgba_unmultiplied(0, 0, 0, shadow_alpha),
            );
        }

        // Subtle selection / hover / entry / PR-changed glow
        if (is_selected || is_hovered || is_pr_changed || node.kind == NodeKind::Entry)
            && settings.enable_glow
            && !dimmed
        {
            let glow = Color32::from_rgba_unmultiplied(
                border_color.r(),
                border_color.g(),
                border_color.b(),
                if is_pr_changed {
                    76
                } else if is_selected {
                    56
                } else {
                    34
                },
            );
            painter.rect_stroke(
                nrect.expand(3.0),
                corner,
                Stroke::new(if is_pr_changed { 4.0_f32 } else { 3.5_f32 }, glow),
                StrokeKind::Outside,
            );
        }

        painter.rect_filled(*nrect, corner, card_bg);

        // Tinted header bar
        let header_h = (32.0 * camera.zoom).min(nrect.height());
        let header_rect = Rect::from_min_size(nrect.min, Vec2::new(nrect.width(), header_h));
        let header_bg = if dimmed {
            card_bg
        } else if is_pr_changed {
            palette.pr_header_bg()
        } else if node.kind == NodeKind::Entry {
            Color32::from_rgba_unmultiplied(
                palette.entry_color.r(),
                palette.entry_color.g(),
                palette.entry_color.b(),
                if palette.is_dark { 42 } else { 26 },
            )
        } else {
            palette.card_header_bg
        };
        painter.rect_filled(
            header_rect,
            CornerRadius {
                nw: corner.nw,
                ne: corner.ne,
                sw: 0,
                se: 0,
            },
            header_bg,
        );
        painter.line_segment(
            [
                Pos2::new(nrect.min.x, header_rect.max.y),
                Pos2::new(nrect.max.x, header_rect.max.y),
            ],
            Stroke::new(
                1.0_f32,
                if is_pr_changed {
                    palette.pr_changed
                } else {
                    palette.border
                },
            ),
        );

        // Card border
        let border_w = if is_pr_changed {
            2.4_f32
        } else if is_selected {
            2.2_f32
        } else if is_hovered {
            1.8_f32
        } else {
            1.3_f32
        };
        painter.rect_stroke(
            *nrect,
            corner,
            Stroke::new(border_w, border_color),
            StrokeKind::Inside,
        );

        // Input / Output connection ports
        let port_r = (if is_pr_changed { 5.0 } else { 4.0 } * camera.zoom).clamp(2.5, 7.0);
        if !dimmed {
            let in_port = Pos2::new(nrect.min.x, nrect.center().y);
            let out_port = Pos2::new(nrect.max.x, nrect.center().y);
            let port_fill = if is_pr_changed {
                palette.pr_changed
            } else {
                palette.panel_bg
            };
            let port_stroke = if is_pr_changed {
                Stroke::new(1.6_f32, palette.text_primary)
            } else {
                Stroke::new(1.4_f32, border_color)
            };
            painter.circle_filled(in_port, port_r, port_fill);
            painter.circle_stroke(in_port, port_r, port_stroke);
            painter.circle_filled(out_port, port_r, port_fill);
            painter.circle_stroke(out_port, port_r, port_stroke);
        }

        let text_alpha = if dimmed { 110 } else { 255 };
        let title_col = Color32::from_rgba_unmultiplied(
            palette.text_primary.r(),
            palette.text_primary.g(),
            palette.text_primary.b(),
            text_alpha,
        );
        let muted_col = Color32::from_rgba_unmultiplied(
            palette.text_muted.r(),
            palette.text_muted.g(),
            palette.text_muted.b(),
            text_alpha,
        );

        let title_font = FontId::new(
            (settings.graph_title_font_size * camera.zoom).clamp(7.0, 22.0),
            FontFamily::Proportional,
        );
        let badge_font = FontId::new((9.5 * camera.zoom).clamp(6.0, 14.0), FontFamily::Monospace);
        let body_font = FontId::new(
            (settings.graph_body_font_size * camera.zoom).clamp(6.5, 18.0),
            FontFamily::Monospace,
        );

        // Clip interior text to the node card so labels never bleed outside borders
        let card_painter = painter.with_clip_rect(nrect.intersect(rect));

        // Colored badge pill + filename (hide pill at very low zoom so text stays crisp and never collides)
        let pad_x = 10.0 * camera.zoom;
        if camera.zoom >= 0.42 {
            let badge_text = if is_pr_added {
                "PR NEW"
            } else if is_pr_changed {
                "PR DIFF"
            } else if is_symlink_node {
                "SYMLINK"
            } else if pr_active && overlays.pr_blast.downstream_base_nodes.contains(nid) {
                "IMPACT"
            } else if pr_active && overlays.pr_blast.direct_base_nodes.contains(nid) {
                "BASE"
            } else if node.kind == NodeKind::Entry {
                "ENTRY"
            } else if node.language != crate::parser::SourceLanguage::Rust {
                node.language.badge()
            } else {
                node.kind.badge()
            };
            let badge_w = (badge_text.len() as f32 * 6.4 + 10.0) * camera.zoom;
            let badge_h = (17.0 * camera.zoom).clamp(10.0, 22.0);
            let badge_rect = Rect::from_min_size(
                Pos2::new(nrect.min.x + pad_x, header_rect.center().y - badge_h * 0.5),
                Vec2::new(badge_w, badge_h),
            );
            let badge_bg = if is_pr_changed {
                palette.pr_changed
            } else if is_symlink_node {
                palette.symlink_color
            } else {
                match node.kind {
                    NodeKind::Entry => palette.entry_color,
                    NodeKind::Crate => palette.crate_color,
                    NodeKind::Module => palette.module_color,
                    NodeKind::File if node.language != crate::parser::SourceLanguage::Rust => {
                        palette.trait_color
                    }
                    NodeKind::File => palette.elevated_bg,
                }
            };
            let badge_fg = if !is_pr_changed
                && !is_symlink_node
                && node.kind == NodeKind::File
                && node.language == crate::parser::SourceLanguage::Rust
            {
                palette.text_secondary
            } else {
                crate::theme::contrast_on(badge_bg)
            };
            card_painter.rect_filled(badge_rect, CornerRadius::same(4), badge_bg);
            card_painter.text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                badge_text,
                badge_font,
                badge_fg,
            );
            card_painter.text(
                Pos2::new(badge_rect.max.x + 8.0 * camera.zoom, header_rect.center().y),
                Align2::LEFT_CENTER,
                short_filename(&node.title),
                title_font,
                title_col,
            );
        } else {
            card_painter.text(
                Pos2::new(nrect.min.x + pad_x.max(4.0), header_rect.center().y),
                Align2::LEFT_CENTER,
                short_filename(&node.title),
                title_font,
                title_col,
            );
        }

        // Subtitle & Metrics row
        let sub_y = header_rect.max.y + 14.0 * camera.zoom;
        if sub_y < nrect.max.y {
            let sub_text = if let Some(ref target) = node.symlink_target {
                format!("symlink → {target}")
            } else if is_pr_changed
                && let Some(stats) = overlays.pr_blast.summary.changed_files.get(&node.rel_path)
            {
                format!("+{} / -{}  •  {} LOC", stats.added, stats.deleted, node.loc)
            } else {
                format!("{}  •  {} LOC", node.module_path, node.loc)
            };
            card_painter.text(
                Pos2::new(nrect.min.x + pad_x, sub_y),
                Align2::LEFT_CENTER,
                sub_text,
                body_font.clone(),
                if is_symlink_node {
                    palette.symlink_color
                } else if is_pr_changed {
                    palette.pr_changed
                } else {
                    muted_col
                },
            );
        }

        // Symbols preview when zoomed in enough
        if camera.zoom >= 0.45 {
            let mut sy = sub_y + 18.0 * camera.zoom;
            for sym in node
                .symbols
                .iter()
                .filter(|s| settings.show_private_symbols || s.is_pub)
                .take(max_syms)
            {
                if sy + 8.0 * camera.zoom > nrect.max.y {
                    break;
                }
                let sym_col = if sym.is_unsafe {
                    palette.error
                } else {
                    match sym.kind {
                        crate::parser::SymbolKind::Function => palette.fn_color,
                        crate::parser::SymbolKind::Trait | crate::parser::SymbolKind::Impl => {
                            palette.trait_color
                        }
                        crate::parser::SymbolKind::Struct | crate::parser::SymbolKind::Enum => {
                            palette.struct_color
                        }
                        _ => palette.var_color,
                    }
                };
                let sym_col = Color32::from_rgba_unmultiplied(
                    sym_col.r(),
                    sym_col.g(),
                    sym_col.b(),
                    text_alpha,
                );
                let dot_r = (3.0 * camera.zoom).clamp(1.5, 4.5);
                card_painter.circle_filled(Pos2::new(nrect.min.x + pad_x + dot_r, sy), dot_r, sym_col);
                card_painter.text(
                    Pos2::new(nrect.min.x + pad_x + dot_r * 2.0 + 6.0 * camera.zoom, sy),
                    Align2::LEFT_CENTER,
                    format!("{}  {}", sym.kind.badge(), truncate(&sym.name, 25)),
                    body_font.clone(),
                    title_col,
                );
                sy += 17.5 * camera.zoom;
            }
        }

        // Top-right status pills (Cargo diagnostics / Unsafe / Git diff / Parse error)
        let mut pill_x = nrect.max.x - 6.0 * camera.zoom;
        let pill_y = nrect.min.y - 8.0 * camera.zoom;

        if let Some(&(errs, warns)) = diag_counts.get(node.rel_path.as_str()) {
            if errs > 0 {
                pill_x = draw_pill(&painter, pill_x, pill_y, &format!("{errs} err"), palette.error, camera.zoom);
            }
            if warns > 0 {
                pill_x = draw_pill(&painter, pill_x, pill_y, &format!("{warns} warn"), palette.warning, camera.zoom);
            }
        }
        if overlays.audit_unsafe && node.unsafe_count > 0 {
            pill_x = draw_pill(
                &painter,
                pill_x,
                pill_y,
                &format!("{} unsafe", node.unsafe_count),
                palette.error,
                camera.zoom,
            );
        }
        if overlays.git_heatmap_active {
            if let Some(diff) = git_heatmap.get(&node.rel_path) {
                let col = match diff.status {
                    GitFileStatus::Added => palette.success,
                    GitFileStatus::Modified => palette.warning,
                    GitFileStatus::Removed => palette.error,
                    GitFileStatus::Unchanged => palette.text_muted,
                };
                let label = format!("+{} -{}", diff.added, diff.deleted);
                let _ = draw_pill(&painter, pill_x, pill_y, &label, col, camera.zoom);
            }
        } else if node.parse_error.is_some() {
            let _ = draw_pill(&painter, pill_x, pill_y, "syntax err", palette.error, camera.zoom);
        }
    }

    // Cursor feedback for grabbing/hovering nodes
    if dragging_node.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    } else if hovering_any_node {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }

    // Floating minimap & zoom controls (incremental-aware!)
    let active_subset = if overlays.pr_blast.active {
        Some(&overlays.pr_blast.visible_nodes)
    } else if overlays.incremental.active {
        Some(&overlays.incremental.visible_nodes)
    } else {
        None
    };
    draw_minimap(ui, &painter, rect, graph, active_subset, camera, card_w, palette);
    draw_zoom_controls(ui, rect, camera, graph, active_subset, settings, palette);
    draw_canvas_legend(ui, rect, &mut overlays.show_legend, overlays.pr_blast.active, palette);

    // Floating PR / Fork-PR Blast-Radius Summary Banner at the top of the canvas
    if overlays.pr_blast.active {
        let pb = &overlays.pr_blast;
        let pr_count = pb.pr_changed_nodes.len();
        let base_count = pb.base_affected_count();
        let total_count = pb.visible_nodes.len();
        let symlink_count = pb.symlink_edge_count;
        let kind_tag = if pb.summary.is_fork {
            "FORK PR BLAST RADIUS"
        } else {
            "PR BLAST RADIUS"
        };
        let header_text = format!(
            "{}  ({} ← {})",
            pb.summary.pr_label, pb.summary.base_ref, pb.summary.head_branch
        );
        egui::Area::new(egui::Id::new("pr_blast_floating_banner"))
            .fixed_pos(Pos2::new(rect.min.x + 14.0, rect.min.y + 12.0))
            .constrain_to(rect)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(palette.elevated_bg)
                    .stroke(Stroke::new(1.5_f32, palette.pr_changed))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(12, 7))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            egui::Frame::new()
                                .fill(palette.pr_changed)
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(egui::Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(kind_tag)
                                            .size(10.0)
                                            .strong()
                                            .color(crate::theme::contrast_on(palette.pr_changed)),
                                    );
                                });
                            let merge_base_tip = format!("Merge-base: {}", pb.summary.merge_base);
                            ui.label(
                                egui::RichText::new(header_text)
                                    .monospace()
                                    .size(11.5)
                                    .strong()
                                    .color(palette.text_primary),
                            )
                            .on_hover_text(merge_base_tip);
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!("{pr_count} PR Changed"))
                                    .size(11.0)
                                    .strong()
                                    .color(palette.pr_changed),
                            );
                            ui.label(
                                egui::RichText::new(format!("•  {base_count} Base Affected"))
                                    .size(11.0)
                                    .color(palette.text_primary),
                            );
                            ui.label(
                                egui::RichText::new(format!("•  {total_count} Total"))
                                    .size(11.0)
                                    .color(palette.text_secondary),
                            );
                            if symlink_count > 0 {
                                ui.label(
                                    egui::RichText::new(format!("•  {symlink_count} Symlink(s)"))
                                        .size(11.0)
                                        .strong()
                                        .color(palette.symlink_color),
                                );
                            }
                            ui.separator();
                            if ui
                                .small_button(
                                    egui::RichText::new("Exit PR View ×").color(palette.error),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Restore the full repository graph")
                                .clicked()
                            {
                                action = Some(CanvasAction::PrBlastExit);
                            }
                        });
                    });
            });

        // Empty-state card for docs/CI-only PRs that have no tracked source nodes
        if overlays.pr_blast.visible_nodes.is_empty() {
            let mut non_src: Vec<(&String, &FileDiffStats)> =
                overlays.pr_blast.summary.changed_files.iter().collect();
            non_src.sort_by(|a, b| a.0.cmp(b.0));
            egui::Area::new(egui::Id::new("pr_blast_empty_card"))
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .constrain_to(rect)
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::new()
                        .fill(palette.panel_bg)
                        .stroke(Stroke::new(1.2_f32, palette.pr_changed))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(16.0)
                        .show(ui, |ui| {
                            ui.set_max_width(420.0);
                            ui.label(
                                egui::RichText::new("No Source Files Changed in This PR")
                                    .size(14.5)
                                    .strong()
                                    .color(palette.text_primary),
                            );
                            ui.add_space(4.0);
                            if non_src.is_empty() {
                                ui.label(
                                    egui::RichText::new(
                                        "No differences were found between the PR head and the selected base ref.",
                                    )
                                    .small()
                                    .color(palette.text_secondary),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} non-source file(s) changed (docs, config, assets, or CI):",
                                        non_src.len()
                                    ))
                                    .small()
                                    .color(palette.text_secondary),
                                );
                                ui.add_space(4.0);
                                for (path, st) in non_src.iter().take(10) {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "• {path}  (+{} / -{})",
                                            st.added, st.deleted
                                        ))
                                        .monospace()
                                        .size(11.0)
                                        .color(palette.pr_changed),
                                    );
                                }
                                if non_src.len() > 10 {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "… and {} more",
                                            non_src.len() - 10
                                        ))
                                        .small()
                                        .color(palette.text_muted),
                                    );
                                }
                            }
                            ui.add_space(10.0);
                            if ui
                                .button(
                                    egui::RichText::new("Return to Full Graph")
                                        .strong()
                                        .color(palette.accent),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                action = Some(CanvasAction::PrBlastExit);
                            }
                        });
                });
        }
    } else if overlays.incremental.active {
        let inc_label = overlays.incremental.label.clone();
        let vis_count = overlays.incremental.visible_nodes.len();
        let has_history = !overlays.incremental.history.is_empty();
        let sel_id = *selected_node;
        egui::Area::new(egui::Id::new("incremental_floating_bar"))
            .fixed_pos(Pos2::new(rect.min.x + 14.0, rect.min.y + 12.0))
            .constrain_to(rect)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(palette.elevated_bg)
                    .stroke(Stroke::new(1.2_f32, palette.accent))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let back_lbl = if has_history {
                                "← Step Back"
                            } else {
                                "← Back to Previous View"
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(back_lbl)
                                            .strong()
                                            .color(palette.on_accent()),
                                    )
                                    .fill(palette.accent)
                                    .stroke(Stroke::NONE),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Step back one layer, or return to the previous full view (Alt+Left)")
                                .clicked()
                            {
                                action = Some(if has_history {
                                    CanvasAction::IncrementalStepBack
                                } else {
                                    CanvasAction::IncrementalExit
                                });
                            }

                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!(
                                    "1-Layer Focus: {}  ({} nodes)",
                                    truncate(&inc_label, 28),
                                    vis_count
                                ))
                                .monospace()
                                .size(11.5)
                                .color(palette.text_primary),
                            );

                            if let Some(sid) = sel_id
                                && ui
                                    .small_button("+1 Layer")
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text("Expand direct connections of the selected node")
                                    .clicked()
                            {
                                action = Some(CanvasAction::IncrementalExpandOneLayer(sid));
                            }

                            if has_history
                                && ui
                                    .small_button(
                                        egui::RichText::new("Exit to Full Graph ×")
                                            .color(palette.error),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                            {
                                action = Some(CanvasAction::IncrementalExit);
                            }
                        });
                    });
            });
    }

    // Floating Left/Right-Click Context Menu ("Open With" as #1 option!)
    if let Some(menu) = context_menu.clone()
        && let Some(node) = graph.nodes.get(menu.node_id) {
            let mut close_menu = false;
            egui::Area::new(egui::Id::new("node_context_menu"))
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
                            ui.set_min_width(210.0);

                            // FIRST OPTION: "Open With >" submenu
                            ui.menu_button(
                                egui::RichText::new("Open With  ▶")
                                    .strong()
                                    .color(palette.accent),
                                |ui| {
                                    ui.set_min_width(200.0);
                                    if settings.external_ides.is_empty() {
                                        ui.label("No external IDEs detected");
                                    } else {
                                        for ide in &settings.external_ides {
                                            let label = if ide.is_default {
                                                format!("{}  (Default)", ide.name)
                                            } else {
                                                ide.name.clone()
                                            };
                                            if ui.button(label).clicked() {
                                                action = Some(CanvasAction::OpenInIde {
                                                    ide_id: ide.id.clone(),
                                                    path: node.file_path.clone(),
                                                    line: 1,
                                                });
                                                close_menu = true;
                                                ui.close_menu();
                                            }
                                        }
                                    }
                                    ui.separator();
                                    if ui.button("Configure / Add IDE...").clicked() {
                                        action = Some(CanvasAction::ChooseAnotherIde);
                                        close_menu = true;
                                        ui.close_menu();
                                    }
                                },
                            );

                            ui.separator();

                            if ui.button("Open in Built-in Editor").clicked() {
                                action = Some(CanvasAction::OpenInEditor {
                                    path: node.file_path.clone(),
                                    line: 1,
                                });
                                close_menu = true;
                            }
                            ui.separator();
                            if ui
                                .button(
                                    egui::RichText::new("Go 1 Layer Deep (Isolate)")
                                        .strong()
                                        .color(palette.fn_color),
                                )
                                .on_hover_text("Hide everything else and show only this node + its 1-layer connections")
                                .clicked()
                            {
                                action = Some(CanvasAction::IncrementalIsolateOneLayer(node.id));
                                close_menu = true;
                            }
                            if overlays.incremental.active
                                && ui
                                    .button("Expand +1 Layer (Keep Current)")
                                    .on_hover_text("Add this node's 1-layer connections onto the current canvas")
                                    .clicked()
                            {
                                action = Some(CanvasAction::IncrementalExpandOneLayer(node.id));
                                close_menu = true;
                            }
                            if ui.button("Focus Blast Radius").clicked() {
                                action = Some(CanvasAction::FocusBlastRadius(node.id));
                                close_menu = true;
                            }
                            if ui.button("View Git History").clicked() {
                                action = Some(CanvasAction::ViewGitHistory(node.rel_path.clone()));
                                close_menu = true;
                            }
                            ui.separator();
                            if ui.button("Copy Relative Path").clicked() {
                                action = Some(CanvasAction::CopyPath(node.rel_path.clone()));
                                close_menu = true;
                            }
                            if ui.button("Reveal in File Explorer").clicked() {
                                action = Some(CanvasAction::RevealInExplorer(node.file_path.clone()));
                                close_menu = true;
                            }
                        });
                });
            if close_menu || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                *context_menu = None;
            }
        }

    action
}

fn draw_canvas_legend(
    ui: &mut Ui,
    rect: Rect,
    show_legend: &mut bool,
    pr_active: bool,
    palette: &ThemePalette,
) {
    let expanded = *show_legend || pr_active;
    egui::Area::new(egui::Id::new("canvas_edge_legend"))
        .fixed_pos(Pos2::new(rect.min.x + 14.0, rect.max.y - if expanded { 154.0 } else { 36.0 }))
        .constrain_to(rect)
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(palette.elevated_bg)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let toggle_lbl = if expanded { "Legend ▾" } else { "Legend ▸" };
                        if ui
                            .small_button(
                                egui::RichText::new(toggle_lbl)
                                    .size(10.5)
                                    .strong()
                                    .color(palette.text_primary),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            *show_legend = !*show_legend;
                        }
                    });
                    if expanded {
                        ui.add_space(3.0);
                        let items: &[(&str, Color32, bool)] = &[
                            ("PR Changed / Diff", palette.pr_changed, false),
                            ("Module / Entry", palette.accent, false),
                            ("Import / Dependency", palette.crate_color, false),
                            ("Function Call", palette.fn_color, false),
                            ("Trait Impl (dashed)", palette.trait_color, true),
                            ("Rust ↔ C/C++ FFI", palette.var_color, true),
                            ("Symlink (dashed)", palette.symlink_color, true),
                        ];
                        for (label, col, dashed) in items {
                            ui.horizontal(|ui| {
                                let (swatch_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(18.0, 10.0),
                                    Sense::hover(),
                                );
                                let p = ui.painter_at(swatch_rect);
                                let y = swatch_rect.center().y;
                                if *dashed {
                                    p.line_segment(
                                        [Pos2::new(swatch_rect.min.x, y), Pos2::new(swatch_rect.min.x + 6.0, y)],
                                        Stroke::new(2.0, *col),
                                    );
                                    p.line_segment(
                                        [Pos2::new(swatch_rect.min.x + 10.0, y), Pos2::new(swatch_rect.max.x, y)],
                                        Stroke::new(2.0, *col),
                                    );
                                } else {
                                    p.line_segment(
                                        [Pos2::new(swatch_rect.min.x, y), Pos2::new(swatch_rect.max.x, y)],
                                        Stroke::new(2.2, *col),
                                    );
                                }
                                ui.label(
                                    egui::RichText::new(*label)
                                        .size(10.0)
                                        .color(palette.text_secondary),
                                );
                            });
                        }
                    }
                });
        });
}

fn draw_grid(
    painter: &egui::Painter,
    rect: Rect,
    camera: &CanvasCamera,
    style: CanvasGridStyle,
    palette: &ThemePalette,
) {
    if style == CanvasGridStyle::Solid {
        return;
    }
    let step = (28.0 * camera.zoom).clamp(12.0, 80.0);
    let ox = camera.pan.x.rem_euclid(step);
    let oy = camera.pan.y.rem_euclid(step);

    match style {
        CanvasGridStyle::Dots => {
            let mut x = rect.min.x + ox;
            while x < rect.max.x {
                let mut y = rect.min.y + oy;
                while y < rect.max.y {
                    painter.circle_filled(Pos2::new(x, y), 1.2, palette.canvas_grid);
                    y += step;
                }
                x += step;
            }
        }
        CanvasGridStyle::Lines => {
            let stroke = Stroke::new(1.0_f32, palette.canvas_grid);
            let mut x = rect.min.x + ox;
            while x < rect.max.x {
                painter.line_segment([Pos2::new(x, rect.min.y), Pos2::new(x, rect.max.y)], stroke);
                x += step;
            }
            let mut y = rect.min.y + oy;
            while y < rect.max.y {
                painter.line_segment([Pos2::new(rect.min.x, y), Pos2::new(rect.max.x, y)], stroke);
                y += step;
            }
        }
        CanvasGridStyle::Solid => {}
    }
}

fn draw_edge(
    painter: &egui::Painter,
    start: Pos2,
    end: Pos2,
    stroke: Stroke,
    style: EdgeStyle,
    dashed: bool,
) {
    let points: Vec<Pos2> = match style {
        EdgeStyle::Straight => vec![start, end],
        EdgeStyle::Orthogonal => {
            let mid_x = (start.x + end.x) * 0.5;
            vec![start, Pos2::new(mid_x, start.y), Pos2::new(mid_x, end.y), end]
        }
        EdgeStyle::Bezier => {
            let dx = ((end.x - start.x).abs() * 0.5).max(50.0);
            let c1 = Pos2::new(start.x + dx, start.y);
            let c2 = Pos2::new(end.x - dx, end.y);
            let steps = 18;
            (0..=steps)
                .map(|i| {
                    let t = i as f32 / steps as f32;
                    let mt = 1.0 - t;
                    let x = mt * mt * mt * start.x
                        + 3.0 * mt * mt * t * c1.x
                        + 3.0 * mt * t * t * c2.x
                        + t * t * t * end.x;
                    let y = mt * mt * mt * start.y
                        + 3.0 * mt * mt * t * c1.y
                        + 3.0 * mt * t * t * c2.y
                        + t * t * t * end.y;
                    Pos2::new(x, y)
                })
                .collect()
        }
    };

    if dashed {
        for pair in points.windows(2).step_by(2) {
            painter.line_segment([pair[0], pair[1]], stroke);
        }
    } else {
        painter.add(egui::Shape::line(points.clone(), stroke));
    }

    // Arrowhead
    if points.len() >= 2 {
        let prev = points[points.len() - 2];
        let dir = (end - prev).normalized();
        let perp = Vec2::new(-dir.y, dir.x);
        let tip = end;
        let left = tip - dir * 8.0 + perp * 4.5;
        let right = tip - dir * 8.0 - perp * 4.5;
        painter.add(egui::Shape::convex_polygon(
            vec![tip, left, right],
            stroke.color,
            Stroke::NONE,
        ));
    }
}

fn draw_pill(
    painter: &egui::Painter,
    right_x: f32,
    center_y: f32,
    text: &str,
    bg: Color32,
    zoom: f32,
) -> f32 {
    let font = FontId::new((10.5 * zoom).clamp(7.0, 14.0), FontFamily::Monospace);
    let approx_w = (text.len() as f32) * (6.5 * zoom).clamp(4.5, 9.0) + 12.0 * zoom;
    let h = (18.0 * zoom).clamp(12.0, 24.0);
    let r = Rect::from_min_size(Pos2::new(right_x - approx_w, center_y - h * 0.5), Vec2::new(approx_w, h));
    painter.rect_filled(r, CornerRadius::same(9), bg);
    painter.text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        crate::theme::contrast_on(bg),
    );
    r.min.x - 6.0 * zoom
}

#[allow(clippy::too_many_arguments)]
fn draw_minimap(
    ui: &mut Ui,
    painter: &egui::Painter,
    rect: Rect,
    graph: &ProjectGraph,
    subset: Option<&HashSet<usize>>,
    camera: &mut CanvasCamera,
    card_w: f32,
    palette: &ThemePalette,
) {
    let nodes: Vec<&crate::graph::model::GraphNode> = match subset {
        Some(set) => graph.nodes.iter().filter(|n| set.contains(&n.id)).collect(),
        None => graph.nodes.iter().collect(),
    };
    if nodes.is_empty() || rect.width() < 360.0 || rect.height() < 260.0 {
        return;
    }
    let map_size = Vec2::new(176.0, 112.0);
    let map_rect = Rect::from_min_size(
        Pos2::new(rect.max.x - map_size.x - 16.0, rect.max.y - map_size.y - 54.0),
        map_size,
    );
    painter.rect_filled(map_rect, CornerRadius::same(8), palette.panel_bg);
    painter.rect_stroke(map_rect, CornerRadius::same(8), Stroke::new(1.0_f32, palette.border), StrokeKind::Inside);

    let min_x = nodes.iter().map(|n| n.pos.x).fold(f32::INFINITY, f32::min) - 40.0;
    let min_y = nodes.iter().map(|n| n.pos.y).fold(f32::INFINITY, f32::min) - 40.0;
    let max_x = nodes.iter().map(|n| n.pos.x + card_w).fold(f32::NEG_INFINITY, f32::max) + 40.0;
    let max_y = nodes.iter().map(|n| n.pos.y + 140.0).fold(f32::NEG_INFINITY, f32::max) + 40.0;
    let gw = (max_x - min_x).max(1.0);
    let gh = (max_y - min_y).max(1.0);

    // Sample evenly when graph has > 500 nodes so minimap stays < 0.05ms/frame
    let sample_step = (nodes.len() / 500).max(1);
    for node in nodes.iter().step_by(sample_step) {
        let nx = map_rect.min.x + ((node.pos.x - min_x) / gw) * map_rect.width();
        let ny = map_rect.min.y + ((node.pos.y - min_y) / gh) * map_rect.height();
        let col = if node.kind == NodeKind::Entry {
            palette.entry_color
        } else {
            palette.crate_color
        };
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(nx, ny), Vec2::new(6.0, 4.0)),
            CornerRadius::same(1),
            col,
        );
    }

    // Click on minimap to pan camera
    let resp = ui.interact(map_rect, egui::Id::new("graph_minimap"), Sense::click_and_drag());
    if (resp.clicked() || resp.dragged())
        && let Some(pos) = resp.interact_pointer_pos() {
            let rx = (pos.x - map_rect.min.x) / map_rect.width();
            let ry = (pos.y - map_rect.min.y) / map_rect.height();
            let world_target = Pos2::new(min_x + rx * gw, min_y + ry * gh);
            camera.pan = Vec2::new(
                rect.width() * 0.5 - world_target.x * camera.zoom,
                rect.height() * 0.5 - world_target.y * camera.zoom,
            );
            camera.target_pan = None;
        }
}

fn draw_zoom_controls(
    ui: &mut Ui,
    rect: Rect,
    camera: &mut CanvasCamera,
    graph: &ProjectGraph,
    subset: Option<&HashSet<usize>>,
    settings: &AppSettings,
    palette: &ThemePalette,
) {
    egui::Area::new(egui::Id::new("canvas_zoom_controls"))
        .fixed_pos(Pos2::new(rect.max.x - 192.0, rect.max.y - 44.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(palette.panel_bg)
                .stroke(Stroke::new(1.0_f32, palette.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.small_button(" - ").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            camera.zoom = (camera.zoom * 0.85).clamp(0.15, 3.0);
                        }
                        ui.label(format!("{:.0}%", camera.zoom * 100.0));
                        if ui.small_button(" + ").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            camera.zoom = (camera.zoom * 1.18).clamp(0.15, 3.0);
                        }
                        if ui.small_button("Fit").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            camera.fit_subset(rect, graph, subset, settings.node_density.card_width());
                        }
                    });
                });
        });
}

fn draw_traits_view(
    painter: &egui::Painter,
    rect: Rect,
    graph: &ProjectGraph,
    camera: &CanvasCamera,
    settings: &AppSettings,
    palette: &ThemePalette,
) {
    let mut grouped: BTreeMap<&str, Vec<&crate::parser::TraitImplInfo>> = BTreeMap::new();
    for ti in &graph.trait_impls {
        grouped.entry(ti.trait_name.as_str()).or_default().push(ti);
    }

    if grouped.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "No `impl Trait for Type` blocks found in this project.",
            FontId::new(15.0, FontFamily::Proportional),
            palette.text_muted,
        );
        return;
    }

    let mut y_cursor = 60.0f32;
    let card_w = 240.0f32;
    let corner = CornerRadius::same(8);

    for (trait_name, impls) in grouped {
        let trait_pos = camera.world_to_screen(rect, Pos2::new(60.0, y_cursor));
        let trait_rect = Rect::from_min_size(trait_pos, Vec2::new(card_w * camera.zoom, 68.0 * camera.zoom));

        painter.rect_filled(trait_rect, corner, palette.card_bg);
        painter.rect_stroke(trait_rect, corner, Stroke::new(1.8_f32, palette.trait_color), StrokeKind::Inside);
        painter.text(
            trait_rect.center(),
            Align2::CENTER_CENTER,
            format!("trait {trait_name}"),
            FontId::new((13.5 * camera.zoom).clamp(8.0, 20.0), FontFamily::Monospace),
            palette.trait_color,
        );

        for (idx, ti) in impls.iter().enumerate() {
            let iy = y_cursor + (idx as f32) * 84.0;
            let ipos = camera.world_to_screen(rect, Pos2::new(420.0, iy));
            let irect = Rect::from_min_size(ipos, Vec2::new(card_w * camera.zoom, 64.0 * camera.zoom));
            draw_edge(
                painter,
                Pos2::new(trait_rect.max.x, trait_rect.center().y),
                Pos2::new(irect.min.x, irect.center().y),
                Stroke::new(2.0 * camera.zoom.clamp(0.5, 1.3), palette.trait_color),
                settings.edge_style,
                true,
            );
            painter.rect_filled(irect, corner, palette.card_bg);
            painter.rect_stroke(irect, corner, Stroke::new(1.3_f32, palette.struct_color), StrokeKind::Inside);
            painter.text(
                Pos2::new(irect.min.x + 12.0 * camera.zoom, irect.min.y + 22.0 * camera.zoom),
                Align2::LEFT_CENTER,
                format!("struct {}", ti.target_type),
                FontId::new((13.0 * camera.zoom).clamp(8.0, 18.0), FontFamily::Monospace),
                palette.text_primary,
            );
            painter.text(
                Pos2::new(irect.min.x + 12.0 * camera.zoom, irect.min.y + 44.0 * camera.zoom),
                Align2::LEFT_CENTER,
                format!("{} ({} methods)", short_filename(&ti.rel_path), ti.methods.len()),
                FontId::new((10.5 * camera.zoom).clamp(7.0, 15.0), FontFamily::Monospace),
                palette.text_muted,
            );
        }

        y_cursor += (impls.len().max(1) as f32) * 88.0 + 40.0;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::model::{GraphEdge, GraphNode};

    fn make_chain_graph() -> ProjectGraph {
        let nodes: Vec<GraphNode> = (0..4)
            .map(|id| GraphNode {
                id,
                title: format!("n{id}.rs"),
                subtitle: String::new(),
                kind: if id == 0 {
                    NodeKind::Entry
                } else {
                    NodeKind::Module
                },
                language: crate::parser::SourceLanguage::Rust,
                crate_name: if id < 2 { "crate_a" } else { "crate_b" }.to_owned(),
                module_path: format!("m{id}"),
                file_path: PathBuf::from(format!("src/n{id}.rs")),
                rel_path: format!("src/n{id}.rs"),
                loc: 10,
                complexity: 1,
                unsafe_count: 0,
                symbols: Vec::new(),
                parse_error: None,
                symlink_target: None,
                pos: Pos2::ZERO,
                pinned: false,
            })
            .collect();
        let edges = vec![
            GraphEdge {
                from: 0,
                to: 1,
                kind: EdgeKind::ModuleDecl,
                label: None,
            },
            GraphEdge {
                from: 1,
                to: 2,
                kind: EdgeKind::Import,
                label: None,
            },
            GraphEdge {
                from: 2,
                to: 3,
                kind: EdgeKind::Import,
                label: None,
            },
        ];
        let rel_to_node: HashMap<String, usize> =
            nodes.iter().map(|n| (n.rel_path.clone(), n.id)).collect();
        let mut g = ProjectGraph {
            root: PathBuf::from("."),
            name: "demo".to_owned(),
            has_rust_cargo: true,
            nodes,
            edges,
            incoming_adj: Vec::new(),
            outgoing_adj: Vec::new(),
            crates: Vec::new(),
            trait_impls: Vec::new(),
            path_to_node: HashMap::new(),
            rel_to_node,
        };
        g.rebuild_adjacency();
        g
    }

    #[test]
    fn incremental_explorer_isolates_expands_and_steps_back() {
        let mut g = make_chain_graph();
        let mut inc = IncrementalExplorerState::default();

        // Focus node 1 -> isolates {0, 1, 2}, excluding node 3
        inc.focus_node_one_layer(&mut g, 1, 240.0);
        assert!(inc.active);
        assert_eq!(inc.visible_nodes.len(), 3);
        assert!(inc.visible_nodes.contains(&0));
        assert!(inc.visible_nodes.contains(&1));
        assert!(inc.visible_nodes.contains(&2));
        assert!(!inc.visible_nodes.contains(&3));

        // Expand +1 layer from node 2 -> adds node 3
        let added = inc.expand_node_one_layer(&mut g, 2, true, true, 240.0);
        assert_eq!(added, 1);
        assert!(inc.visible_nodes.contains(&3));
        assert_eq!(inc.depth_steps, 2);

        // Step back -> returns to {0, 1, 2}
        assert!(inc.step_back());
        assert_eq!(inc.visible_nodes.len(), 3);
        assert!(!inc.visible_nodes.contains(&3));

        // Exit -> clears incremental state
        inc.exit();
        assert!(!inc.active);
        assert!(inc.visible_nodes.is_empty());
    }

    #[test]
    fn pr_blast_isolates_pr_changed_base_affected_and_symlinks() {
        let mut g = make_chain_graph();
        // Add an unrelated node (id 4) and a symlink edge (id 3 -> id 2)
        g.nodes.push(GraphNode {
            id: 4,
            title: "src/unrelated.rs".to_owned(),
            subtitle: "crate_b".to_owned(),
            kind: NodeKind::File,
            language: crate::parser::SourceLanguage::Rust,
            crate_name: "crate_b".to_owned(),
            module_path: "m4".to_owned(),
            file_path: PathBuf::from("src/unrelated.rs"),
            rel_path: "src/unrelated.rs".to_owned(),
            loc: 10,
            complexity: 1,
            unsafe_count: 0,
            symbols: Vec::new(),
            parse_error: None,
            symlink_target: None,
            pos: Pos2::new(999.0, 999.0),
            pinned: false,
        });
        g.rel_to_node.insert("src/unrelated.rs".to_owned(), 4);
        g.nodes[3].symlink_target = Some("src/n2.rs".to_owned());
        g.edges.push(GraphEdge {
            from: 3,
            to: 2,
            kind: EdgeKind::Symlink,
            label: Some("symlink → src/n2.rs".to_owned()),
        });
        g.rebuild_adjacency();

        let mut changed_files = HashMap::new();
        changed_files.insert(
            "src/n2.rs".to_owned(),
            FileDiffStats {
                status: GitFileStatus::Modified,
                added: 12,
                deleted: 3,
            },
        );
        let summary = PrDiffSummary {
            pr_label: "Fork alice/fix".to_owned(),
            base_ref: "main".to_owned(),
            head_branch: "fork/alice-fix".to_owned(),
            merge_base: "abc1234".to_owned(),
            is_fork: true,
            changed_files,
        };

        let mut pr = PrBlastState::default();
        pr.activate(&mut g, summary, 240.0);
        assert!(pr.active);
        // Only n2 is PR-changed (orange)
        assert_eq!(pr.pr_changed_nodes.len(), 1);
        assert!(pr.pr_changed_nodes.contains(&2));
        // Direct base impact: n1 (caller), n3 (callee & symlink source)
        assert!(pr.direct_base_nodes.contains(&1));
        assert!(pr.direct_base_nodes.contains(&3));
        // Downstream 2-hop base impact: n0 (caller of n1)
        assert!(pr.downstream_base_nodes.contains(&0));
        // Unrelated node 4 must be hidden
        assert!(!pr.visible_nodes.contains(&4));
        assert_eq!(pr.symlink_edge_count, 1);
        // Spatial ordering: PR-changed (left) < direct base (center) < downstream (right)
        assert!(g.nodes[2].pos.x < g.nodes[1].pos.x);
        assert!(g.nodes[1].pos.x < g.nodes[0].pos.x);

        // Exiting restores original positions and clears PR state
        pr.exit(&mut g);
        assert!(!pr.active);
        assert_eq!(g.nodes[2].pos, Pos2::ZERO);
    }
}
