use egui::{Align, Color32, CornerRadius, Frame, Layout, RichText, Stroke, Ui};

use crate::config::{AppSettings, DiffViewMode};
use crate::git::{CommitFileChange, DiffRow, DiffRowKind, GitCommit};
use crate::theme::ThemePalette;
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
}

pub enum GitHistoryAction {
    SwitchScope(GitHistoryScope),
    SelectCommit,
    SelectCommitFile(String),
    InspectFileHistory(String),
    RestoreSelectedCommit,
    CopyCommitHash(String),
    OpenCurrentInIde,
    OpenInEditor(String),
}

pub fn show_git_history_view(
    ui: &mut Ui,
    state: &mut GitHistoryState,
    settings: &mut AppSettings,
    palette: &ThemePalette,
) -> Option<GitHistoryAction> {
    let mut action = None;

    if !state.is_git_repo {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("This folder is not a Git repository. Initialize Git to browse commit history & diffs.")
                    .size(14.5)
                    .color(palette.text_muted),
            );
        });
        return None;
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

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} commits loaded", state.commits.len()))
                            .small()
                            .color(palette.text_muted),
                    );
                });
            });
        });

    ui.add_space(8.0);

    if state.commits.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("No Git commits found for this selection yet.")
                    .size(14.5)
                    .color(palette.text_muted),
            );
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
                                                            .monospace()
                                                            .strong()
                                                            .size(11.0)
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
        });

        ui.separator();

        // Right: Scrubber, Changed Files in Commit, & Syntax-Highlighted Diff Viewer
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
                            .monospace()
                            .color(palette.text_primary),
                        );

                        if total > 1 {
                            let mut slider_val = rev_num;
                            if ui
                                .add(egui::Slider::new(&mut slider_val, 1..=total).show_value(false))
                                .changed()
                            {
                                state.selected_idx = total - slider_val;
                                action = Some(GitHistoryAction::SelectCommit);
                            }
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Copy Hash").clicked() {
                                action = Some(GitHistoryAction::CopyCommitHash(cur_commit.oid.clone()));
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
                    });
                });

            // Changed files strip in RepoLog mode (click any file to view its exact side-by-side diff!)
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
                                        action = Some(GitHistoryAction::OpenInEditor(sel_f.clone()));
                                    }
                                    if ui.small_button("Solo File History").clicked() {
                                        action = Some(GitHistoryAction::InspectFileHistory(sel_f));
                                    }
                                });
                            }
                        });
                        egui::ScrollArea::horizontal()
                            .id_salt("commit_files_strip")
                            .max_height(56.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    for cf in &state.changed_files {
                                        let is_sel = state.selected_commit_file.as_deref()
                                            == Some(cf.path.as_str());
                                        let label = format!(
                                            "{} (+{} -{})",
                                            cf.path, cf.added, cf.deleted
                                        );
                                        if ui.selectable_label(is_sel, RichText::new(label).monospace().size(11.5)).clicked() {
                                            state.selected_commit_file = Some(cf.path.clone());
                                            action = Some(GitHistoryAction::SelectCommitFile(cf.path.clone()));
                                        }
                                    }
                                });
                            });
                    });
            }

            if state.confirm_restore {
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

            // Diff / File body
            egui::ScrollArea::both()
                .id_salt("git_diff_scroll")
                .show(ui, |ui| {
                    if state.diff_rows.is_empty() && !state.commit_patch.is_empty() {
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
                                    .monospace()
                                    .size(settings.code_font_size - 1.0)
                                    .color(col),
                            );
                        }
                        return;
                    }

                    match settings.default_diff_mode {
                        DiffViewMode::FullFile => {
                            let job = highlight_rust_code(
                                &state.new_content,
                                palette,
                                settings.code_font_size,
                            );
                            ui.label(job);
                        }
                        DiffViewMode::Unified => {
                            for row in &state.diff_rows {
                                match row.kind {
                                    DiffRowKind::Equal => {
                                        ui.label(
                                            RichText::new(format!(
                                                "{:>4} {:>4}   {}",
                                                fmt_opt(row.old_line),
                                                fmt_opt(row.new_line),
                                                row.new_text
                                            ))
                                            .monospace()
                                            .size(settings.code_font_size - 1.0)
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
                                                .monospace()
                                                .size(settings.code_font_size - 1.0)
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
                                                    .monospace()
                                                    .size(settings.code_font_size - 1.0)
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
                                                .monospace()
                                                .size(settings.code_font_size - 1.0)
                                                .color(palette.success),
                                            );
                                        });
                                    }
                                }
                            }
                        }
                        DiffViewMode::SideBySide => {
                            let half = (right_w * 0.48 - 6.0).max(160.0);
                            for row in &state.diff_rows {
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
                                                .monospace()
                                                .size(settings.code_font_size - 1.0),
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
                                                .monospace()
                                                .size(settings.code_font_size - 1.0),
                                            )
                                            .truncate(),
                                        );
                                    });
                                });
                            }
                        }
                    }
                });
        });
    });

    action
}

fn fmt_opt(n: Option<usize>) -> String {
    n.map(|v| v.to_string()).unwrap_or_default()
}
