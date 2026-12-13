use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use egui::{Align, Color32, CornerRadius, FontFamily, FontId, Frame, Key, Layout, RichText, Stroke, Ui};

use crate::cargo_diag::{CargoDiagnostic, DiagLevel};
use crate::config::AppSettings;
use crate::git::BlameLine;
use crate::graph::ProjectGraph;
use crate::theme::ThemePalette;
use crate::ui::syntax::highlight_rust_code;

#[derive(Debug, Clone)]
pub struct EditorTab {
    pub path: PathBuf,
    pub rel_path: String,
    pub content: String,
    pub saved_content: String,
    pub cursor_line: usize,
    pub external_change_detected: bool,
    pub blame: HashMap<usize, BlameLine>,
}

impl EditorTab {
    pub fn is_dirty(&self) -> bool {
        self.content != self.saved_content
    }

    pub fn title(&self) -> String {
        let name = self
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file.rs");
        if self.is_dirty() {
            format!("{name} •")
        } else {
            name.to_owned()
        }
    }

    pub fn save_atomic(&mut self) -> std::io::Result<()> {
        let tmp = self.path.with_extension("rs.rgtmp");
        fs::write(&tmp, &self.content)?;
        fs::rename(&tmp, &self.path)?;
        self.saved_content = self.content.clone();
        self.external_change_detected = false;
        Ok(())
    }

    pub fn reload_from_disk(&mut self) -> std::io::Result<()> {
        let text = fs::read_to_string(&self.path)?;
        self.content = text.clone();
        self.saved_content = text;
        self.external_change_detected = false;
        Ok(())
    }

    pub fn revert_unsaved(&mut self) {
        self.content = self.saved_content.clone();
    }
}

#[derive(Debug, Clone, Default)]
pub struct EditorUiState {
    pub read_only: bool,
    pub find_open: bool,
    pub replace_open: bool,
    pub find_query: String,
    pub replace_query: String,
    pub case_sensitive: bool,
    pub current_match_idx: usize,
    pub goto_open: bool,
    pub goto_input: String,
    pub scroll_to_line: Option<usize>,
}

pub enum EditorAction {
    Saved(PathBuf),
    OpenInIde { ide_id: String, path: PathBuf, line: usize },
    ViewGitHistory(String),
    FormatRequested(PathBuf),
    CopyText(String),
    FontSizeChanged,
    ShowToast(String),
}

