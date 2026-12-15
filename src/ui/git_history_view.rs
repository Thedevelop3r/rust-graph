use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use egui::{Align, Color32, CornerRadius, FontFamily, FontId, Frame, Key, Layout, RichText, Stroke, Ui};

use crate::config::{AppSettings, DiffViewMode};
use crate::git::{CommitFileChange, DiffRow, DiffRowKind, GitCommit};
use crate::theme::ThemePalette;
use crate::ui::components::{code_zoom_controls, empty_state};
use crate::ui::syntax::highlight_rust_code;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GitHistoryScope {
    #[default]
    RepoLog,
    SingleFile,
}

#[derive(Debug, Default)]
pub struct GitHistoryState {
    pub scope: GitHistoryScope,
    pub file_rel: Option<String>,
    pub commits: Vec<GitCommit>,
    pub selected_idx: usize,
    pub changed_files: Vec<CommitFileChange>,
    pub selected_commit_file: Option<String>,
    pub commit_patch: String,
    pub old_content: String,
    pub new_content: String,
    pub diff_rows: Vec<DiffRow>,
    pub confirm_restore: bool,
    pub is_git_repo: bool,
    pub loaded_once: bool,
    pub loading: bool,

    // Code viewer features (Find, Go-to-Line, Only Changes, Scroll jump)
    pub find_open: bool,
    pub find_query: String,
    pub case_sensitive: bool,
    pub current_match_idx: usize,
    pub goto_open: bool,
    pub goto_input: String,
    pub only_changes: bool,
    pub scroll_to_row: Option<usize>,
    pub cached_fullfile_job: Option<(u64, egui::text::LayoutJob)>,
}

pub enum GitHistoryAction {
    SwitchScope(GitHistoryScope),
    SelectCommit,
    SelectCommitFile(String),
    InspectFileHistory(String),
    RestoreSelectedCommit,
    CopyText(String),
    FontSizeChanged,
    OpenCurrentInIde,
    OpenInEditor(String),
    OpenGitOps,
}

fn diff_row_matches(row: &DiffRow, needle: &str, case_sensitive: bool) -> bool {
    if case_sensitive {
        row.old_text.contains(needle) || row.new_text.contains(needle)
    } else {
        row.old_text.to_lowercase().contains(needle) || row.new_text.to_lowercase().contains(needle)
    }
}

