use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use egui::{Align, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, RichText, Stroke, Ui};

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
}

pub enum EditorAction {
    Saved(PathBuf),
    OpenInIde { ide_id: String, path: PathBuf, line: usize },
    ViewGitHistory(String),
    FormatRequested(PathBuf),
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

#[allow(clippy::too_many_arguments)]
pub fn show_code_editor(
    ui: &mut Ui,
    tabs: &mut Vec<EditorTab>,
    active_idx: &mut usize,
    show_split_outline: &mut bool,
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
                                                .monospace()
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

    // Ctrl+S save shortcut
    let save_shortcut = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));

    // Action bar
    Frame::new()
        .fill(palette.elevated_bg)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tab.rel_path.replace('/', "  >  "))
                        .monospace()
                        .color(palette.text_secondary),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.toggle_value(show_split_outline, "Split Outline");
                    ui.toggle_value(&mut settings.show_inline_blame, "Blame");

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

                    if ui.button("Format").clicked() {
                        if let Err(e) = tab.save_atomic() {
                            action = Some(EditorAction::ShowToast(format!("Save failed: {e}")));
                        } else {
                            action = Some(EditorAction::FormatRequested(tab.path.clone()));
                        }
                    }

                    let save_label = if tab.is_dirty() {
                        RichText::new("Save (Ctrl+S)").strong().color(Color32::WHITE)
                    } else {
                        RichText::new("Saved ✓").color(palette.success)
                    };
                    let save_btn = if tab.is_dirty() {
                        egui::Button::new(save_label).fill(palette.accent)
                    } else {
                        egui::Button::new(save_label)
                    };
                    if ui.add(save_btn).clicked() || save_shortcut {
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
                    ui.label(
                        RichText::new(format!("Ln {ln} [{code}]: {}", d.message))
                            .monospace()
                            .size(12.0)
                            .color(col),
                    );
                }
            });
    }

    // Main split body: Editor on left + Optional Live Symbol Outline on right
    let split_w = if *show_split_outline { 280.0 } else { 0.0 };
    let editor_w = (ui.available_width() - split_w - 8.0).max(260.0);
    let body_h = (ui.available_height() - 28.0).max(160.0);

    ui.horizontal_top(|ui| {
        // Editor pane
        ui.allocate_ui(egui::vec2(editor_w, body_h), |ui| {
            egui::ScrollArea::both()
                .id_salt(("code_scroll", &tab.rel_path))
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        // Line number gutter
                        if settings.show_line_numbers {
                            let line_count = tab.content.lines().count().max(1);
                            let mut nums = String::new();
                            for n in 1..=line_count {
                                nums.push_str(&format!("{n:>4}\n"));
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(nums)
                                        .font(FontId::new(settings.code_font_size, FontFamily::Monospace))
                                        .color(palette.text_muted),
                                )
                                .selectable(false),
                            );
                        }

                        // Syntax-highlighted TextEdit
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
        });

        // Right split outline & mini connections
        if *show_split_outline {
            ui.separator();
            ui.allocate_ui(egui::vec2(split_w - 8.0, body_h), |ui| {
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
                            ui.label(RichText::new("Symbols").strong());
                            ui.add_space(4.0);
                            for sym in &node.symbols {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(sym.kind.badge())
                                            .monospace()
                                            .size(10.5)
                                            .color(palette.accent),
                                    );
                                    let btn = ui.add(
                                        egui::Label::new(
                                            RichText::new(&sym.name)
                                                .monospace()
                                                .size(12.0)
                                                .color(palette.text_primary),
                                        )
                                        .sense(egui::Sense::click()),
                                    );
                                    if btn.clicked() {
                                        tab.cursor_line = sym.line;
                                        if let Some(ide) = settings.default_ide() {
                                            action = Some(EditorAction::OpenInIde {
                                                ide_id: ide.id.clone(),
                                                path: tab.path.clone(),
                                                line: sym.line,
                                            });
                                        }
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!(":{}", sym.line))
                                                .monospace()
                                                .small()
                                                .color(palette.text_muted),
                                        );
                                    });
                                });
                            }
                        } else {
                            ui.label(RichText::new("No parsed symbol data for this file.").color(palette.text_muted));
                        }
                    }
                });
            });
        }
    });

    // Status bar
    Frame::new()
        .fill(palette.panel_bg)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .inner_margin(egui::Margin::symmetric(12, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("UTF-8  |  Rust").small().color(palette.text_muted));
                ui.label(
                    RichText::new(format!(
                        "|  {} lines  |  {}",
                        tab.content.lines().count(),
                        if tab.is_dirty() { "Unsaved changes" } else { "Saved" }
                    ))
                    .small()
                    .color(if tab.is_dirty() {
                        palette.accent
                    } else {
                        palette.success
                    }),
                );
            });
        });

    action
}