pub fn format_file_with_rustfmt(path: &Path) -> Result<String, String> {
    let output = Command::new("rustfmt")
        .arg(path)
        .output()
        .map_err(|e| format!("Failed to run rustfmt: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    fs::read_to_string(path).map_err(|e| format!("Failed to read formatted file: {e}"))
}

fn find_match_lines(content: &str, query: &str, case_sensitive: bool) -> Vec<usize> {
    if query.is_empty() {
        return Vec::new();
    }
    let needle = if case_sensitive {
        query.to_owned()
    } else {
        query.to_lowercase()
    };
    content
        .lines()
        .enumerate()
        .filter_map(|(idx, line)| {
            let matched = if case_sensitive {
                line.contains(&needle)
            } else {
                line.to_lowercase().contains(&needle)
            };
            if matched { Some(idx + 1) } else { None }
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn show_code_editor(
    ui: &mut Ui,
    tabs: &mut Vec<EditorTab>,
    active_idx: &mut usize,
    show_split_outline: &mut bool,
    ui_state: &mut EditorUiState,
    graph: Option<&ProjectGraph>,
    diagnostics: &[CargoDiagnostic],
    settings: &mut AppSettings,
    palette: &ThemePalette,
) -> Option<EditorAction> {
    let mut action = None;

    if tabs.is_empty() {
        ui.centered_and_justified(|ui| {
            ui.label(
                RichText::new("Select any file from the Project Explorer or Graph to view and edit it here.")
                    .size(14.5)
                    .color(palette.text_muted),
            );
        });
        return None;
    }

    if *active_idx >= tabs.len() {
        *active_idx = tabs.len() - 1;
    }

    // Editor keyboard shortcuts (Ctrl+F Find, Ctrl+H Replace, Ctrl+G Go-to-Line, Esc close)
    if ui.input(|i| i.modifiers.command && i.key_pressed(Key::F)) {
        ui_state.find_open = true;
        ui_state.goto_open = false;
    }
    if ui.input(|i| i.modifiers.command && i.key_pressed(Key::H)) {
        ui_state.find_open = true;
        ui_state.replace_open = true;
        ui_state.goto_open = false;
    }
    if ui.input(|i| i.modifiers.command && i.key_pressed(Key::G)) {
        ui_state.goto_open = !ui_state.goto_open;
    }
    if ui.input(|i| i.key_pressed(Key::Escape)) {
        ui_state.find_open = false;
        ui_state.replace_open = false;
        ui_state.goto_open = false;
    }

    // Ctrl + Mouse Scroll zooms code font smoothly
    let ctrl_held = ui.input(|i| i.modifiers.command || i.modifiers.ctrl);
    if ctrl_held {
        let scroll_y = ui.input(|i| i.raw_scroll_delta.y);
        if scroll_y.abs() > 0.1 {
            let step = if scroll_y > 0.0 { 1.0 } else { -1.0 };
            let next = (settings.code_font_size + step).clamp(8.0, 32.0);
            if (next - settings.code_font_size).abs() > f32::EPSILON {
                settings.code_font_size = next;
                action = Some(EditorAction::FontSizeChanged);
            }
        }
    }

    // Tab strip
    let mut close_idx = None;
    Frame::new()
        .fill(palette.panel_bg)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, tab) in tabs.iter().enumerate() {
                    let selected = i == *active_idx;
                    let fill = if selected {
                        palette.accent_soft
                    } else {
                        palette.elevated_bg
                    };
                    let stroke = if selected {
                        Stroke::new(1.0_f32, palette.accent)
                    } else {
                        Stroke::new(1.0_f32, palette.border)
                    };
                    Frame::new()
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(tab.title())
                                                .font(FontId::new(12.5, FontFamily::Monospace))
                                                .color(if selected {
                                                    palette.text_primary
                                                } else {
                                                    palette.text_secondary
                                                }),
                                        )
                                        .sense(egui::Sense::click()),
                                    )
                                    .clicked()
                                {
                                    *active_idx = i;
                                }
                                if ui.small_button("×").clicked() {
                                    close_idx = Some(i);
                                }
                            });
                        });
                }
            });
        });

    if let Some(idx) = close_idx {
        tabs.remove(idx);
        if tabs.is_empty() {
            return None;
        }
        *active_idx = (*active_idx).min(tabs.len() - 1);
    }

    let tab = &mut tabs[*active_idx];
    let save_shortcut = ui.input(|i| i.modifiers.command && i.key_pressed(Key::S));

    // Action bar
    Frame::new()
        .fill(palette.elevated_bg)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Label::new(
                            RichText::new(tab.rel_path.replace('/', "  >  "))
                                .font(FontId::new(12.5, FontFamily::Monospace))
                                .color(palette.text_secondary),
                        )
                        .sense(egui::Sense::click()),
                    )
                    .on_hover_text("Click to copy relative file path")
                    .clicked()
                {
                    action = Some(EditorAction::CopyText(tab.rel_path.clone()));
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.toggle_value(show_split_outline, "Outline");
                    ui.toggle_value(&mut settings.show_inline_blame, "Blame");
                    ui.toggle_value(&mut ui_state.find_open, "Find");
                    let ro_label = if ui_state.read_only { "Read-Only" } else { "Edit" };
                    ui.toggle_value(&mut ui_state.read_only, ro_label);

                    if ui.button("Git History").clicked() {
                        action = Some(EditorAction::ViewGitHistory(tab.rel_path.clone()));
                    }

                    ui.menu_button("Open With ▼", |ui| {
                        for ide in &settings.external_ides {
                            if ui.button(&ide.name).clicked() {
                                action = Some(EditorAction::OpenInIde {
                                    ide_id: ide.id.clone(),
                                    path: tab.path.clone(),
                                    line: tab.cursor_line.max(1),
                                });
                                ui.close_menu();
                            }
                        }
                    });

                    if !ui_state.read_only && ui.button("Format").clicked() {
                        if let Err(e) = tab.save_atomic() {
                            action = Some(EditorAction::ShowToast(format!("Save failed: {e}")));
                        } else {
                            action = Some(EditorAction::FormatRequested(tab.path.clone()));
                        }
                    }

                    if tab.is_dirty() && ui.button("Revert").on_hover_text("Discard unsaved changes").clicked() {
                        tab.revert_unsaved();
                        action = Some(EditorAction::ShowToast("Reverted unsaved changes".to_owned()));
                    }

                    let save_label = if tab.is_dirty() {
                        RichText::new("Save (Ctrl+S)").strong().color(Color32::WHITE)
                    } else {
                        RichText::new("Saved").strong().color(palette.success)
                    };
                    let save_btn = if tab.is_dirty() {
                        egui::Button::new(save_label).fill(palette.accent)
                    } else {
                        egui::Button::new(save_label)
                    };
                    if ui.add(save_btn).clicked() || (save_shortcut && !ui_state.read_only) {
                        match tab.save_atomic() {
                            Ok(()) => {
                                action = Some(EditorAction::Saved(tab.path.clone()));
                            }
                            Err(e) => {
                                action = Some(EditorAction::ShowToast(format!("Save failed: {e}")));
                            }
                        }
                    }
                });
            });
        });

    // Find & Replace Bar (Ctrl+F / Ctrl+H)
    if ui_state.find_open {
        let matches = find_match_lines(&tab.content, &ui_state.find_query, ui_state.case_sensitive);
        if !matches.is_empty() {
            ui_state.current_match_idx = ui_state.current_match_idx.min(matches.len() - 1);
        } else {
            ui_state.current_match_idx = 0;
        }

        Frame::new()
            .fill(palette.panel_bg)
            .stroke(Stroke::new(1.0_f32, palette.border))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Find:").strong());
                    let find_resp = ui.add(
                        egui::TextEdit::singleline(&mut ui_state.find_query)
                            .hint_text("Search in file...")
                            .desired_width(210.0),
                    );
                    if find_resp.changed() && !matches.is_empty() {
                        ui_state.current_match_idx = 0;
                        ui_state.scroll_to_line = Some(matches[0]);
                    }
                    ui.toggle_value(&mut ui_state.case_sensitive, "Aa")
                        .on_hover_text("Case sensitive");

                    let count_txt = if ui_state.find_query.is_empty() {
                        String::new()
                    } else if matches.is_empty() {
                        "0 matches".to_owned()
                    } else {
                        format!(
                            "{} / {} (Ln {})",
                            ui_state.current_match_idx + 1,
                            matches.len(),
                            matches[ui_state.current_match_idx]
                        )
                    };
                    if !count_txt.is_empty() {
                        ui.label(RichText::new(count_txt).small().color(palette.text_secondary));
                    }

                    if !matches.is_empty() {
                        if ui.small_button("Prev").clicked() {
                            ui_state.current_match_idx =
                                (ui_state.current_match_idx + matches.len() - 1) % matches.len();
                            let ln = matches[ui_state.current_match_idx];
                            tab.cursor_line = ln;
                            ui_state.scroll_to_line = Some(ln);
                        }
                        if ui.small_button("Next").clicked()
                            || (find_resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        {
                            ui_state.current_match_idx =
                                (ui_state.current_match_idx + 1) % matches.len();
                            let ln = matches[ui_state.current_match_idx];
                            tab.cursor_line = ln;
                            ui_state.scroll_to_line = Some(ln);
                        }
                    }

                    ui.toggle_value(&mut ui_state.replace_open, "Replace");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").clicked() {
                            ui_state.find_open = false;
                            ui_state.replace_open = false;
                        }
                    });
                });

                if ui_state.replace_open && !ui_state.read_only {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Replace:").strong());
                        ui.add(
                            egui::TextEdit::singleline(&mut ui_state.replace_query)
                                .hint_text("Replacement text...")
                                .desired_width(210.0),
                        );
                        if !ui_state.find_query.is_empty()
                            && ui.small_button("Replace All").clicked()
                        {
                            let replaced = tab
                                .content
                                .replace(&ui_state.find_query, &ui_state.replace_query);
                            if replaced != tab.content {
                                tab.content = replaced;
                                action = Some(EditorAction::ShowToast(format!(
                                    "Replaced occurrences of `{}`",
                                    ui_state.find_query
                                )));
                            }
                        }
                    });
                }
            });
    }

    // Go-to-Line Bar (Ctrl+G)
    if ui_state.goto_open {
        Frame::new()
            .fill(palette.panel_bg)
            .stroke(Stroke::new(1.0_f32, palette.border))
            .inner_margin(egui::Margin::symmetric(12, 5))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Go to Line (Ctrl+G):").strong());
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut ui_state.goto_input)
                            .hint_text("Line number...")
                            .desired_width(100.0),
                    );
                    let trigger = ui.small_button("Jump").clicked()
                        || (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)));
                    if trigger
                        && let Ok(ln) = ui_state.goto_input.trim().parse::<usize>()
                    {
                        let max_ln = tab.content.lines().count().max(1);
                        let clamped = ln.clamp(1, max_ln);
                        tab.cursor_line = clamped;
                        ui_state.scroll_to_line = Some(clamped);
                        ui_state.goto_open = false;
                    }
                    if ui.small_button("×").clicked() {
                        ui_state.goto_open = false;
                    }
                });
            });
    }

    // External change banner
    if tab.external_change_detected {
        Frame::new()
            .fill(palette.warning_soft)
            .stroke(Stroke::new(1.0_f32, palette.warning))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("This file was modified externally on disk.")
                            .strong()
                            .color(palette.warning),
                    );
                    if ui.button("Reload from Disk").clicked() {
                        let _ = tab.reload_from_disk();
                    }
                    if ui.button("Keep My Changes").clicked() {
                        tab.external_change_detected = false;
                    }
                });
            });
    }

    // Inline Cargo Diagnostics summary for this file
    let file_diags: Vec<&CargoDiagnostic> = diagnostics
        .iter()
        .filter(|d| d.file_rel.as_deref() == Some(tab.rel_path.as_str()))
        .collect();
    if !file_diags.is_empty() {
        Frame::new()
            .fill(palette.error_soft)
            .stroke(Stroke::new(1.0_f32, palette.error))
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                for d in file_diags.iter().take(3) {
                    let col = if d.level == DiagLevel::Error {
                        palette.error
                    } else {
                        palette.warning
                    };
                    let code = d.code.as_deref().unwrap_or("diag");
                    let ln = d.line.unwrap_or(1);
                    if ui
                        .add(
                            egui::Label::new(
                                RichText::new(format!("Ln {ln} [{code}]: {}", d.message))
                                    .font(FontId::new(12.0, FontFamily::Monospace))
                                    .color(col),
                            )
                            .sense(egui::Sense::click()),
                        )
                        .clicked()
                    {
                        tab.cursor_line = ln;
                        ui_state.scroll_to_line = Some(ln);
                    }
                }
            });
    }

    // Main split body: Editor on left + Optional Live Mini-Graph & Symbol Outline on right
    let split_w = if *show_split_outline { 300.0 } else { 0.0 };
    let editor_w = (ui.available_width() - split_w - 14.0).max(260.0);
    let body_h = (ui.available_height() - 32.0).max(160.0);

    ui.horizontal_top(|ui| {
        // Editor pane
        ui.allocate_ui_with_layout(
            egui::vec2(editor_w, body_h),
            Layout::top_down(Align::Min),
            |ui| {
                let mut scroll = egui::ScrollArea::both()
                    .id_salt(("code_scroll", &tab.rel_path))
                    .enable_scrolling(!ctrl_held);
                if let Some(target_ln) = ui_state.scroll_to_line.take() {
                    let row_h = settings.code_font_size * settings.code_line_height;
                    let target_y = ((target_ln.saturating_sub(4)) as f32 * row_h).max(0.0);
                    scroll = scroll.vertical_scroll_offset(target_y);
                }

                scroll.show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        // Tinted line number gutter with hairline separator
                        if settings.show_line_numbers {
                            let line_count = tab.content.lines().count().max(1);
                            let mut nums = String::new();
                            for n in 1..=line_count {
                                nums.push_str(&format!("{n:>4} \n"));
                            }
                            Frame::new()
                                .fill(palette.panel_bg)
                                .inner_margin(egui::Margin::symmetric(4, 0))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(nums)
                                                .font(FontId::new(
                                                    settings.code_font_size,
                                                    FontFamily::Monospace,
                                                ))
                                                .color(palette.text_muted),
                                        )
                                        .selectable(false),
                                    );
                                });
                            ui.separator();
                        }

                        // Syntax-highlighted TextEdit (respects Read-Only toggle)
                        let code_size = settings.code_font_size;
                        let pal = *palette;
                        let mut layouter = move |ui: &Ui, text: &str, wrap_width: f32| {
                            let mut job = highlight_rust_code(text, &pal, code_size);
                            if wrap_width.is_finite() {
                                job.wrap.max_width = wrap_width;
                            }
                            ui.fonts(|f| f.layout_job(job))
                        };

                        let edit_w = if settings.show_inline_blame && !tab.blame.is_empty() {
                            (editor_w - 280.0).max(260.0)
                        } else {
                            (editor_w - 64.0).max(260.0)
                        };

                        let mut edit = egui::TextEdit::multiline(&mut tab.content)
                            .code_editor()
                            .interactive(!ui_state.read_only)
                            .desired_width(edit_w)
                            .desired_rows(32)
                            .frame(false)
                            .layouter(&mut layouter);
                        if !settings.word_wrap {
                            edit = edit.desired_width(f32::INFINITY);
                        }
                        ui.add(edit);

                        // Optional inline Git Blame column
                        if settings.show_inline_blame && !tab.blame.is_empty() {
                            let line_count = tab.content.lines().count().max(1);
                            let mut blame_text = String::new();
                            for n in 1..=line_count {
                                if let Some(b) = tab.blame.get(&n) {
                                    blame_text.push_str(&format!(
                                        "{} • {} • {}\n",
                                        b.author, b.relative_time, b.summary
                                    ));
                                } else {
                                    blame_text.push('\n');
                                }
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(blame_text)
                                        .font(FontId::new(
                                            (settings.code_font_size - 1.5).max(9.5),
                                            FontFamily::Monospace,
                                        ))
                                        .color(palette.text_muted),
                                )
                                .selectable(false),
                            );
                        }
                    });
                });
            },
        );

        // Right split outline & live mini-graph
        if *show_split_outline {
            ui.separator();
            ui.allocate_ui_with_layout(
                egui::vec2(split_w - 14.0, body_h),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_max_width(split_w - 16.0);
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.label(
                            RichText::new("FILE SYMBOLS & CONNECTIONS")
                                .size(11.0)
                                .strong()
                                .color(palette.text_muted),
                        );
                        ui.add_space(6.0);
                        if let Some(g) = graph {
                            if let Some(node) = g.node_by_rel(&tab.rel_path) {
                                let inc = g.incoming_edges(node.id);
                                let out = g.outgoing_edges(node.id);

                                draw_file_mini_graph(ui, g, node.id, palette);
                                ui.add_space(8.0);

                                Frame::new()
                                    .fill(palette.card_bg)
                                    .stroke(Stroke::new(1.0_f32, palette.border))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(10.0)
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width());
                                        ui.label(
                                            RichText::new(format!(
                                                "{} LOC • Complexity {} • {} unsafe",
                                                node.loc, node.complexity, node.unsafe_count
                                            ))
                                            .small()
                                            .color(palette.text_secondary),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "Incoming: {}  •  Outgoing: {}",
                                                inc.len(),
                                                out.len()
                                            ))
                                            .small()
                                            .color(palette.crate_color),
                                        );
                                    });

                                ui.add_space(10.0);
                                ui.label(RichText::new("Symbols (click to jump)").strong());
                                ui.add_space(4.0);
                                for sym in &node.symbols {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(sym.kind.badge())
                                                .font(FontId::new(10.5, FontFamily::Monospace))
                                                .color(palette.accent),
                                        );
                                        let btn = ui.add(
                                            egui::Label::new(
                                                RichText::new(&sym.name)
                                                    .font(FontId::new(12.0, FontFamily::Monospace))
                                                    .color(palette.text_primary),
                                            )
                                            .truncate()
                                            .sense(egui::Sense::click()),
                                        );
                                        if btn.clicked() {
                                            tab.cursor_line = sym.line;
                                            ui_state.scroll_to_line = Some(sym.line);
                                        }
                                        if btn.double_clicked()
                                            && let Some(ide) = settings.default_ide()
                                        {
                                            action = Some(EditorAction::OpenInIde {
                                                ide_id: ide.id.clone(),
                                                path: tab.path.clone(),
                                                line: sym.line,
                                            });
                                        }
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(
                                                RichText::new(format!(":{}", sym.line))
                                                    .font(FontId::new(11.0, FontFamily::Monospace))
                                                    .color(palette.text_muted),
                                            );
                                        });
                                    });
                                }
                            } else {
                                ui.label(
                                    RichText::new("No parsed symbol data for this file.")
                                        .color(palette.text_muted),
                                );
                            }
                        }
                    });
                },
            );
        }
    });

    // Enhanced Status Bar with Code Zoom Controls, Go-to-Line trigger, and Wrap toggle
    Frame::new()
        .fill(palette.panel_bg)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .inner_margin(egui::Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("UTF-8  |  Rust").small().color(palette.text_muted));
                if ui
                    .small_button(format!(
                        "Ln {} / {}",
                        tab.cursor_line.max(1),
                        tab.content.lines().count().max(1)
                    ))
                    .on_hover_text("Go to line (Ctrl+G)")
                    .clicked()
                {
                    ui_state.goto_open = !ui_state.goto_open;
                }
                ui.label(
                    RichText::new(if tab.is_dirty() {
                        "Unsaved changes"
                    } else {
                        "Saved"
                    })
                    .small()
                    .color(if tab.is_dirty() {
                        palette.accent
                    } else {
                        palette.success
                    }),
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Code Font Zoom Controls (Ctrl+Scroll also works!)
                    if ui.small_button(" + ").on_hover_text("Zoom in code (Ctrl+Scroll)").clicked() {
                        settings.code_font_size = (settings.code_font_size + 1.0).clamp(8.0, 32.0);
                        action = Some(EditorAction::FontSizeChanged);
                    }
                    if ui
                        .small_button(format!("{:.0}pt", settings.code_font_size))
                        .on_hover_text("Click to reset code font size to 13.5pt")
                        .clicked()
                    {
                        settings.code_font_size = 13.5;
                        action = Some(EditorAction::FontSizeChanged);
                    }
                    if ui.small_button(" - ").on_hover_text("Zoom out code (Ctrl+Scroll)").clicked() {
                        settings.code_font_size = (settings.code_font_size - 1.0).clamp(8.0, 32.0);
                        action = Some(EditorAction::FontSizeChanged);
                    }
                    ui.label(RichText::new("Code Zoom:").small().color(palette.text_muted));
                    ui.separator();
                    ui.toggle_value(&mut settings.word_wrap, "Wrap");
                });
            });
        });

    action
}

