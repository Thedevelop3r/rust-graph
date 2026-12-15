use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use egui::{Align, CornerRadius, Frame, Key, Layout, RichText, Stroke, Ui};

use crate::cargo_diag::{
    CargoRunKind, CargoRunResult, CargoStreamEvent, run_cargo_diagnostics_streaming,
};
use crate::config::{AppSettings, LayoutAlgorithm, RecentProject, WorkspaceState};
use crate::export::{ExportOptions, export_diagram_to_file_with_palette};
use crate::git::{
    BlameLine, CommitFileChange, DiffRow, FileDiffStats, GitCommit, PrDiffSummary, checkout_branch,
    compute_diff_rows, compute_pr_diff_against_base, create_and_checkout_branch, current_branch,
    delete_local_branch, detect_base_ref, fetch_and_checkout_pr, git_fetch_all, git_pull_current,
    git_stage_all_and_commit, git_stash_pop, git_stash_push, is_git_repo, list_branches,
    list_remote_branches, list_remotes, load_commit_changed_files, load_commit_patch,
    load_file_at_commit, load_file_blame, load_file_history, load_git_heatmap,
    load_git_heatmap_against, load_repo_history, working_tree_changes,
};
use crate::graph::analysis::{compute_audit, compute_blast_radius};
use crate::graph::{GraphAudit, ProjectGraph, apply_layout, build_project_graph};
use crate::ide::{merge_detected_ides, open_in_ide, reveal_in_explorer};
use crate::parser::workspace::{
    ParseProgress, normalize_project_root, parse_workspace_with_progress,
};
use crate::theme::{ThemePalette, apply_fonts, apply_theme};
use crate::ui::code_editor::{
    EditorAction, EditorTab, EditorUiState, format_file_with_rustfmt, show_code_editor,
};
use crate::ui::components::{SPACE_SM, badge_pill, nav_tab_button, section_kicker, surface_card};
use crate::ui::crates_view::{CratesAction, CratesViewState, show_crates_view};
use crate::ui::git_history_view::{
    GitHistoryAction, GitHistoryScope, GitHistoryState, show_git_history_view,
};
use crate::ui::git_ops_modal::{GitOpsAction, GitOpsModalState, GitOpsTab, show_git_ops_modal};
use crate::ui::graph_canvas::{
    CanvasAction, CanvasCamera, GraphOverlayState, NodeContextMenu, show_graph_canvas,
};
use crate::ui::graph_views::{GraphViewMode, TreemapColorBy};
use crate::ui::modals::{
    CommandPaletteState, DiagDrawerAction, ExportModalAction, PaletteAction, SettingsModalAction,
    SettingsModalState, show_command_palette, show_diagnostics_drawer, show_export_modal,
    show_settings_modal,
};
use crate::ui::theme_builder::{ThemeBuilderAction, ThemeBuilderState, show_theme_builder};
use crate::ui::welcome_hub::{HubAction, show_welcome_hub};
use crate::watcher::ProjectWatcher;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTab {
    Graph,
    Code,
    GitHistory,
    Crates,
    Symbols,
}