pub fn show_git_history_view(
    ui: &mut Ui,
    state: &mut GitHistoryState,
    settings: &mut AppSettings,
    palette: &ThemePalette,
) -> Option<GitHistoryAction> {
    let mut action = None;

    if !state.is_git_repo {
        empty_state(
            ui,
            "Not a Git Repository",
            "Initialize Git in this workspace to inspect commit timelines, diffs, and inline blame.",
            None,
            palette,
        );
        return None;
    }

    // Keyboard shortcuts (Ctrl+F Find, Ctrl+G Go-to-Line, Esc close)
    if ui.input(|i| i.modifiers.command && i.key_pressed(Key::F)) {
        state.find_open = true;
        state.goto_open = false;
    }
    if ui.input(|i| i.modifiers.command && i.key_pressed(Key::G)) {
        state.goto_open = !state.goto_open;
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        state.find_open = false;
        state.goto_open = false;
    }

    // Ctrl + Mouse Scroll zooms diff/code font smoothly
    let ctrl_held = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
    if ctrl_held {
        let scroll_y = ui.input(|i| i.raw_scroll_delta.y);
        if scroll_y.abs() > 0.1 {
            let step = if scroll_y > 0.0 { 1.0 } else { -1.0 };
            let next = (settings.code_font_size + step).clamp(8.0, 32.0);
            if (next - settings.code_font_size).abs() > f32::EPSILON {
                settings.code_font_size = next;
                action = Some(GitHistoryAction::FontSizeChanged);
            }
        }
    }

    // Top scope & status bar
    Frame::new()
        .fill(palette.panel_bg)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .selectable_label(state.scope == GitHistoryScope::RepoLog, "All Repository Commits")
                    .clicked()
                    && state.scope != GitHistoryScope::RepoLog
                {
                    state.scope = GitHistoryScope::RepoLog;
                    action = Some(GitHistoryAction::SwitchScope(GitHistoryScope::RepoLog));
                }

                let file_tab_label = match &state.file_rel {
                    Some(f) => format!("File History: {f}"),
                    None => "File History".to_owned(),
                };
                if ui
                    .selectable_label(state.scope == GitHistoryScope::SingleFile, file_tab_label)
                    .clicked()
                    && state.scope != GitHistoryScope::SingleFile
                {
                    state.scope = GitHistoryScope::SingleFile;
                    action = Some(GitHistoryAction::SwitchScope(GitHistoryScope::SingleFile));
                }

                ui.add_space(6.0);
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("⎇ Branches & PRs")
                                .strong()
                                .color(palette.accent),
                        )
                        .fill(palette.accent_soft)
                        .stroke(Stroke::new(1.0_f32, palette.accent)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Switch branches, fetch/pull, stash, or checkout internal & fork PRs")
                    .clicked()
                {
                    action = Some(GitHistoryAction::OpenGitOps);
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if state.loading {
                        ui.label(
                            RichText::new("Loading Git history...")
                                .small()
                                .color(palette.accent),
                        );
                        ui.add(egui::Spinner::new().size(14.0).color(palette.accent));
                    } else {
                        ui.label(
                            RichText::new(format!("{} commits loaded", state.commits.len()))
                                .small()
                                .color(palette.text_muted),
                        );
                    }
                });
            });
        });

    ui.add_space(8.0);

    if state.commits.is_empty() {
        ui.centered_and_justified(|ui| {
            if state.loading {
                ui.vertical_centered(|ui| {
                    ui.add(egui::Spinner::new().size(24.0).color(palette.accent));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Loading Git commits...")
                            .size(14.0)
                            .color(palette.text_secondary),
                    );
                });
            } else {
                ui.label(
                    RichText::new("No Git commits found for this selection yet.")
                        .size(14.5)
                        .color(palette.text_muted),
                );
            }
        });
        return action;
    }

    let left_w = 340.0f32;
    let right_w = (ui.available_width() - left_w - 14.0).max(340.0);
    let body_h = ui.available_height().max(220.0);

    ui.horizontal_top(|ui| {
        // Left: Commit Timeline with branch graph lane
        ui.allocate_ui_with_layout(
            egui::vec2(left_w, body_h),
            Layout::top_down(Align::Min),
            |ui| {
                let header = match state.scope {
                    GitHistoryScope::RepoLog => "REPOSITORY COMMIT TIMELINE".to_owned(),
                    GitHistoryScope::SingleFile => format!(
                        "FILE COMMITS — {}",
                        state.file_rel.as_deref().unwrap_or("none")
                    ),
                };
                ui.label(
                    RichText::new(header)
                        .size(11.0)
                        .strong()
                        .color(palette.text_muted),
                );
                ui.add_space(6.0);

                egui::ScrollArea::vertical()
                    .id_salt("git_commits_scroll")
                    .show(ui, |ui| {
                        let total_commits = state.commits.len();
                        for (idx, c) in state.commits.iter().enumerate() {
                            let selected = idx == state.selected_idx;
                            let fill = if selected {
                                palette.accent_soft
                            } else {
                                palette.card_bg
                            };
                            let stroke = if selected {
                                Stroke::new(1.3_f32, palette.accent)
                            } else {
                                Stroke::new(1.0_f32, palette.border)
                            };
                            let mut clicked = false;
                            ui.horizontal(|ui| {
                                let (lane_rect, _) = ui.allocate_exact_size(
                                    egui::vec2(18.0, 64.0),
                                    egui::Sense::hover(),
                                );
                                let lp = ui.painter_at(lane_rect);
                                let cx = lane_rect.center().x;
                                let cy = lane_rect.center().y;
                                if idx > 0 {
                                    lp.line_segment(
                                        [egui::pos2(cx, lane_rect.min.y - 6.0), egui::pos2(cx, cy)],
                                        Stroke::new(2.0_f32, palette.crate_color),
                                    );
                                }
                                if idx + 1 < total_commits {
                                    lp.line_segment(
                                        [egui::pos2(cx, cy), egui::pos2(cx, lane_rect.max.y + 8.0)],
                                        Stroke::new(2.0_f32, palette.crate_color),
                                    );
                                }
                                let dot_col = if selected {
                                    palette.accent
                                } else {
                                    palette.crate_color
                                };
                                lp.circle_filled(
                                    egui::pos2(cx, cy),
                                    if selected { 5.5 } else { 4.2 },
                                    dot_col,
                                );
                                lp.circle_stroke(
                                    egui::pos2(cx, cy),
                                    if selected { 5.5 } else { 4.2 },
                                    Stroke::new(1.5_f32, palette.canvas_bg),
                                );

                                let resp = Frame::new()
                                    .fill(fill)
                                    .stroke(stroke)
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(10.0)
                                    .show(ui, |ui| {
                                        ui.set_min_width((left_w - 56.0).max(220.0));
                                        ui.set_max_width((left_w - 56.0).max(220.0));
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                Frame::new()
                                                    .fill(palette.elevated_bg)
                                                    .corner_radius(CornerRadius::same(4))
                                                    .inner_margin(egui::Margin::symmetric(5, 1))
                                                    .show(ui, |ui| {
                                                        ui.label(
                                                            RichText::new(&c.short_oid)
                                                                .font(FontId::new(11.0, FontFamily::Monospace))
                                                                .strong()
                                                                .color(palette.accent),
                                                        );
                                                    });
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.label(
                                                            RichText::new(&c.relative_time)
                                                                .small()
                                                                .color(palette.text_muted),
                                                        );
                                                    },
                                                );
                                            });
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&c.message)
                                                        .strong()
                                                        .color(palette.text_primary),
                                                )
                                                .truncate(),
                                            );
                                            ui.label(
                                                RichText::new(&c.author)
                                                    .small()
                                                    .color(palette.text_secondary),
                                            );
                                        });
                                    })
                                    .response
                                    .interact(egui::Sense::click());
                                if resp.clicked() {
                                    clicked = true;
                                }
                            });
                            if clicked {
                                state.selected_idx = idx;
                                action = Some(GitHistoryAction::SelectCommit);
                            }
                            ui.add_space(6.0);
                        }
                    });
            },
        );

        ui.separator();

        // Right: Scrubber, Changed Files, Find/Go-to-Line, Diff Viewer & Zoom Status Bar
        ui.allocate_ui_with_layout(
            egui::vec2(right_w, body_h),
            Layout::top_down(Align::Min),
            |ui| {
                let total = state.commits.len();
                let cur_commit = &state.commits[state.selected_idx.min(total - 1)];

                // Header bar with revision scrubber & actions
                Frame::new()
                    .fill(palette.panel_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let rev_num = total - state.selected_idx;
                            ui.label(
                                RichText::new(format!(
                                    "Revision {rev_num} of {total}  •  {}",
                                    cur_commit.short_oid
                                ))
                                .strong()
                                .font(FontId::new(12.5, FontFamily::Monospace))
                                .color(palette.text_primary),
                            );

                            if total > 1 {
                                let mut slider_val = rev_num;
                                if ui
                                    .add(
                                        egui::Slider::new(&mut slider_val, 1..=total)
                                            .show_value(false),
                                    )
                                    .changed()
                                {
                                    state.selected_idx = total - slider_val;
                                    action = Some(GitHistoryAction::SelectCommit);
                                }
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.toggle_value(&mut state.find_open, "Find");
                                if ui.button("Copy Hash").clicked() {
                                    action =
                                        Some(GitHistoryAction::CopyText(cur_commit.oid.clone()));
                                }
                                if !state.new_content.is_empty() && ui.button("Copy File").clicked()
                                {
                                    action =
                                        Some(GitHistoryAction::CopyText(state.new_content.clone()));
                                }
                                if state.scope == GitHistoryScope::SingleFile
                                    || state.selected_commit_file.is_some()
                                {
                                    if ui.button("Open With").clicked() {
                                        action = Some(GitHistoryAction::OpenCurrentInIde);
                                    }
                                    if state.scope == GitHistoryScope::SingleFile
                                        && ui.button("Restore Version").clicked()
                                    {
                                        state.confirm_restore = true;
                                    }
                                }
                            });
                        });

                        ui.label(
                            RichText::new(format!(
                                "{}  —  {} ({})",
                                cur_commit.message, cur_commit.author, cur_commit.relative_time
                            ))
                            .small()
                            .color(palette.text_secondary),
                        );

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut settings.default_diff_mode,
                                DiffViewMode::SideBySide,
                                DiffViewMode::SideBySide.label(),
                            );
                            ui.selectable_value(
                                &mut settings.default_diff_mode,
                                DiffViewMode::Unified,
                                DiffViewMode::Unified.label(),
                            );
                            ui.selectable_value(
                                &mut settings.default_diff_mode,
                                DiffViewMode::FullFile,
                                DiffViewMode::FullFile.label(),
                            );
                            ui.separator();
                            if settings.default_diff_mode != DiffViewMode::FullFile {
                                ui.toggle_value(&mut state.only_changes, "Only Changes");
                            }
                        });
                    });

                // Changed files strip in RepoLog mode
                if state.scope == GitHistoryScope::RepoLog && !state.changed_files.is_empty() {
                    ui.add_space(6.0);
                    Frame::new()
                        .fill(palette.elevated_bg)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "FILES CHANGED IN {} ({})",
                                        cur_commit.short_oid,
                                        state.changed_files.len()
                                    ))
                                    .size(10.5)
                                    .strong()
                                    .color(palette.text_muted),
                                );
                                if let Some(sel_f) = state.selected_commit_file.clone() {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.small_button("Open in Editor").clicked() {
                                            action =
                                                Some(GitHistoryAction::OpenInEditor(sel_f.clone()));
                                        }
                                        if ui.small_button("Solo File History").clicked() {
                                            action =
                                                Some(GitHistoryAction::InspectFileHistory(sel_f));
                                        }
                                    });
                                }
                            });
                            egui::ScrollArea::horizontal()
                                .id_salt("commit_files_strip")
                                .max_height(52.0)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for cf in &state.changed_files {
                                            let is_sel = state.selected_commit_file.as_deref()
                                                == Some(cf.path.as_str());
                                            let label = format!(
                                                "{} (+{} -{})",
                                                cf.path, cf.added, cf.deleted
                                            );
                                            if ui
                                                .selectable_label(
                                                    is_sel,
                                                    RichText::new(label)
                                                        .font(FontId::new(
                                                            11.5,
                                                            FontFamily::Monospace,
                                                        )),
                                                )
                                                .clicked()
                                            {
                                                state.selected_commit_file = Some(cf.path.clone());
                                                action = Some(GitHistoryAction::SelectCommitFile(
                                                    cf.path.clone(),
                                                ));
                                            }
                                        }
                                    });
                                });
                        });
                }

                // Compute visible diff rows (respecting Only Changes filter with 3 lines of context)
                let visible_rows: Vec<(usize, &DiffRow)> = if state.only_changes
                    && settings.default_diff_mode != DiffViewMode::FullFile
                {
                    let changed_indices: Vec<usize> = state
                        .diff_rows
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r.kind != DiffRowKind::Equal)
                        .map(|(i, _)| i)
                        .collect();
                    state
                        .diff_rows
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| {
                            changed_indices
                                .iter()
                                .any(|&ci| ci.abs_diff(*i) <= 3)
                        })
                        .collect()
                } else {
                    state.diff_rows.iter().enumerate().collect()
                };

                // Find Bar (Ctrl+F)
                if state.find_open {
                    let needle = if state.case_sensitive {
                        state.find_query.clone()
                    } else {
                        state.find_query.to_lowercase()
                    };
                    let match_positions: Vec<usize> = if needle.is_empty() {
                        Vec::new()
                    } else if settings.default_diff_mode == DiffViewMode::FullFile {
                        state
                            .new_content
                            .lines()
                            .enumerate()
                            .filter_map(|(i, l)| {
                                let ok = if state.case_sensitive {
                                    l.contains(&needle)
                                } else {
                                    l.to_lowercase().contains(&needle)
                                };
                                if ok { Some(i) } else { None }
                            })
                            .collect()
                    } else {
                        visible_rows
                            .iter()
                            .enumerate()
                            .filter_map(|(vis_idx, (_, r))| {
                                if diff_row_matches(r, &needle, state.case_sensitive) {
                                    Some(vis_idx)
                                } else {
                                    None
                                }
                            })
                            .collect()
                    };

                    if !match_positions.is_empty() {
                        state.current_match_idx =
                            state.current_match_idx.min(match_positions.len() - 1);
                    } else {
                        state.current_match_idx = 0;
                    }

                    ui.add_space(4.0);
                    Frame::new()
                        .fill(palette.panel_bg)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Find:").strong());
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut state.find_query)
                                        .hint_text("Search in diff / file...")
                                        .desired_width(200.0),
                                );
                                if resp.changed() && !match_positions.is_empty() {
                                    state.current_match_idx = 0;
                                    state.scroll_to_row = Some(match_positions[0]);
                                }
                                ui.toggle_value(&mut state.case_sensitive, "Aa")
                                    .on_hover_text("Case sensitive");
                                if !state.find_query.is_empty() {
                                    let msg = if match_positions.is_empty() {
                                        "0 matches".to_owned()
                                    } else {
                                        format!(
                                            "{} / {}",
                                            state.current_match_idx + 1,
                                            match_positions.len()
                                        )
                                    };
                                    ui.label(
                                        RichText::new(msg).small().color(palette.text_secondary),
                                    );
                                }
                                if !match_positions.is_empty() {
                                    if ui.small_button("Prev").clicked() {
                                        state.current_match_idx = (state.current_match_idx
                                            + match_positions.len()
                                            - 1)
                                            % match_positions.len();
                                        state.scroll_to_row =
                                            Some(match_positions[state.current_match_idx]);
                                    }
                                    if ui.small_button("Next").clicked()
                                        || (resp.lost_focus()
                                            && ui.input(|i| i.key_pressed(Key::Enter)))
                                    {
                                        state.current_match_idx =
                                            (state.current_match_idx + 1) % match_positions.len();
                                        state.scroll_to_row =
                                            Some(match_positions[state.current_match_idx]);
                                    }
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button("×").clicked() {
                                        state.find_open = false;
                                    }
                                });
                            });
                        });
                }

                // Go-to-Line Bar (Ctrl+G)
                if state.goto_open {
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(palette.panel_bg)
                        .stroke(Stroke::new(1.0_f32, palette.border))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(10, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Go to Line (Ctrl+G):").strong());
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut state.goto_input)
                                        .hint_text("Line...")
                                        .desired_width(90.0),
                                );
                                let trigger = ui.small_button("Jump").clicked()
                                    || (resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(Key::Enter)));
                                if trigger
                                    && let Ok(ln) = state.goto_input.trim().parse::<usize>()
                                {
                                    state.scroll_to_row = Some(ln.saturating_sub(1));
                                    state.goto_open = false;
                                }
                                if ui.small_button("×").clicked() {
                                    state.goto_open = false;
                                }
                            });
                        });
                }

                if state.confirm_restore {
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(palette.warning_soft)
                        .stroke(Stroke::new(1.0_f32, palette.warning))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Overwrite working file with this historical commit version?")
                                        .strong()
                                        .color(palette.warning),
                                );
                                if ui.button("Confirm Restore").clicked() {
                                    state.confirm_restore = false;
                                    action = Some(GitHistoryAction::RestoreSelectedCommit);
                                }
                                if ui.button("Cancel").clicked() {
                                    state.confirm_restore = false;
                                }
                            });
                        });
                }

                ui.add_space(6.0);

                // Diff / File body (reserve 32px at bottom for status bar)
                let viewer_h = (ui.available_height() - 32.0).max(140.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(right_w, viewer_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        let mut scroll = egui::ScrollArea::both()
                            .id_salt("git_diff_scroll")
                            .enable_scrolling(!ctrl_held);
                        if let Some(target_row) = state.scroll_to_row.take() {
                            let row_h = settings.code_font_size * settings.code_line_height;
                            let target_y =
                                ((target_row.saturating_sub(3)) as f32 * row_h).max(0.0);
                            scroll = scroll.vertical_scroll_offset(target_y);
                        }

                        let code_sz = settings.code_font_size;
                        let exact_row_h = ui.fonts(|f| {
                            f.row_height(&FontId::new(code_sz, FontFamily::Monospace))
                        });

                        // Virtualize Unified & Side-by-Side diffs via `show_rows` (O(visible) widgets)
                        if !visible_rows.is_empty()
                            && !settings.word_wrap
                            && settings.default_diff_mode == DiffViewMode::SideBySide
                        {
                            let half = (right_w * 0.48 - 6.0).max(160.0);
                            scroll.show_rows(ui, exact_row_h + 2.0, visible_rows.len(), |ui, range| {
                                for (_, row) in &visible_rows[range] {
                                    let (bg_l, bg_r) = match row.kind {
                                        DiffRowKind::Equal => {
                                            (Color32::TRANSPARENT, Color32::TRANSPARENT)
                                        }
                                        DiffRowKind::Deleted => {
                                            (palette.diff_del_bg, Color32::TRANSPARENT)
                                        }
                                        DiffRowKind::Added => {
                                            (Color32::TRANSPARENT, palette.diff_add_bg)
                                        }
                                        DiffRowKind::Modified => {
                                            (palette.diff_del_bg, palette.diff_add_bg)
                                        }
                                    };
                                    ui.horizontal(|ui| {
                                        Frame::new().fill(bg_l).show(ui, |ui| {
                                            ui.set_min_width(half);
                                            ui.set_max_width(half);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!(
                                                        "{:>4}  {}",
                                                        fmt_opt(row.old_line),
                                                        row.old_text
                                                    ))
                                                    .font(FontId::new(code_sz, FontFamily::Monospace)),
                                                )
                                                .truncate(),
                                            );
                                        });
                                        Frame::new().fill(bg_r).show(ui, |ui| {
                                            ui.set_min_width(half);
                                            ui.set_max_width(half);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!(
                                                        "{:>4}  {}",
                                                        fmt_opt(row.new_line),
                                                        row.new_text
                                                    ))
                                                    .font(FontId::new(code_sz, FontFamily::Monospace)),
                                                )
                                                .truncate(),
                                            );
                                        });
                                    });
                                }
                            });
                        } else if !visible_rows.is_empty()
                            && !settings.word_wrap
                            && settings.default_diff_mode == DiffViewMode::Unified
                        {
                            // Pre-flatten Unified entries so Modified rows map cleanly to 2 fixed-height rows
                            let mut flat: Vec<(Color32, Color32, String)> =
                                Vec::with_capacity(visible_rows.len());
                            for (_, row) in &visible_rows {
                                match row.kind {
                                    DiffRowKind::Equal => flat.push((
                                        Color32::TRANSPARENT,
                                        palette.text_secondary,
                                        format!(
                                            "{:>4} {:>4}   {}",
                                            fmt_opt(row.old_line),
                                            fmt_opt(row.new_line),
                                            row.new_text
                                        ),
                                    )),
                                    DiffRowKind::Deleted => flat.push((
                                        palette.diff_del_bg,
                                        palette.error,
                                        format!("{:>4}      - {}", fmt_opt(row.old_line), row.old_text),
                                    )),
                                    DiffRowKind::Modified => {
                                        flat.push((
                                            palette.diff_del_bg,
                                            palette.error,
                                            format!(
                                                "{:>4}      - {}",
                                                fmt_opt(row.old_line),
                                                row.old_text
                                            ),
                                        ));
                                        flat.push((
                                            palette.diff_add_bg,
                                            palette.success,
                                            format!(
                                                "     {:>4} + {}",
                                                fmt_opt(row.new_line),
                                                row.new_text
                                            ),
                                        ));
                                    }
                                    DiffRowKind::Added => flat.push((
                                        palette.diff_add_bg,
                                        palette.success,
                                        format!("     {:>4} + {}", fmt_opt(row.new_line), row.new_text),
                                    )),
                                }
                            }
                            scroll.show_rows(ui, exact_row_h + 2.0, flat.len(), |ui, range| {
                                for (bg, fg, text) in &flat[range] {
                                    Frame::new().fill(*bg).show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.label(
                                            RichText::new(text)
                                                .font(FontId::new(code_sz, FontFamily::Monospace))
                                                .color(*fg),
                                        );
                                    });
                                }
                            });
                        } else {
                        scroll.show(ui, |ui| {
                            if visible_rows.is_empty() && !state.commit_patch.is_empty() {
                                for line in state.commit_patch.lines().take(500) {
                                    let col = if line.starts_with('+') && !line.starts_with("+++") {
                                        palette.success
                                    } else if line.starts_with('-') && !line.starts_with("---") {
                                        palette.error
                                    } else if line.starts_with("@@") {
                                        palette.crate_color
                                    } else {
                                        palette.text_secondary
                                    };
                                    ui.label(
                                        RichText::new(line)
                                            .font(FontId::new(code_sz, FontFamily::Monospace))
                                            .color(col),
                                    );
                                }
                                return;
                            }

                            match settings.default_diff_mode {
                                DiffViewMode::FullFile => {
                                    let file_lang = state
                                        .file_rel
                                        .as_deref()
                                        .or(state.selected_commit_file.as_deref())
                                        .map(std::path::Path::new)
                                        .and_then(crate::parser::SourceLanguage::from_path);
                                    let mut h = DefaultHasher::new();
                                    state.new_content.hash(&mut h);
                                    code_sz.to_bits().hash(&mut h);
                                    file_lang.hash(&mut h);
                                    palette.is_dark.hash(&mut h);
                                    palette.accent.to_array().hash(&mut h);
                                    palette.syntax.keyword.to_array().hash(&mut h);
                                    let key = h.finish();
                                    if state
                                        .cached_fullfile_job
                                        .as_ref()
                                        .is_none_or(|(k, _)| *k != key)
                                    {
                                        let job = highlight_rust_code(
                                            &state.new_content,
                                            palette,
                                            code_sz,
                                            file_lang,
                                        );
                                        state.cached_fullfile_job = Some((key, job));
                                    }
                                    if let Some((_, job)) = &state.cached_fullfile_job {
                                        ui.label(job.clone());
                                    }
                                }
                                DiffViewMode::Unified => {
                                    for (_, row) in &visible_rows {
                                        match row.kind {
                                            DiffRowKind::Equal => {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{:>4} {:>4}   {}",
                                                        fmt_opt(row.old_line),
                                                        fmt_opt(row.new_line),
                                                        row.new_text
                                                    ))
                                                    .font(FontId::new(code_sz, FontFamily::Monospace))
                                                    .color(palette.text_secondary),
                                                );
                                            }
                                            DiffRowKind::Deleted | DiffRowKind::Modified => {
                                                Frame::new().fill(palette.diff_del_bg).show(ui, |ui| {
                                                    ui.set_min_width(ui.available_width());
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{:>4}      - {}",
                                                            fmt_opt(row.old_line),
                                                            row.old_text
                                                        ))
                                                        .font(FontId::new(code_sz, FontFamily::Monospace))
                                                        .color(palette.error),
                                                    );
                                                });
                                                if row.kind == DiffRowKind::Modified {
                                                    Frame::new().fill(palette.diff_add_bg).show(ui, |ui| {
                                                        ui.set_min_width(ui.available_width());
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "     {:>4} + {}",
                                                                fmt_opt(row.new_line),
                                                                row.new_text
                                                            ))
                                                            .font(FontId::new(code_sz, FontFamily::Monospace))
                                                            .color(palette.success),
                                                        );
                                                    });
                                                }
                                            }
                                            DiffRowKind::Added => {
                                                Frame::new().fill(palette.diff_add_bg).show(ui, |ui| {
                                                    ui.set_min_width(ui.available_width());
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "     {:>4} + {}",
                                                            fmt_opt(row.new_line),
                                                            row.new_text
                                                        ))
                                                        .font(FontId::new(code_sz, FontFamily::Monospace))
                                                        .color(palette.success),
                                                    );
                                                });
                                            }
                                        }
                                    }
                                }
                                DiffViewMode::SideBySide => {
                                    let half = (right_w * 0.48 - 6.0).max(160.0);
                                    for (_, row) in &visible_rows {
                                        let (bg_l, bg_r) = match row.kind {
                                            DiffRowKind::Equal => {
                                                (Color32::TRANSPARENT, Color32::TRANSPARENT)
                                            }
                                            DiffRowKind::Deleted => {
                                                (palette.diff_del_bg, Color32::TRANSPARENT)
                                            }
                                            DiffRowKind::Added => {
                                                (Color32::TRANSPARENT, palette.diff_add_bg)
                                            }
                                            DiffRowKind::Modified => {
                                                (palette.diff_del_bg, palette.diff_add_bg)
                                            }
                                        };
                                        ui.horizontal(|ui| {
                                            Frame::new().fill(bg_l).show(ui, |ui| {
                                                ui.set_min_width(half);
                                                ui.set_max_width(half);
                                                let lbl = egui::Label::new(
                                                    RichText::new(format!(
                                                        "{:>4}  {}",
                                                        fmt_opt(row.old_line),
                                                        row.old_text
                                                    ))
                                                    .font(FontId::new(code_sz, FontFamily::Monospace)),
                                                );
                                                ui.add(if settings.word_wrap {
                                                    lbl.wrap()
                                                } else {
                                                    lbl.truncate()
                                                });
                                            });
                                            Frame::new().fill(bg_r).show(ui, |ui| {
                                                ui.set_min_width(half);
                                                ui.set_max_width(half);
                                                let lbl = egui::Label::new(
                                                    RichText::new(format!(
                                                        "{:>4}  {}",
                                                        fmt_opt(row.new_line),
                                                        row.new_text
                                                    ))
                                                    .font(FontId::new(code_sz, FontFamily::Monospace)),
                                                );
                                                ui.add(if settings.word_wrap {
                                                    lbl.wrap()
                                                } else {
                                                    lbl.truncate()
                                                });
                                            });
                                        });
                                    }
                                }
                            }
                        });
                        }
                    },
                );

                // Bottom Status Bar (matching Code Editor: Go-to-Line, Diff stats, Wrap, Code Zoom)
                let added_cnt = state
                    .diff_rows
                    .iter()
                    .filter(|r| matches!(r.kind, DiffRowKind::Added | DiffRowKind::Modified))
                    .count();
                let del_cnt = state
                    .diff_rows
                    .iter()
                    .filter(|r| matches!(r.kind, DiffRowKind::Deleted | DiffRowKind::Modified))
                    .count();

                Frame::new()
                    .fill(palette.panel_bg)
                    .stroke(Stroke::new(1.0_f32, palette.border))
                    .inner_margin(egui::Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if ui
                                .small_button(format!("{} lines", state.diff_rows.len()))
                                .on_hover_text("Go to line (Ctrl+G)")
                                .clicked()
                            {
                                state.goto_open = !state.goto_open;
                            }
                            ui.label(
                                RichText::new(format!("+{added_cnt}"))
                                    .small()
                                    .color(palette.success),
                            );
                            ui.label(
                                RichText::new(format!("-{del_cnt}"))
                                    .small()
                                    .color(palette.error),
                            );

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if code_zoom_controls(ui, &mut settings.code_font_size, palette) {
                                    action = Some(GitHistoryAction::FontSizeChanged);
                                }
                                ui.separator();
                                ui.toggle_value(&mut settings.word_wrap, "Wrap");
                            });
                        });
                    });
            },
        );
    });

    action
}

fn fmt_opt(n: Option<usize>) -> String {
    n.map(|v| v.to_string()).unwrap_or_default()
}