fn draw_file_mini_graph(ui: &mut Ui, graph: &ProjectGraph, center_id: usize, palette: &ThemePalette) {
    let avail_w = ui.available_width().max(220.0);
    let height = 152.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(avail_w, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(8), palette.canvas_bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, palette.border),
        egui::StrokeKind::Inside,
    );

    let Some(center_node) = graph.node_by_id(center_id) else {
        return;
    };

    let mut callers: Vec<usize> = graph
        .incoming_edges(center_id)
        .into_iter()
        .map(|e| e.from)
        .collect();
    callers.sort_unstable();
    callers.dedup();
    callers.truncate(4);

    let mut callees: Vec<usize> = graph
        .outgoing_edges(center_id)
        .into_iter()
        .map(|e| e.to)
        .collect();
    callees.sort_unstable();
    callees.dedup();
    callees.truncate(4);

    let box_w = ((avail_w - 36.0) / 3.0).clamp(62.0, 92.0);
    let box_h = 26.0;
    let center_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(box_w + 8.0, 32.0));
    let font = FontId::new(10.0, FontFamily::Monospace);

    let left_x = rect.min.x + 8.0;
    let caller_step = height / (callers.len().max(1) as f32 + 1.0);
    for (idx, cid) in callers.iter().enumerate() {
        let Some(cn) = graph.node_by_id(*cid) else {
            continue;
        };
        let cy = rect.min.y + caller_step * (idx as f32 + 1.0);
        let r = egui::Rect::from_min_size(
            egui::pos2(left_x, cy - box_h * 0.5),
            egui::vec2(box_w, box_h),
        );
        painter.line_segment(
            [
                egui::pos2(r.max.x, r.center().y),
                egui::pos2(center_rect.min.x, center_rect.center().y),
            ],
            Stroke::new(1.4_f32, palette.crate_color),
        );
        painter.rect_filled(r, CornerRadius::same(5), palette.card_bg);
        painter.rect_stroke(
            r,
            CornerRadius::same(5),
            Stroke::new(1.0_f32, palette.crate_color),
            egui::StrokeKind::Inside,
        );
        let short = cn.rel_path.rsplit('/').next().unwrap_or(&cn.rel_path);
        painter.with_clip_rect(r).text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            short,
            font.clone(),
            palette.text_secondary,
        );
    }

    let right_x = rect.max.x - box_w - 8.0;
    let callee_step = height / (callees.len().max(1) as f32 + 1.0);
    for (idx, tid) in callees.iter().enumerate() {
        let Some(tn) = graph.node_by_id(*tid) else {
            continue;
        };
        let cy = rect.min.y + callee_step * (idx as f32 + 1.0);
        let r = egui::Rect::from_min_size(
            egui::pos2(right_x, cy - box_h * 0.5),
            egui::vec2(box_w, box_h),
        );
        painter.line_segment(
            [
                egui::pos2(center_rect.max.x, center_rect.center().y),
                egui::pos2(r.min.x, r.center().y),
            ],
            Stroke::new(1.4_f32, palette.fn_color),
        );
        painter.rect_filled(r, CornerRadius::same(5), palette.card_bg);
        painter.rect_stroke(
            r,
            CornerRadius::same(5),
            Stroke::new(1.0_f32, palette.fn_color),
            egui::StrokeKind::Inside,
        );
        let short = tn.rel_path.rsplit('/').next().unwrap_or(&tn.rel_path);
        painter.with_clip_rect(r).text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            short,
            font.clone(),
            palette.text_secondary,
        );
    }

    painter.rect_filled(center_rect, CornerRadius::same(6), palette.card_header_bg);
    painter.rect_stroke(
        center_rect,
        CornerRadius::same(6),
        Stroke::new(1.8_f32, palette.accent),
        egui::StrokeKind::Inside,
    );
    let short_center = center_node
        .rel_path
        .rsplit('/')
        .next()
        .unwrap_or(&center_node.rel_path);
    painter.with_clip_rect(center_rect).text(
        center_rect.center(),
        egui::Align2::CENTER_CENTER,
        short_center,
        FontId::new(10.5, FontFamily::Monospace),
        palette.text_primary,
    );
}