impl MainTab {
    fn label(self) -> &'static str {
        match self {
            Self::Graph => "Graph",
            Self::Code => "Code",
            Self::GitHistory => "Git History",
            Self::Crates => "Crates",
            Self::Symbols => "Symbols",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SidebarFilterMode {
    #[default]
    All,
    Modified,
    Entries,
    Unsafe,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SidebarSortMode {
    #[default]
    Name,
    Loc,
    Complexity,
    Symbols,
}

impl SidebarSortMode {
    fn label(self) -> &'static str {
        match self {
            Self::Name => "A-Z",
            Self::Loc => "LOC",
            Self::Complexity => "Complx",
            Self::Symbols => "Syms",
        }
    }

    fn next(self) -> Self {
        match self {
            Self::Name => Self::Loc,
            Self::Loc => Self::Complexity,
            Self::Complexity => Self::Symbols,
            Self::Symbols => Self::Name,
        }
    }
}

struct ParseJobResult {
    graph: ProjectGraph,
    audit: GraphAudit,
    git_branch: Option<String>,
    git_branches: Vec<String>,
    is_git: bool,
    git_heatmap: HashMap<String, FileDiffStats>,
}

enum GitViewJobResult {
    Blame {
        epoch: u64,
        path: PathBuf,
        blame: HashMap<usize, BlameLine>,
    },
    History {
        epoch: u64,
        scope: GitHistoryScope,
        file_rel: Option<String>,
        is_git: bool,
        commits: Vec<GitCommit>,
    },
    CommitDiff {
        epoch: u64,
        scope: GitHistoryScope,
        changed_files: Option<Vec<CommitFileChange>>,
        selected_commit_file: Option<String>,
        commit_patch: String,
        old_content: String,
        new_content: String,
        diff_rows: Vec<DiffRow>,
    },
    Heatmap {
        epoch: u64,
        heatmap: HashMap<String, FileDiffStats>,
    },
}

struct GitOpJobResult {
    epoch: u64,
    ok: bool,
    toast: String,
    output: String,
    reload_workspace: bool,
    pr_diff: Option<PrDiffSummary>,
    branch: Option<String>,
    local_branches: Vec<String>,
    remote_branches: Vec<String>,
    remotes: Vec<(String, String)>,
    changes: Vec<(String, String)>,
    heatmap: HashMap<String, FileDiffStats>,
}

pub struct RustGraphApp {
    settings: AppSettings,
    palette: ThemePalette,
    active_tab: MainTab,
    show_hub: bool,

    // Loaded project data (Arc eliminates per-frame deep clones on mega-repos!)
    graph: Option<Arc<ProjectGraph>>,
    cached_sidebar_folders: Vec<(String, Vec<usize>)>,
    cached_sidebar_filter: String,
    cached_sidebar_filter_mode: SidebarFilterMode,
    cached_sidebar_sort_mode: SidebarSortMode,
    cached_sidebar_group_by_crate: bool,
    sidebar_filter_mode: SidebarFilterMode,
    sidebar_sort_mode: SidebarSortMode,
    sidebar_group_by_crate: bool,
    sidebar_pinned_files: Vec<String>,
    sidebar_layout_epoch: u64,
    sidebar_force_open: Option<bool>,
    sidebar_reveal_node: Option<usize>,
    sidebar_reveal_dir: Option<String>,
    workspace_state: WorkspaceState,
    new_bookmark_name: String,
    audit: GraphAudit,
    git_branch: Option<String>,
    git_branches: Vec<String>,
    heatmap_base_ref: Option<String>,
    git_heatmap: HashMap<String, FileDiffStats>,
    pending_pr_blast: Option<PrDiffSummary>,
    loading_project: bool,
    loading_project_name: String,
    parse_progress: Option<Arc<ParseProgress>>,

    // Canvas state
    camera: CanvasCamera,
    selected_node: Option<usize>,
    dragging_node: Option<usize>,
    context_menu: Option<NodeContextMenu>,
    overlays: GraphOverlayState,
    needs_initial_fit: bool,
    last_canvas_rect: egui::Rect,
    sidebar_filter: String,
    symbols_filter: String,

    // Built-in editor state
    editor_tabs: Vec<EditorTab>,
    active_editor_idx: usize,
    show_split_outline: bool,
    editor_ui_state: EditorUiState,

    // Git history & Crates states
    git_history: GitHistoryState,
    crates_state: CratesViewState,

    // Modals & Drawers
    palette_state: CommandPaletteState,
    settings_modal: SettingsModalState,
    theme_builder: ThemeBuilderState,
    git_ops_modal: GitOpsModalState,
    export_modal_open: bool,
    export_options: ExportOptions,
    show_diag_drawer: bool,
    show_diag_raw: bool,
    cargo_running: bool,
    cargo_cancel: Option<Arc<AtomicBool>>,
    cargo_result: CargoRunResult,

    // Background workers & watcher (monotonic epochs drop stale results across workspace switches)
    workspace_epoch: u64,
    cargo_epoch: u64,
    git_op_epoch: u64,
    parse_tx: Sender<(u64, Result<ParseJobResult, String>)>,
    parse_rx: Receiver<(u64, Result<ParseJobResult, String>)>,
    cargo_tx: Sender<(u64, CargoStreamEvent)>,
    cargo_rx: Receiver<(u64, CargoStreamEvent)>,
    git_op_tx: Sender<GitOpJobResult>,
    git_op_rx: Receiver<GitOpJobResult>,
    git_view_tx: Sender<GitViewJobResult>,
    git_view_rx: Receiver<GitViewJobResult>,
    watcher_tx: Sender<Vec<PathBuf>>,
    watcher_rx: Receiver<Vec<PathBuf>>,
    _watcher: Option<ProjectWatcher>,

    // Toast feedback
    toast: Option<(String, Instant)>,
}

impl RustGraphApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut settings = AppSettings::load();
        merge_detected_ides(&mut settings.external_ides);
        let _ = settings.save();

        apply_fonts(&cc.egui_ctx, &settings);
        let palette = apply_theme(&cc.egui_ctx, &settings);

        let (parse_tx, parse_rx) = unbounded();
        let (cargo_tx, cargo_rx) = unbounded();
        let (git_op_tx, git_op_rx) = unbounded();
        let (git_view_tx, git_view_rx) = unbounded();
        let (watcher_tx, watcher_rx) = unbounded();

        Self {
            settings,
            palette,
            active_tab: MainTab::Graph,
            show_hub: true,
            graph: None,
            cached_sidebar_folders: Vec::new(),
            cached_sidebar_filter: String::new(),
            cached_sidebar_filter_mode: SidebarFilterMode::All,
            cached_sidebar_sort_mode: SidebarSortMode::Name,
            cached_sidebar_group_by_crate: false,
            sidebar_filter_mode: SidebarFilterMode::All,
            sidebar_sort_mode: SidebarSortMode::Name,
            sidebar_group_by_crate: false,
            sidebar_pinned_files: Vec::new(),
            sidebar_layout_epoch: 0,
            sidebar_force_open: None,
            sidebar_reveal_node: None,
            sidebar_reveal_dir: None,
            workspace_state: WorkspaceState::default(),
            new_bookmark_name: String::new(),
            audit: GraphAudit::default(),
            git_branch: None,
            git_branches: Vec::new(),
            heatmap_base_ref: None,
            git_heatmap: HashMap::new(),
            pending_pr_blast: None,
            loading_project: false,
            loading_project_name: String::new(),
            parse_progress: None,
            camera: CanvasCamera::default(),
            selected_node: None,
            dragging_node: None,
            context_menu: None,
            overlays: GraphOverlayState::default(),
            needs_initial_fit: false,
            last_canvas_rect: egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 700.0),
            ),
            sidebar_filter: String::new(),
            symbols_filter: String::new(),
            editor_tabs: Vec::new(),
            active_editor_idx: 0,
            show_split_outline: true,
            editor_ui_state: EditorUiState::default(),
            git_history: GitHistoryState::default(),
            crates_state: CratesViewState::default(),
            palette_state: CommandPaletteState::default(),
            settings_modal: SettingsModalState::default(),
            theme_builder: ThemeBuilderState::default(),
            git_ops_modal: GitOpsModalState::default(),
            export_modal_open: false,
            export_options: ExportOptions::default(),
            show_diag_drawer: false,
            show_diag_raw: false,
            cargo_running: false,
            cargo_cancel: None,
            cargo_result: CargoRunResult::default(),
            workspace_epoch: 0,
            cargo_epoch: 0,
            git_op_epoch: 0,
            parse_tx,
            parse_rx,
            cargo_tx,
            cargo_rx,
            git_op_tx,
            git_op_rx,
            git_view_tx,
            git_view_rx,
            watcher_tx,
            watcher_rx,
            _watcher: None,
            toast: None,
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now()));
    }

    fn exit_incremental_mode(&mut self) {
        let prev_mode = if let Some(g_arc) = &mut self.graph {
            let g = Arc::make_mut(g_arc);
            self.overlays.incremental.exit_and_restore(g)
        } else {
            let m = self.overlays.incremental.return_view_mode.take();
            self.overlays.incremental.exit();
            m
        };
        if let Some(mode) = prev_mode {
            self.overlays.view_mode = mode;
        }
        if self.overlays.view_mode == GraphViewMode::Architecture {
            self.needs_initial_fit = true;
        } else {
            self.camera.pan = egui::vec2(18.0, 20.0);
            self.camera.zoom = 0.92;
            self.camera.target_pan = None;
            self.camera.target_zoom = None;
        }
    }

    fn reset_canvas_for_pr(&mut self) {
        self.selected_node = None;
        self.dragging_node = None;
        self.context_menu = None;
        self.overlays.blast_radius_active = false;
        self.overlays.blast_radius = None;
        self.overlays.audit_unsafe = false;
        self.overlays.audit_complexity = false;
        self.overlays.audit_cycles = false;
        self.overlays.audit_orphans = false;
        self.overlays.view_mode = GraphViewMode::Architecture;
        self.active_tab = MainTab::Graph;
        self.camera = CanvasCamera::default();
    }

    fn activate_pr_blast_on_current_graph(&mut self, pr_diff: PrDiffSummary) {
        let card_w = self.settings.node_density.card_width();
        self.reset_canvas_for_pr();
        if let Some(g_arc) = &mut self.graph {
            let g = Arc::make_mut(g_arc);
            if self.overlays.incremental.active {
                self.overlays.incremental.exit_and_restore(g);
            }
            self.overlays.pr_blast.activate(g, pr_diff, card_w);
            let pr_n = self.overlays.pr_blast.pr_changed_nodes.len();
            let base_n = self.overlays.pr_blast.base_affected_count();
            let sym_n = self.overlays.pr_blast.symlink_edge_count;
            if pr_n == 0 {
                self.show_toast(
                    "No source files in the graph differed from the base ref".to_owned(),
                );
            } else {
                self.show_toast(format!(
                    "PR Blast Radius: {pr_n} PR changed (orange), {base_n} base affected, {sym_n} symlink(s)"
                ));
            }
            self.needs_initial_fit = true;
        }
    }

    fn exit_pr_blast_mode(&mut self) {
        if let Some(g_arc) = &mut self.graph {
            let g = Arc::make_mut(g_arc);
            self.overlays.pr_blast.exit(g);
        } else {
            self.overlays.pr_blast.active = false;
        }
        self.needs_initial_fit = true;
    }

    fn open_project(&mut self, input_path: PathBuf) {
        let root = normalize_project_root(&input_path);
        if !root.exists() {
            self.show_toast(format!("Path does not exist: {}", root.display()));
            return;
        }
        let switching_workspace = self.graph.as_ref().is_none_or(|g| g.root != root);
        self.workspace_epoch = self.workspace_epoch.wrapping_add(1);
        let parse_epoch = self.workspace_epoch;
        if switching_workspace {
            if let Some(cancel) = self.cargo_cancel.take() {
                cancel.store(true, Ordering::Relaxed);
            }
            self.cargo_epoch = self.cargo_epoch.wrapping_add(1);
            self.cargo_running = false;
            self.git_op_epoch = self.git_op_epoch.wrapping_add(1);
            self.editor_tabs.clear();
            self.active_editor_idx = 0;
            self.sidebar_pinned_files.clear();
            self.sidebar_filter.clear();
            self.symbols_filter.clear();
            self.cargo_result = CargoRunResult::default();
            self.show_diag_drawer = false;
            self.git_ops_modal = GitOpsModalState::default();
            self.overlays.alt_views = crate::ui::graph_views::AltViewsState::default();
            self.pending_pr_blast = None;
        }
        self.loading_project = true;
        self.loading_project_name = root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("workspace")
            .to_owned();
        let progress = Arc::new(ParseProgress::default());
        self.parse_progress = Some(progress.clone());
        self.show_hub = false;
        self.selected_node = None;
        self.context_menu = None;
        self.overlays.blast_radius_active = false;
        self.overlays.blast_radius = None;
        self.overlays.incremental.exit();
        self.overlays.pr_blast = crate::ui::graph_canvas::PrBlastState::default();

        // Restart file watcher
        self._watcher = ProjectWatcher::start(
            &root,
            self.settings.watcher_debounce_ms,
            self.watcher_tx.clone(),
        )
        .ok();

        let tx = self.parse_tx.clone();
        let layout = self.settings.default_layout;
        let enable_git = self.settings.enable_git_indexing;
        let include_tests = self.settings.include_tests_and_examples;
        let deep_analysis = self.settings.deep_analysis;

        // Use 16MB stack (or 32MB in Deep Analysis) so deep ASTs / large workspaces never overflow Windows thread stack
        let stack_bytes = if deep_analysis {
            32 * 1024 * 1024
        } else {
            16 * 1024 * 1024
        };
        let _ = thread::Builder::new()
            .name("workspace-loader".to_owned())
            .stack_size(stack_bytes)
            .spawn(move || {
                let res = parse_workspace_with_progress(
                    &root,
                    include_tests,
                    deep_analysis,
                    Some(progress),
                )
                .map(|ws| {
                    let graph = build_project_graph(ws, layout);
                    let audit = compute_audit(&graph);
                    let is_git = enable_git && is_git_repo(&graph.root);
                    let git_branch = if is_git {
                        current_branch(&graph.root)
                    } else {
                        None
                    };
                    let git_branches = if is_git {
                        list_branches(&graph.root)
                    } else {
                        Vec::new()
                    };
                    let git_heatmap = if is_git {
                        load_git_heatmap(&graph.root)
                    } else {
                        HashMap::new()
                    };
                    ParseJobResult {
                        graph,
                        audit,
                        git_branch,
                        git_branches,
                        is_git,
                        git_heatmap,
                    }
                })
                .map_err(|e| format!("Failed to parse project: {e}"));
                let _ = tx.send((parse_epoch, res));
            });
    }

    fn poll_background_workers(&mut self, ctx: &egui::Context) {
        while let Ok((epoch, res)) = self.parse_rx.try_recv() {
            if epoch != self.workspace_epoch {
                continue;
            }
            self.loading_project = false;
            self.parse_progress = None;
            match res {
                Ok(mut job) => {
                    let ws_state = WorkspaceState::load(&job.graph.root);
                    ws_state.apply_pinned_to_graph(&mut job.graph);

                    let recent = RecentProject {
                        path: job.graph.root.clone(),
                        name: job.graph.name.clone(),
                        last_opened_unix: chrono::Utc::now().timestamp(),
                        crate_count: job.graph.workspace_crate_count().max(1),
                        file_count: job.graph.nodes.len(),
                        git_branch: job.git_branch.clone(),
                        pinned: false,
                    };
                    self.settings.upsert_recent_project(recent);
                    let _ = self.settings.save();

                    if let (Some([px, py]), Some(z)) = (ws_state.camera_pan, ws_state.camera_zoom) {
                        self.camera.pan = egui::vec2(px, py);
                        self.camera.zoom = z.clamp(0.15, 3.0);
                        self.needs_initial_fit = false;
                    } else {
                        self.needs_initial_fit = true;
                    }

                    self.sidebar_pinned_files = ws_state.pinned_files.clone();
                    self.workspace_state = ws_state;
                    self.git_history = GitHistoryState {
                        is_git_repo: job.is_git,
                        ..GitHistoryState::default()
                    };
                    self.crates_state.selected_crate = None;
                    self.git_branch = job.git_branch;
                    self.git_branches = job.git_branches;
                    self.heatmap_base_ref = None;
                    self.git_heatmap = job.git_heatmap;
                    self.audit = job.audit;

                    // If a PR or Fork-PR was just loaded, reset the canvas cleanly and isolate
                    // only PR-changed/added files (orange) + affected base-branch files.
                    if let Some(pr_diff) = self.pending_pr_blast.take() {
                        let card_w = self.settings.node_density.card_width();
                        self.reset_canvas_for_pr();
                        self.overlays.incremental.exit();
                        self.overlays.pr_blast.activate(&mut job.graph, pr_diff, card_w);
                        self.needs_initial_fit = true;
                        let pr_n = self.overlays.pr_blast.pr_changed_nodes.len();
                        let base_n = self.overlays.pr_blast.base_affected_count();
                        self.show_toast(format!(
                            "PR Blast Radius: {pr_n} PR changed (orange), {base_n} base affected"
                        ));
                    } else if job.graph.nodes.len() > 500 && job.graph.workspace_crate_count() > 1 {
                        // Auto-open mega-repos (> 500 files, multi-crate) in Containers view for instant 60fps clarity
                        self.overlays.view_mode = GraphViewMode::Containers;
                        self.camera.pan = egui::vec2(18.0, 20.0);
                        self.camera.zoom = 0.92;
                        self.needs_initial_fit = false;
                        let unit_plural = if job.graph.has_rust_cargo {
                            "crates"
                        } else {
                            "packages"
                        };
                        self.show_toast(format!(
                            "Loaded {} files ({} {unit_plural}) — opened in Containers view",
                            job.graph.nodes.len(),
                            job.graph.workspace_crate_count()
                        ));
                    }

                    self.graph = Some(Arc::new(job.graph));
                    self.rebuild_sidebar_cache();
                    ctx.request_repaint();
                }
                Err(err) => {
                    self.show_toast(err);
                }
            }
        }

        while let Ok((epoch, ev)) = self.cargo_rx.try_recv() {
            if epoch != self.cargo_epoch {
                continue;
            }
            match ev {
                CargoStreamEvent::Diagnostic(diag) => {
                    if !diag.rendered.is_empty() {
                        if !self.cargo_result.raw_output.is_empty() {
                            self.cargo_result.raw_output.push('\n');
                        }
                        self.cargo_result.raw_output.push_str(&diag.rendered);
                    }
                    self.cargo_result.diagnostics.push(diag);
                    self.cargo_result.rebuild_index();
                }
                CargoStreamEvent::Finished(res) => {
                    self.cargo_running = false;
                    self.cargo_cancel = None;
                    let errs = res
                        .diagnostics
                        .iter()
                        .filter(|d| d.level == crate::cargo_diag::DiagLevel::Error)
                        .count();
                    let warns = res
                        .diagnostics
                        .iter()
                        .filter(|d| d.level == crate::cargo_diag::DiagLevel::Warning)
                        .count();
                    self.show_toast(format!(
                        "{} finished: {} errors, {} warnings",
                        res.command_label, errs, warns
                    ));
                    self.cargo_result = res;
                    self.show_diag_drawer = true;
                }
            }
            ctx.request_repaint();
        }

        while let Ok(res) = self.git_op_rx.try_recv() {
            if res.epoch != self.git_op_epoch {
                continue;
            }
            self.git_ops_modal.running = false;
            self.git_ops_modal.running_label.clear();
            self.git_branch = res.branch;
            self.git_branches = res.local_branches;
            self.git_ops_modal.remote_branches = res.remote_branches;
            self.git_ops_modal.remotes = res.remotes;
            self.git_ops_modal.changes = res.changes;
            self.git_heatmap = res.heatmap;
            if !res.output.is_empty() {
                self.git_ops_modal.last_output = Some((res.ok, res.output));
            }
            if !res.toast.is_empty() {
                self.show_toast(res.toast);
            }
            if res.ok && res.reload_workspace {
                if let Some(pr_diff) = res.pr_diff {
                    self.pending_pr_blast = Some(pr_diff);
                    self.git_ops_modal.open = false;
                }
                self.git_history.loaded_once = false;
                if self.active_tab == MainTab::GitHistory {
                    self.open_repo_git_history();
                }
                if let Some(root) = self.graph.as_ref().map(|g| g.root.clone()) {
                    self.open_project(root);
                }
            } else if res.ok
                && let Some(pr_diff) = res.pr_diff
            {
                self.git_ops_modal.open = false;
                self.activate_pr_blast_on_current_graph(pr_diff);
            }
            ctx.request_repaint();
        }

        while let Ok(res) = self.git_view_rx.try_recv() {
            match res {
                GitViewJobResult::Blame { epoch, path, blame } => {
                    if epoch == self.workspace_epoch
                        && let Some(tab) = self.editor_tabs.iter_mut().find(|t| t.path == path)
                    {
                        tab.blame = blame;
                    }
                }
                GitViewJobResult::History {
                    epoch,
                    scope,
                    file_rel,
                    is_git,
                    commits,
                } => {
                    if epoch == self.workspace_epoch {
                        self.git_history.is_git_repo = is_git;
                        self.git_history.scope = scope;
                        self.git_history.file_rel = file_rel;
                        self.git_history.commits = commits;
                        self.git_history.selected_idx = 0;
                        self.git_history.confirm_restore = false;
                        self.git_history.loaded_once = true;
                        self.git_history.loading = false;
                        self.load_git_diff_for_selected();
                    }
                }
                GitViewJobResult::CommitDiff {
                    epoch,
                    scope,
                    changed_files,
                    selected_commit_file,
                    commit_patch,
                    old_content,
                    new_content,
                    diff_rows,
                } => {
                    if epoch == self.workspace_epoch && self.git_history.scope == scope {
                        if let Some(files) = changed_files {
                            self.git_history.changed_files = files;
                        }
                        if selected_commit_file.is_some() || scope == GitHistoryScope::RepoLog {
                            self.git_history.selected_commit_file = selected_commit_file;
                        }
                        self.git_history.commit_patch = commit_patch;
                        self.git_history.old_content = old_content;
                        self.git_history.new_content = new_content;
                        self.git_history.diff_rows = diff_rows;
                        self.git_history.loading = false;
                    }
                }
                GitViewJobResult::Heatmap { epoch, heatmap } => {
                    if epoch == self.workspace_epoch {
                        self.git_heatmap = heatmap;
                    }
                }
            }
            ctx.request_repaint();
        }

        while let Ok(changed_paths) = self.watcher_rx.try_recv() {
            // Notify open editor tabs of external changes (normalize CRLF/LF before comparing)
            for tab in &mut self.editor_tabs {
                if changed_paths.iter().any(|p| p == &tab.path)
                    && let Ok(disk_raw) = fs::read_to_string(&tab.path)
                {
                    let (disk, uses_crlf) =
                        crate::ui::code_editor::normalize_line_endings(&disk_raw);
                    if disk != tab.content {
                        if tab.is_dirty() {
                            tab.external_change_detected = true;
                        } else {
                            tab.uses_crlf = uses_crlf;
                            tab.content = disk.clone();
                            tab.saved_content = disk;
                        }
                    }
                }
            }
            if self.settings.auto_reload_on_save
                && !self.loading_project
                && let Some(root) = self.graph.as_ref().map(|g| g.root.clone())
            {
                self.open_project(root);
            }
        }
    }

    fn open_file_in_editor(&mut self, path: &Path, line: usize) {
        if line > 1 {
            self.editor_ui_state.scroll_to_line = Some(line);
            self.editor_ui_state.highlighted_line = Some(line);
        } else {
            self.editor_ui_state.highlighted_line = None;
        }
        self.editor_ui_state.highlighted_symbol = None;
        if let Some(idx) = self.editor_tabs.iter().position(|t| t.path == path) {
            self.active_editor_idx = idx;
            self.editor_tabs[idx].cursor_line = line;
            self.active_tab = MainTab::Code;
            return;
        }
        let Ok(raw_content) = fs::read_to_string(path) else {
            self.show_toast(format!("Could not read {}", path.display()));
            return;
        };
        let (content, uses_crlf) =
            crate::ui::code_editor::normalize_line_endings(&raw_content);
        let rel_path = self
            .graph
            .as_ref()
            .and_then(|g| path.strip_prefix(&g.root).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| path.to_string_lossy().replace('\\', "/"));

        // Load Git blame asynchronously so opening files in large repos never stalls the UI thread
        if let Some(root) = self.graph.as_ref().map(|g| g.root.clone()) {
            let tx = self.git_view_tx.clone();
            let epoch = self.workspace_epoch;
            let file_path = path.to_path_buf();
            let rel_clone = rel_path.clone();
            thread::spawn(move || {
                let blame = load_file_blame(&root, &rel_clone);
                let _ = tx.send(GitViewJobResult::Blame {
                    epoch,
                    path: file_path,
                    blame,
                });
            });
        }

        self.editor_tabs.push(EditorTab {
            path: path.to_path_buf(),
            rel_path,
            content: content.clone(),
            saved_content: content,
            uses_crlf,
            cursor_line: line.max(1),
            external_change_detected: false,
            blame: HashMap::new(),
        });
        self.active_editor_idx = self.editor_tabs.len() - 1;
        self.active_tab = MainTab::Code;
    }

    fn open_repo_git_history(&mut self) {
        let Some(root) = self.graph.as_ref().map(|g| g.root.clone()) else {
            return;
        };
        self.git_history.scope = GitHistoryScope::RepoLog;
        self.git_history.loaded_once = true;
        self.git_history.loading = true;
        let tx = self.git_view_tx.clone();
        let epoch = self.workspace_epoch;
        thread::spawn(move || {
            let is_git = is_git_repo(&root);
            let commits = if is_git {
                load_repo_history(&root, 80)
            } else {
                Vec::new()
            };
            let _ = tx.send(GitViewJobResult::History {
                epoch,
                scope: GitHistoryScope::RepoLog,
                file_rel: None,
                is_git,
                commits,
            });
        });
    }

    fn open_git_history_for(&mut self, rel_path: String) {
        let Some(root) = self.graph.as_ref().map(|g| g.root.clone()) else {
            return;
        };
        self.git_history.scope = GitHistoryScope::SingleFile;
        self.git_history.file_rel = Some(rel_path.clone());
        self.git_history.loaded_once = true;
        self.git_history.loading = true;
        self.active_tab = MainTab::GitHistory;
        let tx = self.git_view_tx.clone();
        let epoch = self.workspace_epoch;
        thread::spawn(move || {
            let is_git = is_git_repo(&root);
            let commits = if is_git {
                load_file_history(&root, &rel_path, 80)
            } else {
                Vec::new()
            };
            let _ = tx.send(GitViewJobResult::History {
                epoch,
                scope: GitHistoryScope::SingleFile,
                file_rel: Some(rel_path),
                is_git,
                commits,
            });
        });
    }

    fn load_git_diff_for_selected(&mut self) {
        let Some(root) = self.graph.as_ref().map(|g| g.root.clone()) else {
            return;
        };
        if self.git_history.commits.is_empty() {
            self.git_history.diff_rows.clear();
            self.git_history.changed_files.clear();
            self.git_history.commit_patch.clear();
            return;
        }
        let idx = self
            .git_history
            .selected_idx
            .min(self.git_history.commits.len() - 1);
        let cur_oid = self.git_history.commits[idx].oid.clone();
        let prev_oid = self.git_history.commits.get(idx + 1).map(|c| c.oid.clone());
        let scope = self.git_history.scope;
        let preferred_commit_file = self.git_history.selected_commit_file.clone();
        let single_file_rel = self.git_history.file_rel.clone();
        self.git_history.loading = true;
        let tx = self.git_view_tx.clone();
        let epoch = self.workspace_epoch;

        thread::spawn(move || match scope {
            GitHistoryScope::RepoLog => {
                let changed_files = load_commit_changed_files(&root, &cur_oid);
                let commit_patch = load_commit_patch(&root, &cur_oid);
                let target_file = preferred_commit_file
                    .as_ref()
                    .filter(|f| changed_files.iter().any(|cf| &cf.path == *f))
                    .cloned()
                    .or_else(|| {
                        changed_files
                            .iter()
                            .find(|cf| cf.path.ends_with(".rs"))
                            .or_else(|| changed_files.first())
                            .map(|cf| cf.path.clone())
                    });
                let (old_content, new_content, diff_rows) = if let Some(ref rel) = target_file {
                    let parent_spec = format!("{cur_oid}~1");
                    let new_c = load_file_at_commit(&root, &cur_oid, rel).unwrap_or_default();
                    let old_c = load_file_at_commit(&root, &parent_spec, rel).unwrap_or_default();
                    let rows = compute_diff_rows(&old_c, &new_c);
                    (old_c, new_c, rows)
                } else {
                    (String::new(), String::new(), Vec::new())
                };
                let _ = tx.send(GitViewJobResult::CommitDiff {
                    epoch,
                    scope,
                    changed_files: Some(changed_files),
                    selected_commit_file: target_file,
                    commit_patch,
                    old_content,
                    new_content,
                    diff_rows,
                });
            }
            GitHistoryScope::SingleFile => {
                let Some(rel) = single_file_rel else {
                    return;
                };
                let new_content = load_file_at_commit(&root, &cur_oid, &rel).unwrap_or_default();
                let old_content = if let Some(ref poid) = prev_oid {
                    load_file_at_commit(&root, poid, &rel).unwrap_or_default()
                } else {
                    String::new()
                };
                let diff_rows = compute_diff_rows(&old_content, &new_content);
                let _ = tx.send(GitViewJobResult::CommitDiff {
                    epoch,
                    scope,
                    changed_files: None,
                    selected_commit_file: Some(rel),
                    commit_patch: String::new(),
                    old_content,
                    new_content,
                    diff_rows,
                });
            }
        });
    }

    fn launch_ide_by_id(&mut self, ide_id: &str, path: &Path, line: usize) {
        if let Some(ide) = self
            .settings
            .external_ides
            .iter()
            .find(|i| i.id == ide_id)
            .cloned()
        {
            match open_in_ide(&ide, path, line) {
                Ok(()) => self.show_toast(format!("Opened in {}", ide.name)),
                Err(e) => self.show_toast(format!("{e}")),
            }
        }
    }

    fn run_cargo(&mut self, kind: CargoRunKind, package: Option<String>) {
        let Some(root) = self.graph.as_ref().map(|g| g.root.clone()) else {
            return;
        };
        if self.cargo_running {
            return;
        }
        self.cargo_running = true;
        self.show_diag_drawer = true;
        self.cargo_result = CargoRunResult::default();
        self.cargo_epoch = self.cargo_epoch.wrapping_add(1);
        let epoch = self.cargo_epoch;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cargo_cancel = Some(cancel.clone());
        let tx = self.cargo_tx.clone();
        thread::spawn(move || {
            run_cargo_diagnostics_streaming(&root, kind, package.as_deref(), cancel, |ev| {
                let _ = tx.send((epoch, ev));
            });
        });
    }

    fn open_git_ops_modal(&mut self, tab: GitOpsTab) {
        self.git_ops_modal.open = true;
        self.git_ops_modal.tab = tab;
        self.run_git_op(GitOpsAction::RefreshMetadata);
    }

    fn run_git_op(&mut self, action: GitOpsAction) {
        let Some(root) = self.graph.as_ref().map(|g| g.root.clone()) else {
            return;
        };
        if self.git_ops_modal.running {
            return;
        }
        let (stash_first, action) = match action {
            GitOpsAction::StashAndRun(inner) => (true, *inner),
            GitOpsAction::ForceRun(inner) => (false, *inner),
            other => {
                let mutates_head = matches!(
                    other,
                    GitOpsAction::CheckoutBranch { .. }
                        | GitOpsAction::CreateBranch(_)
                        | GitOpsAction::FetchAndCheckoutPr { .. }
                        | GitOpsAction::PullCurrent
                );
                if mutates_head {
                    let dirty_tabs = self.editor_tabs.iter().filter(|t| t.is_dirty()).count();
                    let dirty_wt = self.git_ops_modal.changes.len();
                    if dirty_wt > 0 || dirty_tabs > 0 {
                        let mut parts = Vec::new();
                        if dirty_wt > 0 {
                            parts.push(format!("{dirty_wt} uncommitted working-tree file(s)"));
                        }
                        if dirty_tabs > 0 {
                            parts.push(format!("{dirty_tabs} unsaved editor tab(s)"));
                        }
                        self.git_ops_modal.pending_dirty_reason = format!(
                            "Checkout guard: {} detected. Stash changes before switching?",
                            parts.join(" and ")
                        );
                        self.git_ops_modal.pending_dirty_action = Some(other);
                        return;
                    }
                }
                (false, other)
            }
        };

        let label = match &action {
            GitOpsAction::RefreshMetadata => "Refreshing Git status...".to_owned(),
            GitOpsAction::CheckoutBranch { branch, .. } => format!("Switching to {branch}..."),
            GitOpsAction::CreateBranch(b) => format!("Creating branch {b}..."),
            GitOpsAction::DeleteBranch(b) => format!("Deleting branch {b}..."),
            GitOpsAction::FetchAll => "Fetching all remotes...".to_owned(),
            GitOpsAction::PullCurrent => "Pulling current branch...".to_owned(),
            GitOpsAction::StashPush(_) => "Stashing changes...".to_owned(),
            GitOpsAction::StashPop => "Popping stash...".to_owned(),
            GitOpsAction::StageAllAndCommit(_) => "Staging & committing...".to_owned(),
            GitOpsAction::FetchAndCheckoutPr { input, .. } => format!("Fetching PR {input}..."),
            GitOpsAction::InspectBranchDiffOnCanvas { .. } => {
                "Computing PR blast radius...".to_owned()
            }
            GitOpsAction::StashAndRun(_) | GitOpsAction::ForceRun(_) => {
                "Running Git operation...".to_owned()
            }
        };
        self.git_ops_modal.running = true;
        self.git_ops_modal.running_label = label;
        self.git_op_epoch = self.git_op_epoch.wrapping_add(1);
        let op_epoch = self.git_op_epoch;

        let tx = self.git_op_tx.clone();
        thread::spawn(move || {
            if stash_first
                && let Err(e) = git_stash_push(&root, "Auto-stash before checkout")
            {
                let res = GitOpJobResult {
                    epoch: op_epoch,
                    ok: false,
                    toast: format!("Auto-stash failed: {e}"),
                    output: e,
                    reload_workspace: false,
                    pr_diff: None,
                    branch: current_branch(&root),
                    local_branches: list_branches(&root),
                    remote_branches: list_remote_branches(&root),
                    remotes: list_remotes(&root),
                    changes: working_tree_changes(&root),
                    heatmap: load_git_heatmap(&root),
                };
                let _ = tx.send(res);
                return;
            }
            let (ok, toast, output, reload_workspace, pr_diff) = match action {
                GitOpsAction::RefreshMetadata => (true, String::new(), String::new(), false, None),
                GitOpsAction::CheckoutBranch { branch, is_remote } => {
                    match checkout_branch(&root, &branch, is_remote) {
                        Ok(out) => (
                            true,
                            format!("Switched to branch {branch}"),
                            if out.is_empty() {
                                format!("Switched to {branch}")
                            } else {
                                out
                            },
                            true,
                            None,
                        ),
                        Err(e) => (false, format!("Switch failed: {e}"), e, false, None),
                    }
                }
                GitOpsAction::CreateBranch(name) => {
                    match create_and_checkout_branch(&root, &name, None) {
                        Ok(out) => (
                            true,
                            format!("Created & switched to {name}"),
                            if out.is_empty() {
                                format!("Created branch {name}")
                            } else {
                                out
                            },
                            true,
                            None,
                        ),
                        Err(e) => (false, format!("Create branch failed: {e}"), e, false, None),
                    }
                }
                GitOpsAction::DeleteBranch(name) => {
                    match delete_local_branch(&root, &name, false) {
                        Ok(out) => (true, format!("Deleted branch {name}"), out, false, None),
                        Err(e) => (false, format!("Delete failed: {e}"), e, false, None),
                    }
                }
                GitOpsAction::FetchAll => match git_fetch_all(&root) {
                    Ok(out) => (
                        true,
                        "Fetched all remotes".to_owned(),
                        if out.is_empty() {
                            "All remotes up to date.".to_owned()
                        } else {
                            out
                        },
                        false,
                        None,
                    ),
                    Err(e) => (false, format!("Fetch failed: {e}"), e, false, None),
                },
                GitOpsAction::PullCurrent => match git_pull_current(&root) {
                    Ok(out) => (true, "Pulled latest changes".to_owned(), out, true, None),
                    Err(e) => (false, format!("Pull failed: {e}"), e, false, None),
                },
                GitOpsAction::StashPush(msg) => match git_stash_push(&root, &msg) {
                    Ok(out) => (
                        true,
                        "Stashed working tree changes".to_owned(),
                        out,
                        true,
                        None,
                    ),
                    Err(e) => (false, format!("Stash failed: {e}"), e, false, None),
                },
                GitOpsAction::StashPop => match git_stash_pop(&root) {
                    Ok(out) => (true, "Restored latest stash".to_owned(), out, true, None),
                    Err(e) => (false, format!("Stash pop failed: {e}"), e, false, None),
                },
                GitOpsAction::StageAllAndCommit(msg) => match git_stage_all_and_commit(&root, &msg)
                {
                    Ok(out) => (true, "Committed changes".to_owned(), out, true, None),
                    Err(e) => (false, format!("Commit failed: {e}"), e, false, None),
                },
                GitOpsAction::FetchAndCheckoutPr {
                    input,
                    remote,
                    custom_local_branch,
                } => match fetch_and_checkout_pr(
                    &root,
                    &input,
                    &remote,
                    custom_local_branch.as_deref(),
                ) {
                    Ok((branch_name, out, diff)) => (
                        true,
                        format!("Checked out PR on branch {branch_name}"),
                        if out.is_empty() {
                            format!("Checked out {branch_name}")
                        } else {
                            out
                        },
                        true,
                        Some(diff),
                    ),
                    Err(e) => (false, format!("PR checkout failed: {e}"), e, false, None),
                },
                GitOpsAction::InspectBranchDiffOnCanvas { base_ref } => {
                    let head = current_branch(&root).unwrap_or_else(|| "HEAD".to_owned());
                    let resolved_base = detect_base_ref(
                        &root,
                        if base_ref.is_empty() {
                            None
                        } else {
                            Some(base_ref.as_str())
                        },
                        &head,
                    );
                    let is_fork = head.starts_with("fork/");
                    let label = format!("Branch {head}");
                    let diff = compute_pr_diff_against_base(
                        &root,
                        &resolved_base,
                        "HEAD",
                        label,
                        is_fork,
                    );
                    (
                        true,
                        format!(
                            "Loaded diff vs {resolved_base} ({} changed files)",
                            diff.changed_files.len()
                        ),
                        String::new(),
                        false,
                        Some(diff),
                    )
                }
                GitOpsAction::StashAndRun(_) | GitOpsAction::ForceRun(_) => {
                    (true, String::new(), String::new(), false, None)
                }
            };

            let res = GitOpJobResult {
                epoch: op_epoch,
                ok,
                toast,
                output,
                reload_workspace,
                pr_diff,
                branch: current_branch(&root),
                local_branches: list_branches(&root),
                remote_branches: list_remote_branches(&root),
                remotes: list_remotes(&root),
                changes: working_tree_changes(&root),
                heatmap: load_git_heatmap(&root),
            };
            let _ = tx.send(res);
        });
    }

    fn show_top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_toolbar")
            .frame(
                Frame::new()
                    .fill(self.palette.panel_bg)
                    .stroke(Stroke::new(1.0_f32, self.palette.border))
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ctx, |ui| {
                // Uniform 26px control height so every button, nav tab, menu_button,
                // and ComboBox on both left and right sides aligns to the exact same centerline.
                ui.spacing_mut().interact_size.y = 26.0;
                ui.spacing_mut().button_padding = egui::vec2(9.0, 4.0);
                ui.horizontal_centered(|ui| {
                    ui.set_height(28.0);
                    // Brand geometric node-graph icon + title
                    let (logo_rect, logo_resp) =
                        ui.allocate_exact_size(egui::vec2(24.0, 22.0), egui::Sense::click());
                    let lp = ui.painter_at(logo_rect);
                    let c0 = egui::pos2(logo_rect.min.x + 6.0, logo_rect.center().y);
                    let c1 = egui::pos2(logo_rect.max.x - 5.0, logo_rect.min.y + 5.0);
                    let c2 = egui::pos2(logo_rect.max.x - 5.0, logo_rect.max.y - 5.0);
                    lp.line_segment([c0, c1], Stroke::new(1.8_f32, self.palette.accent));
                    lp.line_segment([c0, c2], Stroke::new(1.8_f32, self.palette.trait_color));
                    lp.circle_filled(c0, 4.5, self.palette.accent);
                    lp.circle_filled(c1, 3.2, self.palette.crate_color);
                    lp.circle_filled(c2, 3.2, self.palette.trait_color);

                    let brand_clicked = logo_resp.clicked()
                        || ui
                            .add(
                                egui::Label::new(
                                    RichText::new("rust-graph")
                                        .size(16.5)
                                        .strong()
                                        .color(self.palette.text_primary),
                                )
                                .sense(egui::Sense::click()),
                            )
                            .on_hover_text("Return to Project Hub")
                            .clicked();
                    if brand_clicked {
                        self.show_hub = true;
                    }

                    if let Some(g) = &self.graph {
                        ui.separator();
                        let short_proj = truncate_toolbar(&g.name, 22);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(short_proj).monospace().strong().size(12.5),
                                )
                                .fill(self.palette.elevated_bg)
                                .min_size(egui::vec2(0.0, 26.0)),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(format!("{} — Click to switch project", g.name))
                            .clicked()
                        {
                            self.show_hub = !self.show_hub;
                        }

                        if let Some(br) = self.git_branch.clone() {
                            let short_br = truncate_toolbar(&br, 20);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("⎇ {short_br}"))
                                            .monospace()
                                            .size(11.5)
                                            .color(self.palette.accent),
                                    )
                                    .fill(self.palette.accent_soft)
                                    .stroke(Stroke::new(0.8_f32, self.palette.accent))
                                    .min_size(egui::vec2(0.0, 26.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(format!(
                                    "Branch: {br}\nClick to switch branch, sync, or pull PRs"
                                ))
                                .clicked()
                            {
                                self.open_git_ops_modal(GitOpsTab::Branches);
                            }
                        }

                        if !self.show_hub {
                            ui.separator();
                            for (idx, tab) in [
                                MainTab::Graph,
                                MainTab::Code,
                                MainTab::GitHistory,
                                MainTab::Crates,
                                MainTab::Symbols,
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                let active = self.active_tab == tab;
                                let has_rust_cargo = self
                                    .graph
                                    .as_ref()
                                    .is_some_and(|gr| gr.has_rust_cargo);
                                let label = if tab == MainTab::Crates && !has_rust_cargo {
                                    "Packages"
                                } else {
                                    tab.label()
                                };
                                let hint = format!("{label} (Ctrl+{})", idx + 1);
                                if nav_tab_button(ui, label, active, &hint, &self.palette)
                                    .clicked()
                                {
                                    self.active_tab = tab;
                                    if tab == MainTab::GitHistory && !self.git_history.loaded_once {
                                        self.open_repo_git_history();
                                    }
                                }
                            }
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().interact_size.y = 26.0;
                        if ui
                            .add(egui::Button::new("Settings").min_size(egui::vec2(0.0, 26.0)))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.settings_modal.open = true;
                        }

                        let theme_label =
                            if self.settings.theme_mode == crate::config::ThemeMode::Custom {
                                self.settings
                                    .active_custom_theme
                                    .as_deref()
                                    .unwrap_or("Custom")
                                    .to_owned()
                            } else {
                                self.settings.theme_mode.label().to_owned()
                            };
                        if ui
                            .add(egui::Button::new(theme_label).min_size(egui::vec2(0.0, 26.0)))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Toggle Dark / Light variant of current theme")
                            .clicked()
                        {
                            self.settings.theme_mode.toggle();
                            self.palette = apply_theme(ctx, &self.settings);
                            let _ = self.settings.save();
                        }

                        let add_btn = egui::Button::new(
                            RichText::new("+ Add Project")
                                .strong()
                                .color(self.palette.accent),
                        )
                        .fill(self.palette.accent_soft)
                        .stroke(Stroke::new(1.0_f32, self.palette.accent))
                        .min_size(egui::vec2(0.0, 26.0));
                        if ui
                            .add(add_btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                            && let Some(dir) = rfd::FileDialog::new().pick_folder()
                        {
                            self.open_project(dir);
                        }

                        if self.graph.is_some() && !self.show_hub {
                            let search_btn = egui::Button::new(
                                RichText::new("Search files, symbols...   Ctrl+K")
                                    .size(12.0)
                                    .color(self.palette.text_muted),
                            )
                            .fill(self.palette.canvas_bg)
                            .stroke(Stroke::new(1.0_f32, self.palette.border))
                            .min_size(egui::vec2(0.0, 26.0));
                            if ui
                                .add(search_btn)
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.palette_state.open = true;
                            }

                            // Native Cargo runner is available only for Rust / hybrid Cargo projects
                            if self.graph.as_ref().is_some_and(|g| g.has_rust_cargo) {
                                ui.separator();
                                let cargo_btn = ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Cargo ▾")
                                                .size(12.0)
                                                .color(self.palette.text_primary),
                                        )
                                        .min_size(egui::vec2(0.0, 26.0)),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                let cargo_popup_id = ui.make_persistent_id("top_cargo_popup");
                                if cargo_btn.clicked() {
                                    ui.memory_mut(|m| m.toggle_popup(cargo_popup_id));
                                }
                                egui::popup_below_widget(
                                    ui,
                                    cargo_popup_id,
                                    &cargo_btn,
                                    egui::PopupCloseBehavior::CloseOnClick,
                                    |ui| {
                                        ui.set_min_width(175.0);
                                        if ui.button("▶ cargo check").clicked() {
                                            self.run_cargo(CargoRunKind::Check, None);
                                        }
                                        if ui.button("▶ cargo clippy").clicked() {
                                            self.run_cargo(CargoRunKind::Clippy, None);
                                        }
                                        if ui.button("▶ cargo test").clicked() {
                                            self.run_cargo(CargoRunKind::Test, None);
                                        }
                                        ui.separator();
                                        ui.checkbox(
                                            &mut self.show_diag_drawer,
                                            "Show Diagnostics Drawer",
                                        );
                                    },
                                );
                            }

                            // Layout selector when on Graph tab (consistent 26px height!)
                            if self.active_tab == MainTab::Graph {
                                let cur_layout = self.settings.default_layout;
                                let layout_btn = ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(format!("{} ▾", cur_layout.label()))
                                                .size(12.0)
                                                .color(self.palette.text_primary),
                                        )
                                        .min_size(egui::vec2(124.0, 26.0)),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text("Switch Graph Layout Algorithm");
                                let layout_popup_id = ui.make_persistent_id("top_layout_popup");
                                if layout_btn.clicked() {
                                    ui.memory_mut(|m| m.toggle_popup(layout_popup_id));
                                }
                                egui::popup_below_widget(
                                    ui,
                                    layout_popup_id,
                                    &layout_btn,
                                    egui::PopupCloseBehavior::CloseOnClick,
                                    |ui| {
                                        ui.set_min_width(150.0);
                                        for alg in [
                                            LayoutAlgorithm::Hierarchical,
                                            LayoutAlgorithm::LayeredCrates,
                                            LayoutAlgorithm::ForceDirected,
                                        ] {
                                            if ui
                                                .selectable_value(
                                                    &mut self.settings.default_layout,
                                                    alg,
                                                    alg.label(),
                                                )
                                                .changed()
                                            {
                                                if let Some(g_arc) = &mut self.graph {
                                                    let g = Arc::make_mut(g_arc);
                                                    for n in &mut g.nodes {
                                                        n.pinned = false;
                                                    }
                                                    apply_layout(
                                                        g,
                                                        alg,
                                                        self.settings.node_density.card_width(),
                                                    );
                                                    self.needs_initial_fit = true;
                                                }
                                                let _ = self.settings.save();
                                            }
                                        }
                                    },
                                );
                            }
                        }
                    });
                });
            });
    }

    fn rebuild_sidebar_cache(&mut self) {
        self.cached_sidebar_folders.clear();
        self.cached_sidebar_filter = self.sidebar_filter.clone();
        self.cached_sidebar_filter_mode = self.sidebar_filter_mode;
        self.cached_sidebar_sort_mode = self.sidebar_sort_mode;
        self.cached_sidebar_group_by_crate = self.sidebar_group_by_crate;
        let Some(graph) = &self.graph else {
            return;
        };
        let filter = self.sidebar_filter.to_lowercase();
        let mut grouped: std::collections::BTreeMap<String, Vec<usize>> =
            std::collections::BTreeMap::new();
        for node in &graph.nodes {
            if !filter.is_empty()
                && !node.rel_path.to_lowercase().contains(&filter)
                && !node.crate_name.to_lowercase().contains(&filter)
            {
                continue;
            }
            match self.sidebar_filter_mode {
                SidebarFilterMode::All => {}
                SidebarFilterMode::Modified => {
                    let is_mod = self
                        .git_heatmap
                        .get(&node.rel_path)
                        .is_some_and(|s| s.status != crate::git::GitFileStatus::Unchanged);
                    if !is_mod {
                        continue;
                    }
                }
                SidebarFilterMode::Entries => {
                    if node.kind != crate::graph::NodeKind::Entry {
                        continue;
                    }
                }
                SidebarFilterMode::Unsafe => {
                    if node.unsafe_count == 0 {
                        continue;
                    }
                }
            }
            let group_key = if self.sidebar_group_by_crate {
                format!("crate::{}", node.crate_name)
            } else {
                node.rel_path
                    .rsplit_once('/')
                    .map(|(d, _)| d.to_owned())
                    .unwrap_or_else(|| ".".to_owned())
            };
            grouped.entry(group_key).or_default().push(node.id);
        }
        let sort_mode = self.sidebar_sort_mode;
        for ids in grouped.values_mut() {
            ids.sort_by(|&a, &b| {
                let na = &graph.nodes[a];
                let nb = &graph.nodes[b];
                match sort_mode {
                    SidebarSortMode::Name => na.rel_path.cmp(&nb.rel_path),
                    SidebarSortMode::Loc => nb
                        .loc
                        .cmp(&na.loc)
                        .then_with(|| na.rel_path.cmp(&nb.rel_path)),
                    SidebarSortMode::Complexity => nb
                        .complexity
                        .cmp(&na.complexity)
                        .then_with(|| na.rel_path.cmp(&nb.rel_path)),
                    SidebarSortMode::Symbols => nb
                        .symbols
                        .len()
                        .cmp(&na.symbols.len())
                        .then_with(|| na.rel_path.cmp(&nb.rel_path)),
                }
            });
        }
        self.cached_sidebar_folders = grouped.into_iter().collect();
    }

    fn show_left_sidebar(&mut self, ctx: &egui::Context) {
        let Some(graph) = self.graph.as_ref().map(Arc::clone) else {
            return;
        };
        if self.sidebar_filter != self.cached_sidebar_filter
            || self.sidebar_filter_mode != self.cached_sidebar_filter_mode
            || self.sidebar_sort_mode != self.cached_sidebar_sort_mode
            || self.sidebar_group_by_crate != self.cached_sidebar_group_by_crate
        {
            self.rebuild_sidebar_cache();
        }
        let mut open_editor_path: Option<PathBuf> = None;
        let mut open_ide_req: Option<(String, PathBuf)> = None;
        let mut open_git_rel: Option<String> = None;
        let mut select_node_id: Option<usize> = None;
        let mut isolate_one_layer_id: Option<usize> = None;
        let mut blast_radius_id: Option<usize> = None;
        let mut open_dossier_id: Option<usize> = None;
        let mut copy_rel_path: Option<String> = None;
        let mut reveal_disk_path: Option<PathBuf> = None;
        let mut toggle_pin_rel: Option<String> = None;

        // Precompute diagnostic severity per rel_path for instant row badges
        let mut diag_status: HashMap<&str, bool> = HashMap::new(); // true = error, false = warning
        for d in &self.cargo_result.diagnostics {
            if let Some(rel) = d.file_rel.as_deref() {
                let is_err = d.level == crate::cargo_diag::DiagLevel::Error;
                diag_status
                    .entry(rel)
                    .and_modify(|e| *e = *e || is_err)
                    .or_insert(is_err);
            }
        }
        let modified_count = self
            .git_heatmap
            .values()
            .filter(|s| s.status != crate::git::GitFileStatus::Unchanged)
            .count();
        let total_loc: usize = graph.nodes.iter().map(|n| n.loc).sum();

        let force_open_this_frame = self.sidebar_force_open.take();
        let reveal_node_this_frame = self.sidebar_reveal_node.take();
        let reveal_dir_this_frame = self.sidebar_reveal_dir.take();

        let exp_cfg = self.settings.explorer_sidebar.clone();
        let exp_font = egui::FontId::new(exp_cfg.font_size, exp_cfg.font_family.egui_family());
        egui::SidePanel::left(format!("project_explorer_{}", self.sidebar_layout_epoch))
            .resizable(true)
            .default_width(exp_cfg.width)
            .min_width(190.0)
            .max_width(440.0)
            .frame(
                Frame::new()
                    .fill(self.palette.panel_bg)
                    .stroke(Stroke::new(1.0_f32, self.palette.border))
                    .inner_margin(egui::Margin::symmetric(10, 10)),
            )
            .show(ctx, |ui| {
                apply_sidebar_typography(ui, &exp_cfg);
                // Strictly bound content width so long paths in mega-repos (like rustc)
                // can NEVER blow out the sidebar width or create a black gap.
                let panel_w = ui.available_width();
                ui.set_max_width(panel_w);

                // 1. Workspace Hero Summary Card
                Frame::new()
                    .fill(self.palette.elevated_bg)
                    .stroke(Stroke::new(1.0_f32, self.palette.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("PROJECT EXPLORER")
                                    .size(10.0)
                                    .strong()
                                    .color(self.palette.accent),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if let Some(br) = &self.git_branch {
                                    badge_pill(
                                        ui,
                                        br,
                                        self.palette.crate_color,
                                        self.palette.panel_bg,
                                        Some(self.palette.border),
                                    );
                                }
                            });
                        });
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(&graph.name)
                                .size(14.5)
                                .strong()
                                .color(self.palette.text_primary),
                        );
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            let loc_lbl = if total_loc >= 1000 {
                                format!("{:.1}k LOC", total_loc as f32 / 1000.0)
                            } else {
                                format!("{total_loc} LOC")
                            };
                            badge_pill(
                                ui,
                                &format!("{} crates", graph.workspace_crate_count().max(1)),
                                self.palette.text_secondary,
                                self.palette.panel_bg,
                                Some(self.palette.border),
                            );
                            badge_pill(
                                ui,
                                &format!("{} files", graph.nodes.len()),
                                self.palette.text_secondary,
                                self.palette.panel_bg,
                                Some(self.palette.border),
                            );
                            badge_pill(
                                ui,
                                &loc_lbl,
                                self.palette.fn_color,
                                self.palette.panel_bg,
                                Some(self.palette.border),
                            );
                        });
                        // Show language mix pills on hybrid or non-Rust repositories
                        let lang_summary = graph.language_summary();
                        if lang_summary.len() > 1
                            || lang_summary
                                .first()
                                .is_some_and(|(l, _)| *l != crate::parser::SourceLanguage::Rust)
                        {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                for (lang, count) in lang_summary.iter().take(5) {
                                    badge_pill(
                                        ui,
                                        &format!("{} {count}", lang.badge()),
                                        self.palette.trait_color,
                                        self.palette.panel_bg,
                                        Some(self.palette.border),
                                    );
                                }
                            });
                        }
                    });

                ui.add_space(8.0);

                // 2. Action Toolbar: Expand All, Collapse All, Reveal Active, Group By, Sort
                Frame::new()
                    .fill(self.palette.canvas_bg)
                    .stroke(Stroke::new(1.0_f32, self.palette.border))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if ui
                                .small_button("⊞")
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Expand All Folders")
                                .clicked()
                            {
                                self.sidebar_force_open = Some(true);
                            }
                            if ui
                                .small_button("⊟")
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Collapse All Folders")
                                .clicked()
                            {
                                self.sidebar_force_open = Some(false);
                            }
                            if ui
                                .small_button("◎")
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Reveal Active / Selected File")
                                .clicked()
                            {
                                let active_nid = if self.active_tab == MainTab::Code {
                                    self.editor_tabs
                                        .get(self.active_editor_idx)
                                        .and_then(|t| graph.path_to_node.get(&t.path).copied())
                                        .or(self.selected_node)
                                } else {
                                    self.selected_node
                                };
                                if let Some(nid) = active_nid
                                    && let Some(n) = graph.node_by_id(nid)
                                {
                                    let grp = if self.sidebar_group_by_crate {
                                        format!("crate::{}", n.crate_name)
                                    } else {
                                        n.rel_path
                                            .rsplit_once('/')
                                            .map(|(d, _)| d.to_owned())
                                            .unwrap_or_else(|| ".".to_owned())
                                    };
                                    self.sidebar_filter.clear();
                                    self.sidebar_filter_mode = SidebarFilterMode::All;
                                    self.sidebar_reveal_node = Some(nid);
                                    self.sidebar_reveal_dir = Some(grp);
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .small_button(format!("⇅ {}", self.sidebar_sort_mode.label()))
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text("Sort files: Name / LOC / Complexity / Symbols")
                                    .clicked()
                                {
                                    self.sidebar_sort_mode = self.sidebar_sort_mode.next();
                                }
                                let pkg_word = if graph.has_rust_cargo {
                                    "Crates"
                                } else {
                                    "Packages"
                                };
                                let grp_lbl = if self.sidebar_group_by_crate {
                                    pkg_word
                                } else {
                                    "Folders"
                                };
                                if ui
                                    .small_button(grp_lbl)
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(format!("Toggle grouping between Folders and {pkg_word}"))
                                    .clicked()
                                {
                                    self.sidebar_group_by_crate = !self.sidebar_group_by_crate;
                                }
                            });
                        });
                    });

                ui.add_space(6.0);

                // 3. Search input with inline clear button
                ui.horizontal(|ui| {
                    let clear_w = if self.sidebar_filter.is_empty() { 0.0 } else { 24.0 };
                    ui.add(
                        egui::TextEdit::singleline(&mut self.sidebar_filter)
                            .hint_text("Search files or crates...")
                            .desired_width((panel_w - clear_w - 6.0).max(80.0)),
                    );
                    if !self.sidebar_filter.is_empty()
                        && ui
                            .small_button("×")
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Clear search")
                            .clicked()
                    {
                        self.sidebar_filter.clear();
                    }
                });
                ui.add_space(5.0);

                // 4. Quick Filter Chips
                let git_chip_lbl = if modified_count > 0 {
                    format!("Git {modified_count}")
                } else {
                    "Git".to_owned()
                };
                ui.horizontal(|ui| {
                    for (mode, lbl, tip) in [
                        (SidebarFilterMode::All, "All".to_owned(), "Show all files"),
                        (SidebarFilterMode::Modified, git_chip_lbl, "Only Git-modified files"),
                        (SidebarFilterMode::Entries, "★ Entry".to_owned(), "Only crate entry points (main.rs / lib.rs)"),
                        (SidebarFilterMode::Unsafe, "! Unsafe".to_owned(), "Only files with unsafe blocks"),
                    ] {
                        let active = self.sidebar_filter_mode == mode;
                        let btn = egui::Button::new(
                            RichText::new(lbl).size(10.5).strong().color(if active {
                                self.palette.accent
                            } else {
                                self.palette.text_secondary
                            }),
                        )
                        .fill(if active {
                            self.palette.accent_soft
                        } else {
                            self.palette.elevated_bg
                        })
                        .stroke(if active {
                            Stroke::new(1.0_f32, self.palette.accent)
                        } else {
                            Stroke::new(0.6_f32, self.palette.border)
                        })
                        .corner_radius(CornerRadius::same(10));
                        if ui
                            .add(btn)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            self.sidebar_filter_mode = mode;
                        }
                    }
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                let is_mega_repo = graph.nodes.len() > 300;
                let max_folders = if self.sidebar_filter.is_empty() && is_mega_repo {
                    180
                } else {
                    400
                };
                let total_folders = self.cached_sidebar_folders.len();

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(panel_w - 8.0);

                        // 5. Pinned / Favorite Files Shelf
                        if !self.sidebar_pinned_files.is_empty() {
                            Frame::new()
                                .fill(self.palette.elevated_bg)
                                .stroke(Stroke::new(0.8_f32, self.palette.border))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(6, 5))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(
                                        RichText::new("★ PINNED FILES")
                                            .size(9.5)
                                            .strong()
                                            .color(self.palette.warning),
                                    );
                                    for pinned_rel in self.sidebar_pinned_files.clone() {
                                        if let Some(&nid) = graph.rel_to_node.get(&pinned_rel)
                                            && let Some(node) = graph.node_by_id(nid)
                                        {
                                            let short = node
                                                .rel_path
                                                .rsplit('/')
                                                .next()
                                                .unwrap_or(&node.rel_path);
                                            ui.horizontal(|ui| {
                                                let r = ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(format!("★ {short}"))
                                                                .font(egui::FontId::new(11.5, egui::FontFamily::Monospace))
                                                                .color(self.palette.text_primary),
                                                        )
                                                        .fill(if self.selected_node == Some(nid) {
                                                            self.palette.accent_soft
                                                        } else {
                                                            egui::Color32::TRANSPARENT
                                                        })
                                                        .stroke(Stroke::NONE)
                                                        .truncate(),
                                                    )
                                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                    .on_hover_text(&node.rel_path);
                                                if r.clicked() {
                                                    select_node_id = Some(nid);
                                                }
                                                if r.double_clicked() {
                                                    open_editor_path = Some(node.file_path.clone());
                                                }
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    if ui
                                                        .small_button("×")
                                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                        .on_hover_text("Unpin file")
                                                        .clicked()
                                                    {
                                                        toggle_pin_rel = Some(pinned_rel);
                                                    }
                                                });
                                            });
                                        }
                                    }
                                });
                            ui.add_space(6.0);
                        }

                        if self.cached_sidebar_folders.is_empty() {
                            ui.add_space(16.0);
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("No matching files")
                                        .strong()
                                        .color(self.palette.text_secondary),
                                );
                                ui.label(
                                    RichText::new("Try clearing the search or filter chips.")
                                        .small()
                                        .color(self.palette.text_muted),
                                );
                            });
                        }

                        // 6. Styled Folder / Crate Tree
                        for (folder_idx, (dir, node_ids)) in self
                            .cached_sidebar_folders
                            .iter()
                            .take(max_folders)
                            .enumerate()
                        {
                            let folder_loc: usize = node_ids
                                .iter()
                                .filter_map(|&id| graph.node_by_id(id))
                                .map(|n| n.loc)
                                .sum();
                            let short_dir = if dir.chars().count() > 24 {
                                let tail: String = dir
                                    .chars()
                                    .rev()
                                    .take(21)
                                    .collect::<String>()
                                    .chars()
                                    .rev()
                                    .collect();
                                format!("…{tail}")
                            } else {
                                dir.clone()
                            };
                            let default_open =
                                !is_mega_repo || !self.sidebar_filter.is_empty() || folder_idx < 3;
                            let open_override = if reveal_dir_this_frame.as_deref() == Some(dir.as_str()) {
                                Some(true)
                            } else {
                                force_open_this_frame
                            };
                            let header_label = if self.sidebar_group_by_crate {
                                format!("{short_dir}  ({})", node_ids.len())
                            } else {
                                format!("{short_dir}/  ({})", node_ids.len())
                            };
                            let mut header = egui::CollapsingHeader::new(
                                RichText::new(header_label)
                                    .font(exp_font.clone())
                                    .strong()
                                    .color(if self.sidebar_group_by_crate {
                                        self.palette.entry_color
                                    } else {
                                        self.palette.text_secondary
                                    }),
                            )
                            .id_salt((self.sidebar_group_by_crate, dir))
                            .default_open(default_open);
                            if let Some(open_val) = open_override {
                                header = header.open(Some(open_val));
                            }
                            let hdr_res = header.show(ui, |ui| {
                                for &nid in node_ids.iter().take(120) {
                                    let Some(node) = graph.node_by_id(nid) else {
                                        continue;
                                    };
                                    let selected = self.selected_node == Some(node.id);
                                    let is_pinned = self
                                        .sidebar_pinned_files
                                        .iter()
                                        .any(|p| p == &node.rel_path);
                                    let short = node
                                        .rel_path
                                        .rsplit('/')
                                        .next()
                                        .unwrap_or(&node.rel_path);
                                    let git_tag = self.git_heatmap.get(&node.rel_path).and_then(|s| match s.status {
                                        crate::git::GitFileStatus::Modified => Some(("M", self.palette.warning)),
                                        crate::git::GitFileStatus::Added => Some(("A", self.palette.success)),
                                        crate::git::GitFileStatus::Removed => Some(("D", self.palette.error)),
                                        crate::git::GitFileStatus::Unchanged => None,
                                    });
                                    let diag_err = diag_status.get(node.rel_path.as_str()).copied();

                                    let is_pr_changed = self.overlays.pr_blast.active
                                        && self.overlays.pr_blast.pr_changed_nodes.contains(&node.id);
                                    let is_symlink = node.symlink_target.is_some();
                                    let icon = if is_symlink {
                                        "↪"
                                    } else if node.kind == crate::graph::NodeKind::Entry {
                                        "★"
                                    } else if short == "mod.rs" {
                                        "◈"
                                    } else {
                                        "▪"
                                    };
                                    let text_col = if is_pr_changed {
                                        self.palette.pr_changed
                                    } else if diag_err == Some(true) {
                                        self.palette.error
                                    } else if is_symlink {
                                        self.palette.symlink_color
                                    } else if node.kind == crate::graph::NodeKind::Entry {
                                        self.palette.entry_color
                                    } else if let Some((_, gc)) = git_tag {
                                        gc
                                    } else {
                                        self.palette.text_primary
                                    };

                                    let row_frame = Frame::new()
                                        .fill(if selected {
                                            self.palette.accent_soft
                                        } else if is_pr_changed {
                                            self.palette.pr_card_bg()
                                        } else {
                                            egui::Color32::TRANSPARENT
                                        })
                                        .stroke(if selected {
                                            Stroke::new(0.8_f32, self.palette.accent)
                                        } else if is_pr_changed {
                                            Stroke::new(0.8_f32, self.palette.pr_changed)
                                        } else {
                                            Stroke::NONE
                                        })
                                        .corner_radius(CornerRadius::same(5))
                                        .inner_margin(egui::Margin::symmetric(5, 2));

                                    let symlink_tip = node
                                        .symlink_target
                                        .as_deref()
                                        .map(|t| format!("\nSymlink → {t}"))
                                        .unwrap_or_default();
                                    let resp = row_frame
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let btn = ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(format!("{icon} {short}"))
                                                                .font(exp_font.clone())
                                                                .color(text_col),
                                                        )
                                                        .fill(egui::Color32::TRANSPARENT)
                                                        .stroke(Stroke::NONE)
                                                        .truncate(),
                                                    )
                                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                    .on_hover_text(format!(
                                                        "{}  ({}){} \n{} LOC • {} symbols • complexity {}\n{} callers • {} dependencies",
                                                        node.rel_path,
                                                        node.crate_name,
                                                        symlink_tip,
                                                        node.loc,
                                                        node.symbols.len(),
                                                        node.complexity,
                                                        graph.incoming_edges(node.id).len(),
                                                        graph.outgoing_edges(node.id).len(),
                                                    ));
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    ui.label(
                                                        RichText::new(format!("{}", node.loc))
                                                            .font(egui::FontId::new(9.5, egui::FontFamily::Monospace))
                                                            .color(self.palette.text_muted),
                                                    );
                                                    if let Some((g_ch, g_col)) = git_tag {
                                                        ui.label(
                                                            RichText::new(g_ch)
                                                                .font(egui::FontId::new(9.5, egui::FontFamily::Monospace))
                                                                .strong()
                                                                .color(g_col),
                                                        );
                                                    }
                                                    if node.unsafe_count > 0 {
                                                        ui.label(
                                                            RichText::new("!")
                                                                .font(egui::FontId::new(10.0, egui::FontFamily::Monospace))
                                                                .strong()
                                                                .color(self.palette.error),
                                                        );
                                                    }
                                                    if let Some(is_err) = diag_err {
                                                        ui.label(
                                                            RichText::new("●")
                                                                .size(8.5)
                                                                .color(if is_err { self.palette.error } else { self.palette.warning }),
                                                        );
                                                    }
                                                });
                                                btn
                                            })
                                            .inner
                                        })
                                        .inner;

                                    if reveal_node_this_frame == Some(node.id) {
                                        resp.scroll_to_me(Some(Align::Center));
                                    }
                                    if resp.clicked() {
                                        select_node_id = Some(node.id);
                                        if self.active_tab == MainTab::Code {
                                            open_editor_path = Some(node.file_path.clone());
                                        } else if self.active_tab == MainTab::GitHistory {
                                            open_git_rel = Some(node.rel_path.clone());
                                        }
                                    }
                                    if resp.double_clicked() {
                                        open_editor_path = Some(node.file_path.clone());
                                    }
                                    resp.context_menu(|ui| {
                                        ui.menu_button("Open With ▶", |ui| {
                                            for ide in &self.settings.external_ides {
                                                if ui.button(&ide.name).clicked() {
                                                    open_ide_req = Some((
                                                        ide.id.clone(),
                                                        node.file_path.clone(),
                                                    ));
                                                    ui.close_menu();
                                                }
                                            }
                                        });
                                        ui.separator();
                                        if ui.button("Open in Built-in Editor").clicked() {
                                            open_editor_path = Some(node.file_path.clone());
                                            ui.close_menu();
                                        }
                                        let pin_lbl = if is_pinned {
                                            "Unpin File"
                                        } else {
                                            "Pin File to Top ★"
                                        };
                                        if ui.button(pin_lbl).clicked() {
                                            toggle_pin_rel = Some(node.rel_path.clone());
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui.button("Go 1 Layer Deep (Incremental)").clicked() {
                                            isolate_one_layer_id = Some(node.id);
                                            ui.close_menu();
                                        }
                                        if ui.button("Focus Blast Radius").clicked() {
                                            blast_radius_id = Some(node.id);
                                            ui.close_menu();
                                        }
                                        if ui.button("View Plain-English Dossier").clicked() {
                                            open_dossier_id = Some(node.id);
                                            ui.close_menu();
                                        }
                                        if ui.button("View Git History").clicked() {
                                            open_git_rel = Some(node.rel_path.clone());
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui.button("Copy Relative Path").clicked() {
                                            copy_rel_path = Some(node.rel_path.clone());
                                            ui.close_menu();
                                        }
                                        if ui.button("Reveal in Explorer").clicked() {
                                            reveal_disk_path = Some(node.file_path.clone());
                                            ui.close_menu();
                                        }
                                    });
                                }
                            });
                            hdr_res.header_response.on_hover_text(format!(
                                "{dir}\n{} files • {folder_loc} LOC",
                                node_ids.len()
                            ));
                        }
                        if total_folders > max_folders {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!(
                                    "Showing {max_folders} of {total_folders} groups. Use search above."
                                ))
                                .small()
                                .color(self.palette.text_muted),
                            );
                        }
                    });
            });

        if let Some(rel) = toggle_pin_rel {
            if let Some(pos) = self.sidebar_pinned_files.iter().position(|p| p == &rel) {
                self.sidebar_pinned_files.remove(pos);
            } else {
                self.sidebar_pinned_files.push(rel);
            }
            self.workspace_state.pinned_files = self.sidebar_pinned_files.clone();
            let _ = self.workspace_state.save(&graph.root);
        }
        if let Some(nid) = select_node_id {
            self.selected_node = Some(nid);
            if let Some(n) = graph.node_by_id(nid) {
                let card_w = self.settings.node_density.card_width();
                let center = n.pos + egui::vec2(card_w * 0.5, 65.0);
                self.camera
                    .fly_to(self.last_canvas_rect, center, self.camera.zoom.max(0.85));
            }
        }
        if let Some(p) = open_editor_path {
            self.open_file_in_editor(&p, 1);
        }
        if let Some((ide_id, p)) = open_ide_req {
            self.launch_ide_by_id(&ide_id, &p, 1);
        }
        if let Some(rel) = open_git_rel {
            self.open_git_history_for(rel);
        }
        if let Some(nid) = isolate_one_layer_id {
            if !self.overlays.incremental.active {
                self.overlays.incremental.return_view_mode = Some(self.overlays.view_mode);
            }
            self.active_tab = MainTab::Graph;
            self.overlays.view_mode = GraphViewMode::Architecture;
            self.selected_node = Some(nid);
            let card_w = self.settings.node_density.card_width();
            if let Some(g_arc) = &mut self.graph {
                let g = Arc::make_mut(g_arc);
                self.overlays
                    .incremental
                    .focus_node_one_layer(g, nid, card_w);
                self.camera.fit_subset(
                    self.last_canvas_rect,
                    g,
                    Some(&self.overlays.incremental.visible_nodes),
                    card_w,
                );
            }
        }
        if let Some(nid) = blast_radius_id {
            self.active_tab = MainTab::Graph;
            self.overlays.view_mode = GraphViewMode::Architecture;
            self.selected_node = Some(nid);
            let blast = compute_blast_radius(&graph, nid, self.settings.blast_radius_hops);
            self.overlays.blast_radius = Some(blast);
            self.overlays.blast_radius_active = true;
        }
        if let Some(nid) = open_dossier_id {
            self.active_tab = MainTab::Graph;
            self.overlays.view_mode = GraphViewMode::Dossier;
            self.selected_node = Some(nid);
        }
        if let Some(rel) = copy_rel_path {
            ctx.copy_text(rel.clone());
            self.show_toast(format!("Copied path: {rel}"));
        }
        if let Some(p) = reveal_disk_path
            && let Err(e) = reveal_in_explorer(&p)
        {
            self.show_toast(format!("{e}"));
        }
    }

    fn show_graph_secondary_bar(&mut self, ctx: &egui::Context) {
        if self.show_hub || self.graph.is_none() || self.active_tab != MainTab::Graph {
            return;
        }
        egui::TopBottomPanel::top("graph_secondary_bar")
            .frame(
                Frame::new()
                    .fill(self.palette.elevated_bg)
                    .stroke(Stroke::new(1.0_f32, self.palette.border))
                    .inner_margin(egui::Margin::symmetric(12, 5)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 26.0;
                ui.spacing_mut().button_padding = egui::vec2(9.0, 4.0);
                ui.horizontal_centered(|ui| {
                    ui.set_height(28.0);

                    // 1. View Selector Dropdown (all 21 Graph & Non-Graph views)
                    let view_btn = ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!(
                                    "View: {} ▾",
                                    self.overlays.view_mode.label()
                                ))
                                .size(12.0)
                                .strong()
                                .color(self.palette.accent),
                            )
                            .fill(self.palette.accent_soft)
                            .stroke(Stroke::new(1.0_f32, self.palette.accent))
                            .min_size(egui::vec2(170.0, 26.0)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("Select any Graph or Non-Graph Analytics visualization");
                    let view_popup_id = ui.make_persistent_id("graph_view_selector_popup");
                    if view_btn.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(view_popup_id));
                    }
                    egui::popup_below_widget(
                        ui,
                        view_popup_id,
                        &view_btn,
                        egui::PopupCloseBehavior::CloseOnClick,
                        |ui| {
                            ui.set_min_width(360.0);
                            ui.columns(2, |cols| {
                                cols[0].vertical(|ui| {
                                    section_kicker(ui, "GRAPH & FLOW VIEWS", &self.palette);
                                    ui.add_space(4.0);
                                    for &mode in GraphViewMode::graph_modes() {
                                        let active = self.overlays.view_mode == mode;
                                        if ui
                                            .selectable_label(active, mode.label())
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                            && !active
                                        {
                                            self.overlays.view_mode = mode;
                                            self.camera.pan = egui::vec2(18.0, 20.0);
                                            self.camera.zoom = 0.92;
                                            self.camera.target_pan = None;
                                            self.camera.target_zoom = None;
                                        }
                                    }
                                });
                                cols[1].vertical(|ui| {
                                    section_kicker(ui, "NON-GRAPH & ANALYTICS", &self.palette);
                                    ui.add_space(4.0);
                                    for &mode in GraphViewMode::non_graph_modes() {
                                        let active = self.overlays.view_mode == mode;
                                        if ui
                                            .selectable_label(active, mode.label())
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                            && !active
                                        {
                                            self.overlays.view_mode = mode;
                                            self.camera.pan = egui::vec2(18.0, 20.0);
                                            self.camera.zoom = 0.92;
                                            self.camera.target_pan = None;
                                            self.camera.target_zoom = None;
                                        }
                                    }
                                });
                            });
                        },
                    );

                    ui.separator();

                    // 2. Contextual Overlays / Mode Options
                    match self.overlays.view_mode {
                        GraphViewMode::Architecture => {
                            let active_ov_count = [
                                self.overlays.git_heatmap_active,
                                self.overlays.audit_unsafe,
                                self.overlays.audit_complexity,
                                self.overlays.audit_cycles,
                                self.overlays.audit_orphans,
                            ]
                            .into_iter()
                            .filter(|&b| b)
                            .count();
                            let ov_lbl = if active_ov_count > 0 {
                                format!("Overlays ({active_ov_count}) ▾")
                            } else {
                                "Overlays ▾".to_owned()
                            };
                            let ov_btn = ui
                                .add(
                                    egui::Button::new(RichText::new(ov_lbl).size(12.0).color(
                                        if active_ov_count > 0 {
                                            self.palette.accent
                                        } else {
                                            self.palette.text_primary
                                        },
                                    ))
                                    .fill(if active_ov_count > 0 {
                                        self.palette.accent_soft
                                    } else {
                                        self.palette.panel_bg
                                    })
                                    .min_size(egui::vec2(0.0, 26.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Toggle Git Heatmap and Rust Code Audit overlays");
                            let ov_popup_id = ui.make_persistent_id("graph_overlays_popup");
                            if ov_btn.clicked() {
                                ui.memory_mut(|m| m.toggle_popup(ov_popup_id));
                            }
                            egui::popup_below_widget(
                                ui,
                                ov_popup_id,
                                &ov_btn,
                                egui::PopupCloseBehavior::CloseOnClickOutside,
                                |ui| {
                                    ui.set_min_width(185.0);
                                    section_kicker(ui, "VISUAL OVERLAYS", &self.palette);
                                    ui.add_space(4.0);
                                    ui.checkbox(
                                        &mut self.overlays.git_heatmap_active,
                                        "Git Heatmap",
                                    );
                                    ui.checkbox(&mut self.overlays.audit_unsafe, "unsafe Blocks");
                                    ui.checkbox(&mut self.overlays.audit_complexity, "Complexity");
                                    ui.checkbox(&mut self.overlays.audit_cycles, "Circular Deps");
                                    ui.checkbox(
                                        &mut self.overlays.audit_orphans,
                                        "Unused / Orphans",
                                    );
                                },
                            );

                            if self.overlays.blast_radius_active
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Reset Focus ×")
                                                .size(12.0)
                                                .color(self.palette.accent),
                                        )
                                        .min_size(egui::vec2(0.0, 26.0)),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                            {
                                self.overlays.blast_radius_active = false;
                                self.overlays.blast_radius = None;
                            }
                        }
                        GraphViewMode::Treemap => {
                            let color_btn = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!(
                                            "Color: {} ▾",
                                            self.overlays.alt_views.treemap_color_by.label()
                                        ))
                                        .size(12.0),
                                    )
                                    .min_size(egui::vec2(0.0, 26.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            let color_popup_id = ui.make_persistent_id("treemap_color_popup");
                            if color_btn.clicked() {
                                ui.memory_mut(|m| m.toggle_popup(color_popup_id));
                            }
                            egui::popup_below_widget(
                                ui,
                                color_popup_id,
                                &color_btn,
                                egui::PopupCloseBehavior::CloseOnClick,
                                |ui| {
                                    ui.set_min_width(145.0);
                                    for mode in [
                                        TreemapColorBy::Complexity,
                                        TreemapColorBy::Unsafe,
                                        TreemapColorBy::GitStatus,
                                        TreemapColorBy::Crate,
                                    ] {
                                        ui.selectable_value(
                                            &mut self.overlays.alt_views.treemap_color_by,
                                            mode,
                                            mode.label(),
                                        );
                                    }
                                },
                            );
                        }
                        GraphViewMode::Containers => {
                            if ui
                                .add(
                                    egui::Button::new("Expand All").min_size(egui::vec2(0.0, 26.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                                && let Some(g) = &self.graph
                            {
                                for n in &g.nodes {
                                    self.overlays
                                        .alt_views
                                        .expanded_crates
                                        .insert(n.crate_name.clone());
                                }
                            }
                            if ui
                                .add(
                                    egui::Button::new("Collapse All")
                                        .min_size(egui::vec2(0.0, 26.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.overlays.alt_views.expanded_crates.clear();
                            }
                        }
                        GraphViewMode::ExecutionStory => {
                            if ui
                                .add(
                                    egui::Button::new("Reset to Entry")
                                        .min_size(egui::vec2(0.0, 26.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.overlays.alt_views.story_root_node = None;
                            }
                        }
                        GraphViewMode::DepMatrix => {
                            let by_folder = self.overlays.alt_views.dsm_by_folder;
                            let lbl = if by_folder {
                                "Grouping: Folders"
                            } else {
                                "Grouping: Crates"
                            };
                            if ui
                                .add(egui::Button::new(lbl).min_size(egui::vec2(0.0, 26.0)))
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.overlays.alt_views.dsm_by_folder = !by_folder;
                            }
                        }
                        GraphViewMode::Sunburst => {
                            if self.overlays.alt_views.sunburst_drill_crate.is_some()
                                && ui
                                    .add(
                                        egui::Button::new("← Reset Zoom")
                                            .min_size(egui::vec2(0.0, 26.0)),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                            {
                                self.overlays.alt_views.sunburst_drill_crate = None;
                            }
                        }
                        GraphViewMode::FlameIcicle
                            if self.overlays.alt_views.icicle_drill_crate.is_some()
                                && ui
                                    .add(
                                        egui::Button::new("← Reset Zoom")
                                            .min_size(egui::vec2(0.0, 26.0)),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked() =>
                        {
                            self.overlays.alt_views.icicle_drill_crate = None;
                        }
                        _ => {}
                    }

                    ui.separator();

                    // 3. Analysis Dropdown (Deep Analysis + Include Tests + Re-parse)
                    let analysis_lbl = if self.settings.deep_analysis {
                        "Analysis (Deep) ▾"
                    } else {
                        "Analysis ▾"
                    };
                    let analysis_btn = ui
                        .add(
                            egui::Button::new(RichText::new(analysis_lbl).size(12.0).color(
                                if self.settings.deep_analysis {
                                    self.palette.accent
                                } else {
                                    self.palette.text_primary
                                },
                            ))
                            .fill(if self.settings.deep_analysis {
                                self.palette.accent_soft
                            } else {
                                self.palette.panel_bg
                            })
                            .min_size(egui::vec2(0.0, 26.0)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("Configure Deep Analysis and re-parse workspace");
                    let analysis_popup_id = ui.make_persistent_id("graph_analysis_popup");
                    if analysis_btn.clicked() {
                        ui.memory_mut(|m| m.toggle_popup(analysis_popup_id));
                    }
                    let mut trigger_reparse = false;
                    egui::popup_below_widget(
                        ui,
                        analysis_popup_id,
                        &analysis_btn,
                        egui::PopupCloseBehavior::CloseOnClickOutside,
                        |ui| {
                            ui.set_min_width(235.0);
                            section_kicker(ui, "PARSER & ANALYSIS", &self.palette);
                            ui.add_space(4.0);
                            if ui
                                .checkbox(
                                    &mut self.settings.deep_analysis,
                                    "Deep Analysis (full AST up to 4 MB)",
                                )
                                .changed()
                            {
                                let _ = self.settings.save();
                            }
                            if ui
                                .checkbox(
                                    &mut self.settings.include_tests_and_examples,
                                    "Include tests/, benches/, examples/",
                                )
                                .changed()
                            {
                                let _ = self.settings.save();
                            }
                            ui.add_space(6.0);
                            if ui
                                .add(
                                    egui::Button::new("⟳ Re-parse Project")
                                        .min_size(egui::vec2(ui.available_width(), 26.0)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                trigger_reparse = true;
                            }
                        },
                    );
                    if trigger_reparse
                        && let Some(root) = self.graph.as_ref().map(|g| g.root.clone())
                    {
                        self.open_project(root);
                    }

                    // 4. Right-aligned Export Action
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().interact_size.y = 26.0;
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Export ↗")
                                        .size(12.0)
                                        .strong()
                                        .color(self.palette.text_primary),
                                )
                                .fill(self.palette.panel_bg)
                                .stroke(Stroke::new(1.0_f32, self.palette.border_strong))
                                .min_size(egui::vec2(84.0, 26.0)),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Export architecture diagram as SVG, 2x PNG, or Mermaid")
                            .clicked()
                        {
                            self.export_options.use_dark_theme = self.palette.is_dark;
                            self.export_modal_open = true;
                        }
                    });
                });
            });
    }

    fn show_right_inspector(&mut self, ctx: &egui::Context) {
        if self.active_tab != MainTab::Graph {
            return;
        }
        let Some(graph) = self.graph.clone() else {
            return;
        };

        let mut open_editor: Option<(PathBuf, usize)> = None;
        let mut open_ide: Option<(String, PathBuf, usize)> = None;
        let mut open_git: Option<String> = None;
        let mut focus_node: Option<usize> = None;
        let mut isolate_layer_node: Option<usize> = None;
        let mut expand_layer_node: Option<usize> = None;

        let insp_cfg = self.settings.inspector_sidebar.clone();
        egui::SidePanel::right(format!("node_inspector_{}", self.sidebar_layout_epoch))
            .resizable(true)
            .default_width(insp_cfg.width)
            .min_width(220.0)
            .max_width(520.0)
            .show(ctx, |ui| {
                apply_sidebar_typography(ui, &insp_cfg);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // Audit Summary when audit toggles are active
                    if self.overlays.audit_unsafe
                        || self.overlays.audit_complexity
                        || self.overlays.audit_cycles
                        || self.overlays.audit_orphans
                    {
                        Frame::new()
                            .fill(self.palette.elevated_bg)
                            .stroke(Stroke::new(1.0_f32, self.palette.border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(RichText::new("Code Audit Summary").strong());
                                ui.label(
                                    RichText::new(format!(
                                        "• {} unsafe blocks in {} files",
                                        self.audit.total_unsafe_blocks, self.audit.unsafe_file_count
                                    ))
                                    .small()
                                    .color(if self.audit.total_unsafe_blocks > 0 {
                                        self.palette.error
                                    } else {
                                        self.palette.success
                                    }),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "• {} circular dependency groups",
                                        self.audit.cycle_group_count
                                    ))
                                    .small()
                                    .color(if self.audit.cycle_group_count > 0 {
                                        self.palette.error
                                    } else {
                                        self.palette.success
                                    }),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "• {} orphan / unused modules",
                                        self.audit.orphan_nodes.len()
                                    ))
                                    .small()
                                    .color(self.palette.text_secondary),
                                );
                            });
                        ui.add_space(10.0);
                    }

                    // Git Heatmap summary & Base Branch Picker
                    if self.overlays.git_heatmap_active {
                        let mut changed_base = false;
                        Frame::new()
                            .fill(self.palette.elevated_bg)
                            .stroke(Stroke::new(1.0_f32, self.palette.border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(RichText::new("Git Heatmap Summary").strong());
                                let base_label = self
                                    .heatmap_base_ref
                                    .as_deref()
                                    .unwrap_or("Working Tree / HEAD");
                                egui::ComboBox::from_id_salt("heatmap_base_combo")
                                    .selected_text(format!("Compare: {base_label}"))
                                    .width(ui.available_width() - 8.0)
                                    .show_ui(ui, |ui| {
                                        if ui
                                            .selectable_label(
                                                self.heatmap_base_ref.is_none(),
                                                "Working Tree / HEAD",
                                            )
                                            .clicked()
                                        {
                                            self.heatmap_base_ref = None;
                                            changed_base = true;
                                        }
                                        for br in &self.git_branches {
                                            let is_sel = self.heatmap_base_ref.as_deref()
                                                == Some(br.as_str());
                                            if ui
                                                .selectable_label(is_sel, format!("Branch: {br}"))
                                                .clicked()
                                            {
                                                self.heatmap_base_ref = Some(br.clone());
                                                changed_base = true;
                                            }
                                        }
                                    });
                                ui.label(
                                    RichText::new(format!(
                                        "{} changed files tracked",
                                        self.git_heatmap.len()
                                    ))
                                    .small()
                                    .color(self.palette.text_secondary),
                                );
                            });
                        if changed_base {
                            let root = graph.root.clone();
                            let base_ref = self.heatmap_base_ref.clone();
                            let tx = self.git_view_tx.clone();
                            let epoch = self.workspace_epoch;
                            thread::spawn(move || {
                                let heatmap = load_git_heatmap_against(&root, base_ref.as_deref());
                                let _ = tx.send(GitViewJobResult::Heatmap { epoch, heatmap });
                            });
                        }
                        ui.add_space(10.0);
                    }

                    // Camera Bookmarks & Saved Layout
                    Frame::new()
                        .fill(self.palette.elevated_bg)
                        .stroke(Stroke::new(1.0_f32, self.palette.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(10.0)
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("View Bookmarks").strong());
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("Save Layout").clicked() {
                                        self.workspace_state.camera_pan =
                                            Some([self.camera.pan.x, self.camera.pan.y]);
                                        self.workspace_state.camera_zoom = Some(self.camera.zoom);
                                        self.workspace_state.capture_pinned_from_graph(&graph);
                                        let _ = self.workspace_state.save(&graph.root);
                                    }
                                });
                            });
                            ui.horizontal(|ui| {
                                let input_w = (ui.available_width() - 90.0).max(80.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_bookmark_name)
                                        .hint_text("Bookmark...")
                                        .desired_width(input_w),
                                );
                                if ui.small_button("+ Pin").clicked()
                                    && !self.new_bookmark_name.trim().is_empty()
                                {
                                    let name = std::mem::take(&mut self.new_bookmark_name);
                                    self.workspace_state.add_bookmark(
                                        name,
                                        self.camera.pan,
                                        self.camera.zoom,
                                    );
                                    let _ = self.workspace_state.save(&graph.root);
                                }
                            });
                            let mut remove_bm = None;
                            for (i, bm) in self.workspace_state.bookmarks.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    if ui.small_button(&bm.name).clicked() {
                                        self.camera.target_pan =
                                            Some(egui::vec2(bm.pan[0], bm.pan[1]));
                                        self.camera.target_zoom = Some(bm.zoom);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.small_button("×").clicked() {
                                            remove_bm = Some(i);
                                        }
                                    });
                                });
                            }
                            if let Some(i) = remove_bm {
                                self.workspace_state.bookmarks.remove(i);
                                let _ = self.workspace_state.save(&graph.root);
                            }
                        });
                    ui.add_space(10.0);

                    // Selected Node details
                    if let Some(nid) = self.selected_node {
                        if let Some(node) = graph.node_by_id(nid) {
                            ui.label(
                                RichText::new("NODE INSPECTOR")
                                    .size(11.0)
                                    .strong()
                                    .color(self.palette.text_muted),
                            );
                            ui.label(RichText::new(&node.rel_path).strong().size(15.0));
                            ui.label(
                                RichText::new(&node.subtitle)
                                    .monospace()
                                    .small()
                                    .color(self.palette.text_secondary),
                            );
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                badge_pill(
                                    ui,
                                    &node.language.label().to_ascii_uppercase(),
                                    self.palette.accent,
                                    self.palette.accent_soft,
                                    None,
                                );
                                if self.overlays.pr_blast.active
                                    && let Some(st) =
                                        self.overlays.pr_blast.summary.changed_files.get(&node.rel_path)
                                {
                                    badge_pill(
                                        ui,
                                        &format!("PR +{} / -{}", st.added, st.deleted),
                                        crate::theme::contrast_on(self.palette.pr_changed),
                                        self.palette.pr_changed,
                                        None,
                                    );
                                }
                                if let Some(ref sym_target) = node.symlink_target {
                                    badge_pill(
                                        ui,
                                        &format!("SYMLINK → {sym_target}"),
                                        self.palette.symlink_color,
                                        self.palette.elevated_bg,
                                        Some(self.palette.symlink_color),
                                    );
                                }
                                let ffi_edges = graph
                                    .incoming_edges(node.id)
                                    .into_iter()
                                    .chain(graph.outgoing_edges(node.id))
                                    .filter(|e| e.kind == crate::graph::EdgeKind::FfiBinding)
                                    .count();
                                if ffi_edges > 0 {
                                    badge_pill(
                                        ui,
                                        &format!("FFI ({ffi_edges})"),
                                        self.palette.var_color,
                                        self.palette.elevated_bg,
                                        Some(self.palette.var_color),
                                    );
                                }
                            });
                            ui.add_space(6.0);

                            // Quick actions
                            ui.horizontal_wrapped(|ui| {
                                if ui.button("View Code").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    open_editor = Some((node.file_path.clone(), 1));
                                }
                                if ui.button("Git History").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    open_git = Some(node.rel_path.clone());
                                }
                                if ui
                                    .button(
                                        RichText::new("Go 1 Layer Deep")
                                            .color(self.palette.accent),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text("Isolate this file and show only its direct 1-layer connections")
                                    .clicked()
                                {
                                    isolate_layer_node = Some(node.id);
                                }
                                if self.overlays.incremental.active
                                    && ui
                                        .button("+1 Layer")
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                {
                                    expand_layer_node = Some(node.id);
                                }
                                if ui.button("Blast Radius").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    focus_node = Some(node.id);
                                }
                                if let Some(ide) = self.settings.default_ide()
                                    && ui
                                        .button(format!("Open in {}", ide.name))
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                {
                                    open_ide =
                                        Some((ide.id.clone(), node.file_path.clone(), 1));
                                }
                            });

                            ui.add_space(10.0);
                            ui.separator();

                            let inc = graph.incoming_edges(node.id);
                            let out = graph.outgoing_edges(node.id);

                            // 2x2 Metric Stat Tiles
                            ui.columns(2, |cols| {
                                stat_tile(&mut cols[0], "LOC", &node.loc.to_string(), self.palette.text_primary, &self.palette);
                                stat_tile(&mut cols[1], "COMPLEXITY", &node.complexity.to_string(), if node.complexity >= 20 { self.palette.warning } else { self.palette.fn_color }, &self.palette);
                            });
                            ui.add_space(4.0);
                            ui.columns(2, |cols| {
                                stat_tile(&mut cols[0], "INCOMING", &inc.len().to_string(), self.palette.crate_color, &self.palette);
                                stat_tile(&mut cols[1], "OUTGOING", &out.len().to_string(), self.palette.accent, &self.palette);
                            });

                            if let Some(blast) = &self.overlays.blast_radius
                                && self.overlays.blast_radius_active {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Blast Radius: {} callers, {} callees ({} total files)",
                                            blast.callers.len(),
                                            blast.callees.len(),
                                            blast.affected_count()
                                        ))
                                        .small()
                                        .color(self.palette.accent),
                                    );
                                }

                            ui.add_space(10.0);
                            ui.separator();
                            ui.label(RichText::new(format!("Symbols ({})", node.symbols.len())).strong());
                            for sym in &node.symbols {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(sym.kind.badge())
                                            .monospace()
                                            .size(10.5)
                                            .color(self.palette.accent),
                                    );
                                    if ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(&sym.name).monospace().size(12.0),
                                            )
                                            .sense(egui::Sense::click()),
                                        )
                                        .on_hover_text("Click to open in Built-in Editor")
                                        .clicked()
                                    {
                                        open_editor = Some((node.file_path.clone(), sym.line));
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!(":{}", sym.line))
                                                .small()
                                                .monospace()
                                                .color(self.palette.text_muted),
                                        );
                                    });
                                });
                            }
                        }
                    } else {
                        ui.label(
                            RichText::new("Click any node on the graph to inspect its connections, symbols, and IDE actions.")
                                .color(self.palette.text_muted),
                        );
                    }
                });
            });

        if let Some((p, ln)) = open_editor {
            self.open_file_in_editor(&p, ln);
        }
        if let Some((id, p, ln)) = open_ide {
            self.launch_ide_by_id(&id, &p, ln);
        }
        if let Some(rel) = open_git {
            self.open_git_history_for(rel);
        }
        if let Some(nid) = focus_node {
            let blast = compute_blast_radius(&graph, nid, self.settings.blast_radius_hops);
            self.overlays.blast_radius = Some(blast);
            self.overlays.blast_radius_active = true;
        }
        if let Some(nid) = isolate_layer_node {
            if !self.overlays.incremental.active {
                self.overlays.incremental.return_view_mode = Some(self.overlays.view_mode);
            }
            self.overlays.view_mode = GraphViewMode::Architecture;
            self.selected_node = Some(nid);
            let card_w = self.settings.node_density.card_width();
            if let Some(g_arc) = &mut self.graph {
                let g = Arc::make_mut(g_arc);
                self.overlays
                    .incremental
                    .focus_node_one_layer(g, nid, card_w);
                self.camera.fit_subset(
                    self.last_canvas_rect,
                    g,
                    Some(&self.overlays.incremental.visible_nodes),
                    card_w,
                );
            }
        }
        if let Some(nid) = expand_layer_node {
            let card_w = self.settings.node_density.card_width();
            if let Some(g_arc) = &mut self.graph {
                let g = Arc::make_mut(g_arc);
                let added = self
                    .overlays
                    .incremental
                    .expand_node_one_layer(g, nid, true, true, card_w);
                self.camera.fit_subset(
                    self.last_canvas_rect,
                    g,
                    Some(&self.overlays.incremental.visible_nodes),
                    card_w,
                );
                self.show_toast(format!("Expanded +{added} connected nodes"));
            }
        }
    }

    fn show_symbols_tab(&mut self, ui: &mut Ui) {
        let Some(graph) = self.graph.clone() else {
            return;
        };
        let mut open_editor: Option<(PathBuf, usize)> = None;
        let mut open_ide: Option<(String, PathBuf, usize)> = None;

        ui.horizontal(|ui| {
            section_kicker(ui, "PROJECT SYMBOL INDEX", &self.palette);
            ui.add_space(SPACE_SM);
            ui.add(
                egui::TextEdit::singleline(&mut self.symbols_filter)
                    .hint_text("Filter functions, structs, traits, variables...")
                    .desired_width(340.0),
            );
        });
        ui.separator();

        let q = self.symbols_filter.to_lowercase();
        let mut row_idx = 0usize;
        let max_rows = 300usize;
        egui::ScrollArea::vertical().show(ui, |ui| {
            'outer: for node in &graph.nodes {
                for sym in &node.symbols {
                    if row_idx >= max_rows {
                        break 'outer;
                    }
                    if !self.settings.show_private_symbols && !sym.is_pub {
                        continue;
                    }
                    if !q.is_empty()
                        && !sym.name.to_lowercase().contains(&q)
                        && !node.rel_path.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    let row_bg = if row_idx % 2 == 1 {
                        self.palette.panel_bg
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    row_idx += 1;
                    Frame::new()
                        .fill(row_bg)
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                badge_pill(
                                    ui,
                                    sym.kind.badge(),
                                    self.palette.accent,
                                    self.palette.accent_soft,
                                    None,
                                );
                                ui.label(
                                    RichText::new(&sym.name)
                                        .strong()
                                        .font(egui::FontId::new(12.5, egui::FontFamily::Monospace)),
                                );
                                ui.label(
                                    RichText::new(format!("{} : {}", node.rel_path, sym.line))
                                        .font(egui::FontId::new(11.5, egui::FontFamily::Monospace))
                                        .color(self.palette.text_muted),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if let Some(ide) = self.settings.default_ide()
                                        && ui
                                            .small_button(format!("Open in {}", ide.name))
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                    {
                                        open_ide = Some((
                                            ide.id.clone(),
                                            node.file_path.clone(),
                                            sym.line,
                                        ));
                                    }
                                    if ui
                                        .small_button("View Code")
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        open_editor = Some((node.file_path.clone(), sym.line));
                                    }
                                });
                            });
                        });
                }
            }
        });

        if let Some((p, ln)) = open_editor {
            self.open_file_in_editor(&p, ln);
        }
        if let Some((id, p, ln)) = open_ide {
            self.launch_ide_by_id(&id, &p, ln);
        }
    }
}

