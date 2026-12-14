use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Layout, RichText, Stroke,
    Window,
};

use crate::git::{PrTarget, parse_pr_input};
use crate::theme::ThemePalette;
use crate::ui::components::{badge_pill, primary_button, section_kicker};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GitOpsTab {
    #[default]
    Branches,
    PullRequests,
    WorkingTree,
}

#[derive(Debug, Default)]
pub struct GitOpsModalState {
    pub open: bool,
    pub tab: GitOpsTab,
    pub running: bool,
    pub running_label: String,
    pub last_output: Option<(bool, String)>,

    // Branches tab
    pub branch_search: String,
    pub new_branch_name: String,
    pub remote_branches: Vec<String>,
    pub remotes: Vec<(String, String)>,

    // Pull PR / Fork tab
    pub pr_input: String,
    pub selected_remote: String,
    pub custom_pr_branch: String,

    // Working Tree tab
    pub changes: Vec<(String, String)>,
    pub commit_message: String,
    pub stash_message: String,
}

#[derive(Debug, Clone)]
pub enum GitOpsAction {
    RefreshMetadata,
    CheckoutBranch { branch: String, is_remote: bool },
    CreateBranch(String),
    DeleteBranch(String),
    FetchAll,
    PullCurrent,
    StashPush(String),
    StashPop,
    StageAllAndCommit(String),
    FetchAndCheckoutPr {
        input: String,
        remote: String,
        custom_local_branch: Option<String>,
    },
}