impl eframe::App for RustGraphApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background_workers(ctx);

        // Handle drag-and-drop folder / Cargo.toml
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(first) = dropped.first()
            && let Some(path) = &first.path
        {
            self.open_project(path.clone());
        }

        // Global keyboard navigation & accessibility shortcuts
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::K)) && self.graph.is_some() {
            self.palette_state.open = !self.palette_state.open;
            self.palette_state.query.clear();
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Comma)) {
            self.settings_modal.open = !self.settings_modal.open;
        }
        if ctx.input(|i| i.modifiers.command && i.modifiers.shift && i.key_pressed(Key::T)) {
            self.settings.theme_mode.toggle();
            self.palette = apply_theme(ctx, &self.settings);
            let _ = self.settings.save();
        }
        if self.graph.is_some() && !self.show_hub {
            if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Num1)) {
                self.active_tab = MainTab::Graph;
            } else if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Num2)) {
                self.active_tab = MainTab::Code;
            } else if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Num3)) {
                self.active_tab = MainTab::GitHistory;
                if !self.git_history.loaded_once {
                    self.open_repo_git_history();
                }
            } else if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Num4)) {
                self.active_tab = MainTab::Crates;
            } else if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Num5)) {
                self.active_tab = MainTab::Symbols;
            }
        }
        if ctx.input(|i| i.modifiers.alt && i.key_pressed(Key::ArrowLeft))
            && self.active_tab == MainTab::Graph
            && self.overlays.incremental.active
        {
            if self.overlays.incremental.step_back() {
                if let Some(g) = &self.graph {
                    let card_w = self.settings.node_density.card_width();
                    self.camera.fit_subset(
                        self.last_canvas_rect,
                        g,
                        Some(&self.overlays.incremental.visible_nodes),
                        card_w,
                    );
                }
            } else {
                self.exit_incremental_mode();
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.settings_modal.open = false;
            self.settings_modal.draft = None;
            self.settings_modal.dirty = false;
            self.settings_modal.fonts_dirty = false;
            self.export_modal_open = false;
            self.git_ops_modal.open = false;
            self.theme_builder.open = false;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Equals)) {
            self.settings.ui_scale = (self.settings.ui_scale + 0.1).clamp(0.75, 2.0);
            self.palette = apply_theme(ctx, &self.settings);
            let _ = self.settings.save();
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Minus)) {
            self.settings.ui_scale = (self.settings.ui_scale - 0.1).clamp(0.75, 2.0);
            self.palette = apply_theme(ctx, &self.settings);
            let _ = self.settings.save();
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::Num0)) {
            self.settings.ui_scale = 1.0;
            self.palette = apply_theme(ctx, &self.settings);
            let _ = self.settings.save();
        }

        self.show_top_bar(ctx);
        self.show_graph_secondary_bar(ctx);

        // Optional bottom Cargo Diagnostics drawer
        if self.show_diag_drawer && !self.show_hub {
            let mut jump_req = None;
            let mut cancel_req = false;
            egui::TopBottomPanel::bottom("cargo_diag_drawer")
                .resizable(true)
                .default_height(175.0)
                .show(ctx, |ui| {
                    match show_diagnostics_drawer(
                        ui,
                        &self.cargo_result.diagnostics,
                        &self.cargo_result.raw_output,
                        self.cargo_running,
                        &mut self.show_diag_raw,
                        &self.palette,
                    ) {
                        Some(DiagDrawerAction::JumpToFile { rel_path, line }) => {
                            jump_req = Some((rel_path, line));
                        }
                        Some(DiagDrawerAction::CancelRun) => {
                            cancel_req = true;
                        }
                        None => {}
                    }
                });
            if cancel_req {
                if let Some(cancel) = self.cargo_cancel.take() {
                    cancel.store(true, Ordering::Relaxed);
                }
                self.show_toast("Cancelling Cargo run...".to_owned());
            }
            if let Some((rel, line)) = jump_req
                && let Some(root) = self.graph.as_ref().map(|g| g.root.clone())
            {
                let full = root.join(rel);
                self.open_file_in_editor(&full, line);
            }
        }

        if !self.show_hub && self.graph.is_some() {
            if self.active_tab != MainTab::Crates {
                self.show_left_sidebar(ctx);
            }
            self.show_right_inspector(ctx);
        }

        // Central workspace
        egui::CentralPanel::default()
            .frame(Frame::new().fill(self.palette.canvas_bg))
            .show(ctx, |ui| {
                if self.loading_project {
                    ctx.request_repaint_after(Duration::from_millis(60));
                    egui::Area::new(egui::Id::new("loading_workspace_card"))
                        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                        .order(egui::Order::Foreground)
                        .show(ctx, |ui| {
                            Frame::new()
                                .fill(self.palette.panel_bg)
                                .stroke(Stroke::new(1.2_f32, self.palette.border_strong))
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(24.0)
                                .show(ui, |ui| {
                                    ui.set_min_width(380.0);
                                    ui.vertical_centered(|ui| {
                                        ui.add(
                                            egui::Spinner::new()
                                                .size(28.0)
                                                .color(self.palette.accent),
                                        );
                                        ui.add_space(12.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "Loading {}...",
                                                self.loading_project_name
                                            ))
                                            .size(16.0)
                                            .strong()
                                            .color(self.palette.text_primary),
                                        );
                                        ui.add_space(6.0);
                                        let (parsed, total) = self
                                            .parse_progress
                                            .as_ref()
                                            .map(|p| {
                                                (
                                                    p.parsed_files.load(Ordering::Relaxed),
                                                    p.total_files.load(Ordering::Relaxed),
                                                )
                                            })
                                            .unwrap_or((0, 0));
                                        if total > 0 {
                                            let frac =
                                                (parsed as f32 / total as f32).clamp(0.0, 1.0);
                                            ui.add(
                                                egui::ProgressBar::new(frac)
                                                    .desired_width(320.0)
                                                    .text(format!(
                                                        "Parsed {parsed} / {total} files"
                                                    ))
                                                    .fill(self.palette.accent),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new(
                                                    "Scanning Cargo workspace & crates...",
                                                )
                                                .small()
                                                .color(self.palette.text_secondary),
                                            );
                                        }
                                    });
                                });
                        });
                    return;
                }

                if self.show_hub || self.graph.is_none() {
                    if let Some(hub_act) = show_welcome_hub(ui, &mut self.settings, &self.palette) {
                        match hub_act {
                            HubAction::OpenFolderDialog => {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    self.open_project(dir);
                                }
                            }
                            HubAction::OpenProject(p) => self.open_project(p),
                            HubAction::RemoveRecent(p) => {
                                self.settings.recent_projects.retain(|r| r.path != p);
                                let _ = self.settings.save();
                            }
                            HubAction::TogglePinRecent(p) => {
                                if let Some(r) = self
                                    .settings
                                    .recent_projects
                                    .iter_mut()
                                    .find(|r| r.path == p)
                                {
                                    r.pinned = !r.pinned;
                                }
                                let _ = self.settings.save();
                            }
                            HubAction::OpenSettings => {
                                self.settings_modal.open = true;
                            }
                            HubAction::SettingsChanged => {
                                self.palette = apply_theme(ctx, &self.settings);
                                let _ = self.settings.save();
                            }
                        }
                    }
                    return;
                }

                match self.active_tab {
                    MainTab::Graph => {
                        let canvas_rect = ui.available_rect_before_wrap();
                        self.last_canvas_rect = canvas_rect;
                        if self.needs_initial_fit {
                            if let Some(g) = &self.graph {
                                let card_w = self.settings.node_density.card_width();
                                if self.overlays.pr_blast.active
                                    && !self.overlays.pr_blast.visible_nodes.is_empty()
                                {
                                    self.camera.fit_subset(
                                        canvas_rect,
                                        g,
                                        Some(&self.overlays.pr_blast.visible_nodes),
                                        card_w,
                                    );
                                } else {
                                    self.camera.fit_graph(canvas_rect, g, card_w);
                                }
                            }
                            self.needs_initial_fit = false;
                        }

                        let mut canvas_act = None;
                        if let Some(g_arc) = &mut self.graph {
                            let g = Arc::make_mut(g_arc);
                            canvas_act = show_graph_canvas(
                                ui,
                                g,
                                &mut self.camera,
                                &mut self.selected_node,
                                &mut self.dragging_node,
                                &mut self.context_menu,
                                &mut self.overlays,
                                &self.audit,
                                &self.git_heatmap,
                                &self.cargo_result,
                                &self.settings,
                                &self.palette,
                            );
                        }

                        if let Some(act) = canvas_act {
                            match act {
                                CanvasAction::SelectNode(nid) => {
                                    self.selected_node = Some(nid);
                                }
                                CanvasAction::OpenInIde { ide_id, path, line } => {
                                    self.launch_ide_by_id(&ide_id, &path, line);
                                }
                                CanvasAction::OpenInEditor { path, line } => {
                                    self.open_file_in_editor(&path, line);
                                }
                                CanvasAction::FocusBlastRadius(nid) => {
                                    if let Some(g) = &self.graph {
                                        let blast = compute_blast_radius(
                                            g,
                                            nid,
                                            self.settings.blast_radius_hops,
                                        );
                                        self.overlays.blast_radius = Some(blast);
                                        self.overlays.blast_radius_active = true;
                                    }
                                }
                                CanvasAction::ViewGitHistory(rel) => {
                                    self.open_git_history_for(rel);
                                }
                                CanvasAction::CopyPath(rel) => {
                                    ctx.copy_text(rel.clone());
                                    self.show_toast(format!("Copied path: {rel}"));
                                }
                                CanvasAction::RevealInExplorer(p) => {
                                    if let Err(e) = reveal_in_explorer(&p) {
                                        self.show_toast(format!("{e}"));
                                    }
                                }
                                CanvasAction::ChooseAnotherIde => {
                                    self.settings_modal.open = true;
                                    self.settings_modal.tab =
                                        crate::ui::modals::SettingsTab::ExternalIdes;
                                }
                                CanvasAction::IncrementalIsolateOneLayer(nid) => {
                                    if !self.overlays.incremental.active {
                                        self.overlays.incremental.return_view_mode =
                                            Some(self.overlays.view_mode);
                                    }
                                    self.overlays.view_mode = GraphViewMode::Architecture;
                                    self.selected_node = Some(nid);
                                    let card_w = self.settings.node_density.card_width();
                                    if let Some(g_arc) = &mut self.graph {
                                        let g = Arc::make_mut(g_arc);
                                        self.overlays
                                            .incremental
                                            .focus_node_one_layer(g, nid, card_w);
                                        self.camera.fit_subset(
                                            self.last_canvas_rect,
                                            g,
                                            Some(&self.overlays.incremental.visible_nodes),
                                            card_w,
                                        );
                                    }
                                }
                                CanvasAction::IncrementalExpandOneLayer(nid) => {
                                    if !self.overlays.incremental.active {
                                        self.overlays.incremental.return_view_mode =
                                            Some(self.overlays.view_mode);
                                    }
                                    self.overlays.view_mode = GraphViewMode::Architecture;
                                    let card_w = self.settings.node_density.card_width();
                                    if let Some(g_arc) = &mut self.graph {
                                        let g = Arc::make_mut(g_arc);
                                        let added = self
                                            .overlays
                                            .incremental
                                            .expand_node_one_layer(g, nid, true, true, card_w);
                                        self.camera.fit_subset(
                                            self.last_canvas_rect,
                                            g,
                                            Some(&self.overlays.incremental.visible_nodes),
                                            card_w,
                                        );
                                        self.show_toast(format!(
                                            "Expanded +{added} connected nodes"
                                        ));
                                    }
                                }
                                CanvasAction::IncrementalExploreCrate(crate_name) => {
                                    if !self.overlays.incremental.active {
                                        self.overlays.incremental.return_view_mode =
                                            Some(self.overlays.view_mode);
                                    }
                                    self.overlays.view_mode = GraphViewMode::Architecture;
                                    let card_w = self.settings.node_density.card_width();
                                    if let Some(g_arc) = &mut self.graph {
                                        let g = Arc::make_mut(g_arc);
                                        if let Some(entry_id) = self
                                            .overlays
                                            .incremental
                                            .focus_crate_one_layer(g, &crate_name, card_w)
                                        {
                                            self.selected_node = Some(entry_id);
                                            self.camera.fit_subset(
                                                self.last_canvas_rect,
                                                g,
                                                Some(&self.overlays.incremental.visible_nodes),
                                                card_w,
                                            );
                                            self.show_toast(format!(
                                                "Exploring crate::{crate_name} (1 layer deep)"
                                            ));
                                        }
                                    }
                                }
                                CanvasAction::IncrementalStepBack => {
                                    if self.overlays.incremental.step_back() {
                                        if let Some(g) = &self.graph {
                                            let card_w = self.settings.node_density.card_width();
                                            self.camera.fit_subset(
                                                self.last_canvas_rect,
                                                g,
                                                Some(&self.overlays.incremental.visible_nodes),
                                                card_w,
                                            );
                                        }
                                    } else {
                                        self.exit_incremental_mode();
                                    }
                                }
                                CanvasAction::IncrementalExit => {
                                    self.exit_incremental_mode();
                                }
                                CanvasAction::PrBlastExit => {
                                    self.exit_pr_blast_mode();
                                }
                            }
                        }
                    }
                    MainTab::Code => {
                        let graph_ref = self.graph.as_deref();
                        let pr_files = self
                            .overlays
                            .pr_blast
                            .active
                            .then_some(&self.overlays.pr_blast.summary.changed_files);
                        let act = show_code_editor(
                            ui,
                            &mut self.editor_tabs,
                            &mut self.active_editor_idx,
                            &mut self.show_split_outline,
                            &mut self.editor_ui_state,
                            graph_ref,
                            pr_files,
                            &self.cargo_result.diagnostics,
                            &mut self.settings,
                            &self.palette,
                        );
                        if let Some(a) = act {
                            match a {
                                EditorAction::Saved(p) => {
                                    self.show_toast(format!("Saved {}", p.display()));
                                    if self.settings.auto_reload_on_save
                                        && let Some(root) =
                                            self.graph.as_ref().map(|g| g.root.clone())
                                    {
                                        self.open_project(root);
                                    }
                                }
                                EditorAction::OpenFile { path, line } => {
                                    self.open_file_in_editor(&path, line);
                                }
                                EditorAction::OpenInIde { ide_id, path, line } => {
                                    self.launch_ide_by_id(&ide_id, &path, line);
                                }
                                EditorAction::ViewGitHistory(rel) => {
                                    self.open_git_history_for(rel);
                                }
                                EditorAction::FormatRequested(path) => {
                                    match format_file_with_rustfmt(&path) {
                                        Ok(formatted) => {
                                            if let Some(tab) =
                                                self.editor_tabs.get_mut(self.active_editor_idx)
                                            {
                                                tab.content = formatted.clone();
                                                tab.saved_content = formatted;
                                            }
                                            self.show_toast("Formatted with rustfmt");
                                        }
                                        Err(e) => self.show_toast(e),
                                    }
                                }
                                EditorAction::CopyText(text) => {
                                    ctx.copy_text(text.clone());
                                    self.show_toast(format!("Copied: {text}"));
                                }
                                EditorAction::FontSizeChanged => {
                                    self.palette = apply_theme(ctx, &self.settings);
                                    let _ = self.settings.save();
                                }
                                EditorAction::ShowToast(msg) => self.show_toast(msg),
                            }
                        }
                    }
                    MainTab::GitHistory => {
                        if !self.git_history.loaded_once {
                            self.open_repo_git_history();
                        }
                        let act = show_git_history_view(
                            ui,
                            &mut self.git_history,
                            &mut self.settings,
                            &self.palette,
                        );
                        if let Some(a) = act {
                            match a {
                                GitHistoryAction::SwitchScope(scope) => match scope {
                                    GitHistoryScope::RepoLog => self.open_repo_git_history(),
                                    GitHistoryScope::SingleFile => {
                                        let rel = self
                                            .git_history
                                            .file_rel
                                            .clone()
                                            .or_else(|| {
                                                self.git_history.selected_commit_file.clone()
                                            })
                                            .or_else(|| {
                                                self.selected_node.and_then(|nid| {
                                                    self.graph
                                                        .as_ref()
                                                        .and_then(|g| g.node_by_id(nid))
                                                        .map(|n| n.rel_path.clone())
                                                })
                                            })
                                            .or_else(|| {
                                                self.graph
                                                    .as_ref()
                                                    .and_then(|g| g.nodes.first())
                                                    .map(|n| n.rel_path.clone())
                                            });
                                        if let Some(r) = rel {
                                            self.open_git_history_for(r);
                                        }
                                    }
                                },
                                GitHistoryAction::SelectCommit => {
                                    self.load_git_diff_for_selected();
                                }
                                GitHistoryAction::SelectCommitFile(path) => {
                                    self.git_history.selected_commit_file = Some(path);
                                    self.load_git_diff_for_selected();
                                }
                                GitHistoryAction::InspectFileHistory(rel) => {
                                    self.open_git_history_for(rel);
                                }
                                GitHistoryAction::OpenInEditor(rel) => {
                                    if let Some(root) = self.graph.as_ref().map(|g| g.root.clone())
                                    {
                                        self.open_file_in_editor(&root.join(rel), 1);
                                    }
                                }
                                GitHistoryAction::RestoreSelectedCommit => {
                                    if let (Some(root), Some(rel)) = (
                                        self.graph.as_ref().map(|g| g.root.clone()),
                                        self.git_history.file_rel.clone(),
                                    ) {
                                        let dest = root.join(&rel);
                                        match fs::write(&dest, &self.git_history.new_content) {
                                            Ok(()) => {
                                                for tab in &mut self.editor_tabs {
                                                    if tab.path == dest {
                                                        tab.content =
                                                            self.git_history.new_content.clone();
                                                        tab.saved_content =
                                                            self.git_history.new_content.clone();
                                                        tab.external_change_detected = false;
                                                    }
                                                }
                                                self.show_toast(format!(
                                                    "Restored {rel} from commit"
                                                ));
                                            }
                                            Err(e) => {
                                                self.show_toast(format!("Restore failed: {e}"));
                                            }
                                        }
                                    }
                                }
                                GitHistoryAction::CopyText(text) => {
                                    let preview = if text.len() > 40 {
                                        format!("{} chars to clipboard", text.len())
                                    } else {
                                        text.clone()
                                    };
                                    ctx.copy_text(text);
                                    self.show_toast(format!("Copied {preview}"));
                                }
                                GitHistoryAction::FontSizeChanged => {
                                    self.palette = apply_theme(ctx, &self.settings);
                                    let _ = self.settings.save();
                                }
                                GitHistoryAction::OpenCurrentInIde => {
                                    let target_rel = match self.git_history.scope {
                                        GitHistoryScope::SingleFile => {
                                            self.git_history.file_rel.clone()
                                        }
                                        GitHistoryScope::RepoLog => {
                                            self.git_history.selected_commit_file.clone()
                                        }
                                    };
                                    if let (Some(root), Some(rel), Some(ide)) = (
                                        self.graph.as_ref().map(|g| g.root.clone()),
                                        target_rel,
                                        self.settings.default_ide().cloned(),
                                    ) {
                                        self.launch_ide_by_id(&ide.id, &root.join(rel), 1);
                                    }
                                }
                                GitHistoryAction::OpenGitOps => {
                                    self.open_git_ops_modal(GitOpsTab::Branches);
                                }
                            }
                        }
                    }
                    MainTab::Crates => {
                        let crates_act = self.graph.as_ref().and_then(|g| {
                            show_crates_view(
                                ui,
                                g,
                                &mut self.crates_state,
                                &self.settings,
                                &self.palette,
                            )
                        });
                        if let Some(act) = crates_act {
                            match act {
                                CratesAction::OpenManifestInEditor(p) => {
                                    self.open_file_in_editor(&p, 1);
                                }
                                CratesAction::OpenManifestInIde { ide_id, path } => {
                                    self.launch_ide_by_id(&ide_id, &path, 1);
                                }
                                CratesAction::OpenManifestInDefaultIde(p) => {
                                    if let Some(ide) = self.settings.default_ide().cloned() {
                                        self.launch_ide_by_id(&ide.id, &p, 1);
                                    }
                                }
                                CratesAction::JumpToCrateOnGraph(crate_name) => {
                                    self.active_tab = MainTab::Graph;
                                    if let Some(g) = &self.graph
                                        && let Some(node) =
                                            g.nodes.iter().find(|n| n.crate_name == crate_name)
                                    {
                                        self.selected_node = Some(node.id);
                                        let card_w = self.settings.node_density.card_width();
                                        self.camera.fly_to(
                                            self.last_canvas_rect,
                                            node.pos + egui::vec2(card_w * 0.5, 65.0),
                                            1.0,
                                        );
                                    }
                                }
                                CratesAction::RunCargoForCrate { kind, crate_name } => {
                                    self.run_cargo(kind, Some(crate_name));
                                }
                                CratesAction::ViewManifestGitHistory(manifest_path) => {
                                    if let Some(root) = self.graph.as_ref().map(|g| g.root.clone())
                                    {
                                        let rel = manifest_path
                                            .strip_prefix(&root)
                                            .unwrap_or(&manifest_path)
                                            .to_string_lossy()
                                            .replace('\\', "/");
                                        self.open_git_history_for(rel);
                                    }
                                }
                                CratesAction::RevealCrateFolder(dir) => {
                                    if let Err(e) = reveal_in_explorer(&dir) {
                                        self.show_toast(format!("{e}"));
                                    }
                                }
                                CratesAction::CopyText(text) => {
                                    ctx.copy_text(text.clone());
                                    self.show_toast(format!("Copied: {text}"));
                                }
                                CratesAction::OpenUrl(url) => {
                                    ctx.open_url(egui::OpenUrl::new_tab(url));
                                }
                                CratesAction::ConfigureIdes => {
                                    self.settings_modal.open = true;
                                    self.settings_modal.tab =
                                        crate::ui::modals::SettingsTab::ExternalIdes;
                                }
                                CratesAction::ExploreCrateOneLayer(crate_name) => {
                                    self.active_tab = MainTab::Graph;
                                    self.overlays.view_mode = GraphViewMode::Architecture;
                                    let card_w = self.settings.node_density.card_width();
                                    if let Some(g_arc) = &mut self.graph {
                                        let g = Arc::make_mut(g_arc);
                                        if let Some(entry_id) = self
                                            .overlays
                                            .incremental
                                            .focus_crate_one_layer(g, &crate_name, card_w)
                                        {
                                            self.selected_node = Some(entry_id);
                                            self.camera.fit_subset(
                                                self.last_canvas_rect,
                                                g,
                                                Some(&self.overlays.incremental.visible_nodes),
                                                card_w,
                                            );
                                            self.show_toast(format!(
                                                "Exploring crate::{crate_name} (1 layer deep)"
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    MainTab::Symbols => {
                        self.show_symbols_tab(ui);
                    }
                }
            });

        // Command Palette Modal
        if let Some(g) = self.graph.clone()
            && let Some(act) = show_command_palette(ctx, &mut self.palette_state, &g, &self.palette)
        {
            match act {
                PaletteAction::JumpToNode(nid) => {
                    self.active_tab = MainTab::Graph;
                    self.selected_node = Some(nid);
                    if let Some(n) = g.node_by_id(nid) {
                        let card_w = self.settings.node_density.card_width();
                        let center = n.pos + egui::vec2(card_w * 0.5, 65.0);
                        self.camera.fly_to(self.last_canvas_rect, center, 1.0);
                    }
                }
                PaletteAction::OpenInEditor { path, line } => {
                    self.open_file_in_editor(&path, line);
                }
                PaletteAction::OpenInDefaultIde { path, line } => {
                    if let Some(ide) = self.settings.default_ide().cloned() {
                        self.launch_ide_by_id(&ide.id, &path, line);
                    }
                }
            }
        }

        // Export Diagram Modal
        if let Some(ExportModalAction::ExportNow) = show_export_modal(
            ctx,
            &mut self.export_modal_open,
            &mut self.export_options,
            &self.palette,
        ) && let Some(g) = &self.graph
        {
            let ext = self.export_options.format.extension();
            let default_name = format!("{}-architecture.{ext}", g.name);
            if let Some(dest) = rfd::FileDialog::new()
                .set_file_name(&default_name)
                .save_file()
            {
                let focus_ids: Option<HashSet<usize>> = if self.overlays.incremental.active {
                    Some(self.overlays.incremental.visible_nodes.clone())
                } else if self.overlays.blast_radius_active {
                    self.overlays.blast_radius.as_ref().map(|b| {
                        let mut set = HashSet::new();
                        set.insert(b.center);
                        set.extend(&b.callers);
                        set.extend(&b.callees);
                        set
                    })
                } else {
                    None
                };
                match export_diagram_to_file_with_palette(
                    g,
                    &self.export_options,
                    focus_ids.as_ref(),
                    Some(&self.palette),
                    &dest,
                ) {
                    Ok(()) => {
                        self.export_modal_open = false;
                        self.show_toast(format!("Exported diagram to {}", dest.display()));
                    }
                    Err(e) => self.show_toast(format!("Export failed: {e}")),
                }
            }
        }

        // Git Operations, Branches & Pull Requests Modal
        if let Some(git_act) = show_git_ops_modal(
            ctx,
            &mut self.git_ops_modal,
            self.git_branch.as_deref(),
            &self.git_branches,
            &self.palette,
        ) {
            self.run_git_op(git_act);
        }

        // Full Settings Modal
        if let Some(settings_act) = show_settings_modal(
            ctx,
            &mut self.settings_modal,
            &mut self.settings,
            &self.palette,
        ) {
            match settings_act {
                SettingsModalAction::Confirmed { fonts_changed } => {
                    self.settings.clamp_values();
                    self.sidebar_layout_epoch = self.sidebar_layout_epoch.wrapping_add(1);
                    if fonts_changed {
                        apply_fonts(ctx, &self.settings);
                    }
                    self.palette = apply_theme(ctx, &self.settings);
                    let _ = self.settings.save();
                    self.show_toast("Settings applied & saved");
                }
                SettingsModalAction::OpenThemeBuilder => {
                    self.theme_builder.palette = self.palette;
                    if let Some(name) = &self.settings.active_custom_theme {
                        self.theme_builder.name = name.clone();
                    }
                    self.theme_builder.open = true;
                }
            }
        }

        // Interactive Theme Builder Window
        if let Some(tb_act) = show_theme_builder(
            ctx,
            &mut self.theme_builder,
            &self.settings.custom_themes,
            &self.palette,
        ) {
            match tb_act {
                ThemeBuilderAction::ApplyCustomTheme(custom) => {
                    let name = custom.name.clone();
                    if let Some(existing) = self
                        .settings
                        .custom_themes
                        .iter_mut()
                        .find(|t| t.name.eq_ignore_ascii_case(&name))
                    {
                        *existing = custom;
                    } else {
                        self.settings.custom_themes.push(custom);
                    }
                    self.settings.theme_mode = crate::config::ThemeMode::Custom;
                    self.settings.active_custom_theme = Some(name.clone());
                    // Keep open Settings draft in sync too
                    if let Some(draft) = &mut self.settings_modal.draft {
                        draft.custom_themes = self.settings.custom_themes.clone();
                        draft.theme_mode = crate::config::ThemeMode::Custom;
                        draft.active_custom_theme = Some(name.clone());
                    }
                    self.palette = apply_theme(ctx, &self.settings);
                    let _ = self.settings.save();
                    self.show_toast(format!("Applied custom theme '{name}'"));
                }
                ThemeBuilderAction::DeleteCustomTheme(name) => {
                    self.settings
                        .custom_themes
                        .retain(|t| !t.name.eq_ignore_ascii_case(&name));
                    if self
                        .settings
                        .active_custom_theme
                        .as_deref()
                        .is_some_and(|a| a.eq_ignore_ascii_case(&name))
                    {
                        self.settings.active_custom_theme = None;
                        self.settings.theme_mode = crate::config::ThemeMode::Dark;
                        self.palette = apply_theme(ctx, &self.settings);
                    }
                    if let Some(draft) = &mut self.settings_modal.draft {
                        draft.custom_themes = self.settings.custom_themes.clone();
                        draft.theme_mode = self.settings.theme_mode;
                        draft.active_custom_theme = self.settings.active_custom_theme.clone();
                    }
                    let _ = self.settings.save();
                    self.show_toast(format!("Deleted custom theme '{name}'"));
                }
                ThemeBuilderAction::ShowToast(msg) => {
                    self.show_toast(msg);
                }
            }
        }

        // Toast Notification overlay
        if let Some((msg, at)) = &self.toast {
            if at.elapsed() < Duration::from_secs(4) {
                egui::Area::new(egui::Id::new("toast_overlay"))
                    .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -24.0))
                    .order(egui::Order::Foreground)
                    .show(ctx, |ui| {
                        Frame::new()
                            .fill(self.palette.elevated_bg)
                            .stroke(Stroke::new(1.2_f32, self.palette.accent))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(egui::Margin::symmetric(16, 8))
                            .show(ui, |ui| {
                                ui.label(RichText::new(msg).color(self.palette.text_primary));
                            });
                    });
                ctx.request_repaint_after(Duration::from_millis(250));
            } else {
                self.toast = None;
            }
        }
    }
}

fn truncate_toolbar(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn apply_sidebar_typography(ui: &mut Ui, cfg: &crate::config::SidebarStyleSettings) {
    let fam = cfg.font_family.egui_family();
    let sz = cfg.font_size;
    let styles = &mut ui.style_mut().text_styles;
    styles.insert(egui::TextStyle::Body, egui::FontId::new(sz, fam.clone()));
    styles.insert(egui::TextStyle::Button, egui::FontId::new(sz, fam.clone()));
    styles.insert(
        egui::TextStyle::Small,
        egui::FontId::new((sz - 1.5).max(8.5), fam.clone()),
    );
    styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::new(sz, egui::FontFamily::Monospace),
    );
}

fn stat_tile(
    ui: &mut Ui,
    label: &str,
    value: &str,
    value_color: egui::Color32,
    palette: &ThemePalette,
) {
    surface_card(ui, palette.elevated_bg, palette.border, 6, 7.0, |ui| {
        ui.label(
            RichText::new(label)
                .size(9.5)
                .strong()
                .color(palette.text_muted),
        );
        ui.label(
            RichText::new(value)
                .size(16.0)
                .strong()
                .monospace()
                .color(value_color),
        );
    });
}