#[allow(clippy::too_many_arguments)]
pub fn show_git_ops_modal(
    ctx: &egui::Context,
    state: &mut GitOpsModalState,
    current_branch: Option<&str>,
    local_branches: &[String],
    palette: &ThemePalette,
) -> Option<GitOpsAction> {
    if !state.open {
        return None;
    }

    if state.selected_remote.is_empty() {
        state.selected_remote = state
            .remotes
            .first()
            .map(|(n, _)| n.clone())
            .unwrap_or_else(|| "origin".to_owned());
    }

    let mut action = None;
    let mut is_open = state.open;

    Window::new("Git Operations, Branches & Pull Requests")
        .open(&mut is_open)
        .collapsible(false)
        .resizable(true)
        .default_width(660.0)
        .default_height(540.0)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            // Top Header: Current Branch + Running Status + Refresh
            ui.horizontal(|ui| {
                ui.label(RichText::new("Current Branch:").small().color(palette.text_muted));
                badge_pill(
                    ui,
                    current_branch.unwrap_or("detached HEAD"),
                    palette.entry_color,
                    palette.accent_soft,
                    Some(palette.accent),
                );
                if state.running {
                    ui.add_space(8.0);
                    ui.add(egui::Spinner::new().size(14.0).color(palette.accent));
                    ui.label(
                        RichText::new(&state.running_label)
                            .small()
                            .color(palette.accent),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled(!state.running, egui::Button::new("⟳ Refresh"))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        action = Some(GitOpsAction::RefreshMetadata);
                    }
                });
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.selectable_value(&mut state.tab, GitOpsTab::Branches, "Branches & Sync");
                ui.selectable_value(&mut state.tab, GitOpsTab::PullRequests, "Pull PR / Fork");
                let wt_lbl = if state.changes.is_empty() {
                    "Working Tree".to_owned()
                } else {
                    format!("Working Tree ({})", state.changes.len())
                };
                ui.selectable_value(&mut state.tab, GitOpsTab::WorkingTree, wt_lbl);
            });
            ui.separator();

            let enabled = !state.running;

            egui::ScrollArea::vertical()
                .max_height(370.0)
                .auto_shrink([false, false])
                .show(ui, |ui| match state.tab {
                    GitOpsTab::Branches => {
                        // Sync Toolbar
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(enabled, egui::Button::new("⟳ Fetch All (--prune)"))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                action = Some(GitOpsAction::FetchAll);
                            }
                            if ui
                                .add_enabled(enabled, egui::Button::new("↓ Pull (ff-only)"))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                action = Some(GitOpsAction::PullCurrent);
                            }
                            if ui
                                .add_enabled(enabled, egui::Button::new("Stash Changes"))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                action = Some(GitOpsAction::StashPush(String::new()));
                            }
                            if ui
                                .add_enabled(enabled, egui::Button::new("Pop Stash"))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                action = Some(GitOpsAction::StashPop);
                            }
                        });

                        ui.add_space(8.0);
                        // Create new branch card
                        Frame::new()
                            .fill(palette.elevated_bg)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_kicker(ui, "CREATE NEW BRANCH", palette);
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.new_branch_name)
                                            .hint_text("e.g. feat/my-feature")
                                            .desired_width((ui.available_width() - 150.0).max(160.0)),
                                    );
                                    if ui
                                        .add_enabled(
                                            enabled && !state.new_branch_name.trim().is_empty(),
                                            egui::Button::new("+ Create & Switch"),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        let name = std::mem::take(&mut state.new_branch_name);
                                        action = Some(GitOpsAction::CreateBranch(name));
                                    }
                                });
                            });

                        ui.add_space(8.0);
                        ui.add(
                            egui::TextEdit::singleline(&mut state.branch_search)
                                .hint_text("Filter local & remote branches...")
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.0);

                        let q = state.branch_search.to_lowercase();
                        section_kicker(
                            ui,
                            &format!("LOCAL BRANCHES ({})", local_branches.len()),
                            palette,
                        );
                        ui.add_space(4.0);
                        for br in local_branches {
                            if !q.is_empty() && !br.to_lowercase().contains(&q) {
                                continue;
                            }
                            let is_cur = current_branch == Some(br.as_str());
                            Frame::new()
                                .fill(if is_cur { palette.accent_soft } else { palette.panel_bg })
                                .stroke(Stroke::new(
                                    if is_cur { 1.0_f32 } else { 0.6_f32 },
                                    if is_cur { palette.accent } else { palette.border },
                                ))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(if is_cur {
                                                format!("● {br}")
                                            } else {
                                                br.clone()
                                            })
                                            .font(FontId::new(12.0, FontFamily::Monospace))
                                            .strong()
                                            .color(if is_cur {
                                                palette.accent
                                            } else {
                                                palette.text_primary
                                            }),
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if !is_cur {
                                                if ui
                                                    .add_enabled(enabled, egui::Button::new("Delete").small())
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .clicked()
                                                {
                                                    action = Some(GitOpsAction::DeleteBranch(br.clone()));
                                                }
                                                if ui
                                                    .add_enabled(enabled, egui::Button::new("Switch").small())
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .clicked()
                                                {
                                                    action = Some(GitOpsAction::CheckoutBranch {
                                                        branch: br.clone(),
                                                        is_remote: false,
                                                    });
                                                }
                                            } else {
                                                badge_pill(
                                                    ui,
                                                    "ACTIVE",
                                                    palette.accent,
                                                    palette.panel_bg,
                                                    Some(palette.accent),
                                                );
                                            }
                                        });
                                    });
                                });
                            ui.add_space(3.0);
                        }

                        if !state.remote_branches.is_empty() {
                            ui.add_space(8.0);
                            section_kicker(
                                ui,
                                &format!("REMOTE BRANCHES ({})", state.remote_branches.len()),
                                palette,
                            );
                            ui.add_space(4.0);
                            for rbr in state.remote_branches.iter().take(80) {
                                if !q.is_empty() && !rbr.to_lowercase().contains(&q) {
                                    continue;
                                }
                                Frame::new()
                                    .fill(palette.panel_bg)
                                    .stroke(Stroke::new(0.6_f32, palette.border))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(egui::Margin::symmetric(8, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(rbr)
                                                    .font(FontId::new(11.5, FontFamily::Monospace))
                                                    .color(palette.text_secondary),
                                            );
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if ui
                                                    .add_enabled(enabled, egui::Button::new("Checkout").small())
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .clicked()
                                                {
                                                    action = Some(GitOpsAction::CheckoutBranch {
                                                        branch: rbr.clone(),
                                                        is_remote: true,
                                                    });
                                                }
                                            });
                                        });
                                    });
                                ui.add_space(3.0);
                            }
                        }
                    }

                    GitOpsTab::PullRequests => {
                        Frame::new()
                            .fill(palette.elevated_bg)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(12.0)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_kicker(
                                    ui,
                                    "PULL INTERNAL PR OR FORK PR VIA LINK OR #ID",
                                    palette,
                                );
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("PR #ID, GitHub/GitLab PR URL, or Fork Branch URL:")
                                        .small()
                                        .color(palette.text_secondary),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut state.pr_input)
                                        .hint_text("#123  or  https://github.com/owner/repo/pull/123  or  https://github.com/fork/repo/tree/branch")
                                        .desired_width(f32::INFINITY),
                                );
                                ui.add_space(8.0);

                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Remote (for #ID):").small().color(palette.text_secondary));
                                    egui::ComboBox::from_id_salt("git_ops_pr_remote")
                                        .selected_text(&state.selected_remote)
                                        .width(120.0)
                                        .show_ui(ui, |ui| {
                                            if state.remotes.is_empty() {
                                                ui.selectable_value(
                                                    &mut state.selected_remote,
                                                    "origin".to_owned(),
                                                    "origin",
                                                );
                                            } else {
                                                for (rname, rurl) in &state.remotes {
                                                    ui.selectable_value(
                                                        &mut state.selected_remote,
                                                        rname.clone(),
                                                        rname,
                                                    )
                                                    .on_hover_text(rurl);
                                                }
                                            }
                                        });

                                    ui.add_space(10.0);
                                    ui.label(RichText::new("Local branch (optional):").small().color(palette.text_secondary));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.custom_pr_branch)
                                            .hint_text("auto: pr-123")
                                            .desired_width(150.0),
                                    );
                                });

                                ui.add_space(8.0);
                                // Live parse preview so user knows exactly what will be fetched
                                if !state.pr_input.trim().is_empty() {
                                    match parse_pr_input(&state.pr_input) {
                                        Ok(PrTarget::PullRequest {
                                            remote_or_url,
                                            number,
                                            is_gitlab_mr,
                                        }) => {
                                            let src = remote_or_url
                                                .as_deref()
                                                .unwrap_or(&state.selected_remote);
                                            let kind = if is_gitlab_mr { "GitLab MR" } else { "Pull Request" };
                                            ui.label(
                                                RichText::new(format!(
                                                    "✓ Will fetch {kind} #{number} from {src} (works for both internal & fork PRs)"
                                                ))
                                                .small()
                                                .color(palette.success),
                                            );
                                        }
                                        Ok(PrTarget::ForkBranch {
                                            repo_url,
                                            owner,
                                            branch,
                                        }) => {
                                            ui.label(
                                                RichText::new(format!(
                                                    "✓ Will fetch fork branch '{branch}' from {owner} ({repo_url})"
                                                ))
                                                .small()
                                                .color(palette.success),
                                            );
                                        }
                                        Err(e) => {
                                            ui.label(RichText::new(e).small().color(palette.warning));
                                        }
                                    }
                                }

                                ui.add_space(10.0);
                                ui.add_enabled_ui(
                                    enabled && parse_pr_input(&state.pr_input).is_ok(),
                                    |ui| {
                                        if primary_button(
                                            ui,
                                            "Fetch & Checkout PR / Fork",
                                            palette,
                                            Some(egui::vec2(210.0, 30.0)),
                                        )
                                        .clicked()
                                        {
                                            let custom = if state.custom_pr_branch.trim().is_empty() {
                                                None
                                            } else {
                                                Some(state.custom_pr_branch.trim().to_owned())
                                            };
                                            action = Some(GitOpsAction::FetchAndCheckoutPr {
                                                input: state.pr_input.trim().to_owned(),
                                                remote: state.selected_remote.clone(),
                                                custom_local_branch: custom,
                                            });
                                        }
                                    },
                                );
                            });

                        ui.add_space(10.0);
                        Frame::new()
                            .fill(palette.panel_bg)
                            .stroke(Stroke::new(0.8_f32, palette.border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_kicker(ui, "SUPPORTED FORMATS", palette);
                                ui.add_space(4.0);
                                for (ex, desc) in [
                                    ("#123 or 123", "Fetches pull/123/head from selected remote (internal or fork PR)"),
                                    ("https://github.com/owner/repo/pull/123", "Fetches PR #123 directly from that GitHub repo"),
                                    ("https://gitlab.com/org/repo/-/merge_requests/45", "Fetches GitLab MR #45 via refs/merge-requests/45/head"),
                                    ("https://github.com/forkuser/repo/tree/my-branch", "Fetches a branch directly from any external fork"),
                                ] {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(ex)
                                                .font(FontId::new(11.0, FontFamily::Monospace))
                                                .color(palette.accent),
                                        );
                                        ui.label(RichText::new(format!("— {desc}")).small().color(palette.text_secondary));
                                    });
                                }
                            });
                    }

                    GitOpsTab::WorkingTree => {
                        Frame::new()
                            .fill(palette.elevated_bg)
                            .stroke(Stroke::new(1.0_f32, palette.border))
                            .corner_radius(CornerRadius::same(8))
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                section_kicker(ui, "QUICK COMMIT & STASH", palette);
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.commit_message)
                                            .hint_text("Commit message...")
                                            .desired_width((ui.available_width() - 165.0).max(160.0)),
                                    );
                                    if ui
                                        .add_enabled(
                                            enabled && !state.commit_message.trim().is_empty(),
                                            egui::Button::new("Stage All & Commit"),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        let msg = std::mem::take(&mut state.commit_message);
                                        action = Some(GitOpsAction::StageAllAndCommit(msg));
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut state.stash_message)
                                            .hint_text("Optional stash note...")
                                            .desired_width((ui.available_width() - 190.0).max(140.0)),
                                    );
                                    if ui
                                        .add_enabled(enabled, egui::Button::new("Stash All"))
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        let msg = std::mem::take(&mut state.stash_message);
                                        action = Some(GitOpsAction::StashPush(msg));
                                    }
                                    if ui
                                        .add_enabled(enabled, egui::Button::new("Pop Stash"))
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        action = Some(GitOpsAction::StashPop);
                                    }
                                });
                            });

                        ui.add_space(8.0);
                        section_kicker(
                            ui,
                            &format!("WORKING TREE CHANGES ({})", state.changes.len()),
                            palette,
                        );
                        ui.add_space(4.0);
                        if state.changes.is_empty() {
                            ui.label(
                                RichText::new("Working tree is clean — ready to switch branches or pull PRs.")
                                    .small()
                                    .color(palette.success),
                            );
                        } else {
                            for (code, path) in state.changes.iter().take(120) {
                                let col = if code.contains('?') || code.contains('A') {
                                    palette.success
                                } else if code.contains('D') {
                                    palette.error
                                } else {
                                    palette.warning
                                };
                                ui.horizontal(|ui| {
                                    badge_pill(ui, code, col, palette.panel_bg, Some(col));
                                    ui.label(
                                        RichText::new(path)
                                            .font(FontId::new(11.5, FontFamily::Monospace))
                                            .color(palette.text_primary),
                                    );
                                });
                            }
                        }
                    }
                });

            // Last Git Command Output banner
            if let Some((ok, msg)) = &state.last_output {
                ui.add_space(6.0);
                ui.separator();
                let col = if *ok { palette.success } else { palette.error };
                Frame::new()
                    .fill(palette.panel_bg)
                    .stroke(Stroke::new(1.0_f32, col))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        egui::ScrollArea::vertical().max_height(64.0).show(ui, |ui| {
                            ui.label(
                                RichText::new(msg)
                                    .font(FontId::new(11.0, FontFamily::Monospace))
                                    .color(if *ok { Color32::from_rgb(134, 239, 172) } else { col }),
                            );
                        });
                    });
            }
        });

    state.open = is_open;
    action
}
