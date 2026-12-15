use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use egui::{Align, Color32, CornerRadius, FontFamily, FontId, Frame, Key, Layout, RichText, Stroke, Ui};

use crate::cargo_diag::{CargoDiagnostic, DiagLevel};
use crate::config::AppSettings;
use crate::git::BlameLine;
use crate::graph::ProjectGraph;
use crate::parser::{ParsedSymbol, SymbolKind};
use crate::theme::ThemePalette;
use crate::ui::components::{code_zoom_controls, empty_state};
use crate::ui::syntax::highlight_rust_code_with_highlight;

pub fn normalize_line_endings(raw: &str) -> (String, bool) {
    let uses_crlf = raw.contains("\r\n");
    if uses_crlf {
        (raw.replace("\r\n", "\n"), true)
    } else {
        (raw.to_owned(), false)
    }
}

#[derive(Debug, Clone)]
pub struct EditorTab {
    pub path: PathBuf,
    pub rel_path: String,
    pub content: String,
    pub saved_content: String,
    pub uses_crlf: bool,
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
        let mut tmp_name = self
            .path
            .file_name()
            .unwrap_or_default()
            .to_os_string();
        tmp_name.push(".rgtmp");
        let tmp = self.path.with_file_name(tmp_name);
        let to_write = if self.uses_crlf {
            self.content.replace('\n', "\r\n")
        } else {
            self.content.clone()
        };
        fs::write(&tmp, &to_write)?;
        if let Err(err) = fs::rename(&tmp, &self.path) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        self.saved_content = self.content.clone();
        self.external_change_detected = false;
        Ok(())
    }

    pub fn reload_from_disk(&mut self) -> std::io::Result<()> {
        let raw = fs::read_to_string(&self.path)?;
        let (text, uses_crlf) = normalize_line_endings(&raw);
        self.uses_crlf = uses_crlf;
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
    pub highlighted_line: Option<usize>,
    pub highlighted_symbol: Option<String>,
    pub cached_galley: Option<(u64, Arc<egui::Galley>)>,
    pub cached_gutter: Option<(u64, egui::text::LayoutJob, Vec<usize>)>,
}

pub enum EditorAction {
    Saved(PathBuf),
    OpenFile { path: PathBuf, line: usize },
    OpenInIde { ide_id: String, path: PathBuf, line: usize },
    ViewGitHistory(String),
    FormatRequested(PathBuf),
    CopyText(String),
    FontSizeChanged,
    ShowToast(String),
}

pub fn format_file_with_rustfmt(path: &Path) -> Result<String, String> {
    let mut cmd = Command::new("rustfmt");
    cmd.arg(path);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("Failed to run rustfmt: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    fs::read_to_string(path).map_err(|e| format!("Failed to read formatted file: {e}"))
}

fn line_matches_symbol_decl(line: &str, sym: &ParsedSymbol) -> bool {
    let trimmed = line.trim();
    if trimmed.starts_with("//") {
        return false;
    }
    let short_name = sym.name.rsplit("::").next().unwrap_or(&sym.name);
    let kw = match sym.kind {
        SymbolKind::Function => "fn ",
        SymbolKind::Struct => "struct ",
        SymbolKind::Enum => "enum ",
        SymbolKind::Trait => "trait ",
        SymbolKind::Impl => "impl",
        SymbolKind::Const => "const ",
        SymbolKind::Static => "static ",
        SymbolKind::TypeAlias => "type ",
        SymbolKind::Macro => "macro_rules!",
    };
    if sym.kind == SymbolKind::Impl {
        return trimmed.contains("impl") && trimmed.contains(short_name);
    }
    if let Some(pos) = trimmed.find(kw) {
        let after = &trimmed[pos + kw.len()..].trim_start();
        if let Some(rest) = after.strip_prefix(short_name) {
            let next_ok = rest
                .chars()
                .next()
                .map(|c| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(true);
            return next_ok;
        }
    }
    false
}

/// Resolves the exact 1-based line of `sym` inside the live editor buffer `content`,
/// preferring the nearest matching declaration to `sym.line` so edits or attributes never cause drift.
fn resolve_live_symbol_line(content: &str, sym: &ParsedSymbol) -> usize {
    let lines: Vec<&str> = content.split('\n').collect();
    let max_ln = lines.len().max(1);
    let hint = sym.line.clamp(1, max_ln);

    if let Some(line) = lines.get(hint - 1)
        && line_matches_symbol_decl(line, sym)
    {
        return hint;
    }

    // Find the closest matching declaration to `hint`
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line_matches_symbol_decl(line, sym))
        .min_by_key(|(idx, _)| (idx + 1).abs_diff(hint))
        .map(|(idx, _)| idx + 1)
        .unwrap_or(hint)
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
    pr_changed_files: Option<&HashMap<String, crate::git::FileDiffStats>>,
    diagnostics: &[CargoDiagnostic],
    settings: &mut AppSettings,
    palette: &ThemePalette,
) -> Option<EditorAction> {
    let mut action = None;

    if tabs.is_empty() {
        empty_state(
            ui,
            "No File Open",
            "Click any file in the Project Explorer, Graph Canvas, or press Ctrl+K to open it here.",
            None,
            palette,
        );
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

    // Consistent, properly aligned file tab strip with centered × close button
    let mut close_idx = None;
    Frame::new()
        .fill(palette.panel_bg)
        .stroke(Stroke::new(1.0_f32, palette.border))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (i, tab) in tabs.iter().enumerate() {
                    let selected = i == *active_idx;
                    let fill = if selected {
                        palette.accent_soft
                    } else {
                        palette.elevated_bg
                    };
                    let stroke = if selected {
                        Stroke::new(1.2_f32, palette.accent)
                    } else {
                        Stroke::new(1.0_f32, palette.border)
                    };
                    Frame::new()
                        .fill(fill)
                        .stroke(stroke)
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(10, 4))
                        .show(ui, |ui| {
                            ui.set_height(20.0);
                            ui.horizontal_centered(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let name_resp = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(tab.title())
                                                .font(FontId::new(12.5, FontFamily::Monospace))
                                                .strong()
                                                .color(if selected {
                                                    palette.text_primary
                                                } else {
                                                    palette.text_secondary
                                                }),
                                        )
                                        .selectable(false)
                                        .sense(egui::Sense::click()),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                if name_resp.clicked() {
                                    *active_idx = i;
                                    ui_state.highlighted_line = None;
                                    ui_state.highlighted_symbol = None;
                                }

                                let close_btn = egui::Button::new(
                                    RichText::new("×")
                                        .size(13.5)
                                        .color(palette.text_muted),
                                )
                                .frame(false)
                                .min_size(egui::vec2(16.0, 16.0));
                                if ui
                                    .add(close_btn)
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text("Close tab")
                                    .clicked()
                                {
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

                if let Some(stats) = pr_changed_files.and_then(|m| m.get(&tab.rel_path)) {
                    let lbl = format!("PR +{} / -{}", stats.added, stats.deleted);
                    crate::ui::components::badge_pill(
                        ui,
                        &lbl,
                        crate::theme::contrast_on(palette.pr_changed),
                        palette.pr_changed,
                        None,
                    );
                }
                if let Some(target) = graph
                    .and_then(|g| g.node_by_rel(&tab.rel_path))
                    .and_then(|n| n.symlink_target.as_deref())
                {
                    crate::ui::components::badge_pill(
                        ui,
                        &format!("SYMLINK → {target}"),
                        palette.symlink_color,
                        palette.panel_bg,
                        Some(palette.symlink_color),
                    );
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

                    let is_rust_file = crate::parser::SourceLanguage::from_path(&tab.path)
                        == Some(crate::parser::SourceLanguage::Rust);
                    if !ui_state.read_only
                        && is_rust_file
                        && ui
                            .button("Format")
                            .on_hover_text("Format with rustfmt")
                            .clicked()
                    {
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
                        RichText::new("Save (Ctrl+S)").strong().color(palette.on_accent())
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
                // Exact zoom-proof scroll using egui's actual rendered monospace row height
                let exact_row_h = ui.fonts(|f| {
                    f.row_height(&FontId::new(settings.code_font_size, FontFamily::Monospace))
                });
                let mut scroll = egui::ScrollArea::both()
                    .id_salt(("code_scroll", &tab.rel_path))
                    .enable_scrolling(!ctrl_held);
                if let Some(target_ln) = ui_state.scroll_to_line.take() {
                    let line_y = (target_ln.saturating_sub(1)) as f32 * exact_row_h;
                    let target_y = (line_y - body_h * 0.28).max(0.0);
                    scroll = scroll.vertical_scroll_offset(target_y);
                }

                scroll.show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        let code_size = settings.code_font_size;
                        let pal = *palette;
                        let hl_line = ui_state.highlighted_line;
                        let hl_sym = ui_state.highlighted_symbol.clone();
                        let word_wrap = settings.word_wrap;

                        let edit_w = if settings.show_inline_blame && !tab.blame.is_empty() {
                            (editor_w - 280.0).max(260.0)
                        } else {
                            (editor_w - 72.0).max(260.0)
                        };

                        // Tinted line number gutter — cached across frames so large files & word-wrap
                        // never re-layout every line at 60Hz while staying 1:1 at ALL zoom levels.
                        let gutter_key = {
                            let mut h = DefaultHasher::new();
                            tab.content.hash(&mut h);
                            code_size.to_bits().hash(&mut h);
                            hl_line.hash(&mut h);
                            word_wrap.hash(&mut h);
                            (if word_wrap { edit_w.round() as i32 } else { 0 }).hash(&mut h);
                            palette.is_dark.hash(&mut h);
                            palette.accent.to_array().hash(&mut h);
                            h.finish()
                        };
                        if ui_state
                            .cached_gutter
                            .as_ref()
                            .is_none_or(|(k, _, _)| *k != gutter_key)
                        {
                            let lines: Vec<&str> = tab.content.split('\n').collect();
                            let line_count = lines.len().max(1);
                            let mut gutter_job = egui::text::LayoutJob::default();
                            let mut visual_rows_vec = Vec::with_capacity(line_count);
                            let g_font = FontId::new(code_size, FontFamily::Monospace);

                            for (idx, line_str) in lines.iter().enumerate() {
                                let n = idx + 1;
                                let is_hl = hl_line == Some(n);
                                let col = if is_hl {
                                    palette.accent
                                } else {
                                    palette.text_muted
                                };
                                let mut fmt = egui::TextFormat::simple(g_font.clone(), col);
                                if is_hl {
                                    fmt.background = palette.accent_soft;
                                }

                                let visual_rows = if word_wrap && !line_str.is_empty() {
                                    let mut measure = egui::text::LayoutJob::single_section(
                                        (*line_str).to_owned(),
                                        egui::TextFormat::simple(g_font.clone(), col),
                                    );
                                    measure.wrap.max_width = edit_w;
                                    ui.fonts(|f| f.layout_job(measure).rows.len().max(1))
                                } else {
                                    1
                                };
                                visual_rows_vec.push(visual_rows);

                                let is_last_logical = n == line_count;
                                if visual_rows == 1 {
                                    if is_last_logical {
                                        gutter_job.append(&format!("{n:>4} "), 0.0, fmt);
                                    } else {
                                        gutter_job.append(&format!("{n:>4} \n"), 0.0, fmt);
                                    }
                                } else {
                                    gutter_job.append(&format!("{n:>4} \n"), 0.0, fmt);
                                    let blank_fmt =
                                        egui::TextFormat::simple(g_font.clone(), palette.text_muted);
                                    for r in 1..visual_rows {
                                        if is_last_logical && r + 1 == visual_rows {
                                            gutter_job.append("     ", 0.0, blank_fmt.clone());
                                        } else {
                                            gutter_job.append("     \n", 0.0, blank_fmt.clone());
                                        }
                                    }
                                }
                            }
                            ui_state.cached_gutter = Some((gutter_key, gutter_job, visual_rows_vec));
                        }
                        if settings.show_line_numbers
                            && let Some((_, gutter_job, _)) = &ui_state.cached_gutter
                        {
                            Frame::new()
                                .fill(palette.panel_bg)
                                .inner_margin(egui::Margin::symmetric(4, 0))
                                .show(ui, |ui| {
                                    ui.add(egui::Label::new(gutter_job.clone()).selectable(false));
                                });
                            ui.separator();
                        }

                        // Syntax-highlighted TextEdit with per-frame Galley cache:
                        // NEVER re-tokenizes unchanged frames and NEVER soft-wraps when `word_wrap` is false.
                        let file_lang = crate::parser::SourceLanguage::from_path(&tab.path);
                        let galley_cache = &mut ui_state.cached_galley;
                        let mut layouter = move |ui: &Ui, text: &str, wrap_width: f32| {
                            let eff_w = if word_wrap && wrap_width.is_finite() {
                                wrap_width.round() as i32
                            } else {
                                -1
                            };
                            let mut h = DefaultHasher::new();
                            text.hash(&mut h);
                            code_size.to_bits().hash(&mut h);
                            hl_line.hash(&mut h);
                            hl_sym.hash(&mut h);
                            eff_w.hash(&mut h);
                            file_lang.hash(&mut h);
                            pal.is_dark.hash(&mut h);
                            pal.accent.to_array().hash(&mut h);
                            pal.syntax.keyword.to_array().hash(&mut h);
                            let key = h.finish();

                            if let Some((k, cached)) = galley_cache
                                && *k == key
                            {
                                return Arc::clone(cached);
                            }

                            let mut job = highlight_rust_code_with_highlight(
                                text,
                                &pal,
                                code_size,
                                hl_line,
                                hl_sym.as_deref(),
                                file_lang,
                            );
                            job.wrap.max_width = if word_wrap && wrap_width.is_finite() {
                                wrap_width
                            } else {
                                f32::INFINITY
                            };
                            let galley = ui.fonts(|f| f.layout_job(job));
                            *galley_cache = Some((key, Arc::clone(&galley)));
                            galley
                        };

                        let mut edit = egui::TextEdit::multiline(&mut tab.content)
                            .code_editor()
                            .interactive(!ui_state.read_only)
                            .desired_width(if word_wrap { edit_w } else { f32::INFINITY })
                            .desired_rows(32)
                            .frame(false)
                            .layouter(&mut layouter);
                        if word_wrap {
                            edit = edit.desired_width(edit_w);
                        }
                        ui.add(edit);

                        // Optional inline Git Blame column (matches zoomed `code_size` and wrapped row count 1:1)
                        if settings.show_inline_blame && !tab.blame.is_empty() {
                            let line_count = tab.content.split('\n').count().max(1);
                            let visual_rows_opt = ui_state
                                .cached_gutter
                                .as_ref()
                                .map(|(_, _, vr)| vr.as_slice());
                            let mut blame_text = String::new();
                            for idx in 0..line_count {
                                let n = idx + 1;
                                let vrows = visual_rows_opt
                                    .and_then(|vr| vr.get(idx).copied())
                                    .unwrap_or(1)
                                    .max(1);
                                if let Some(b) = tab.blame.get(&n) {
                                    blame_text.push_str(&format!(
                                        "{} • {} • {}",
                                        b.author, b.relative_time, b.summary
                                    ));
                                }
                                let is_last = n == line_count;
                                if !is_last || vrows > 1 {
                                    blame_text.push('\n');
                                }
                                for r in 1..vrows {
                                    if !(is_last && r + 1 == vrows) {
                                        blame_text.push('\n');
                                    }
                                }
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(blame_text)
                                        .font(FontId::new(code_size, FontFamily::Monospace))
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

                                if let Some(clicked_path) =
                                    draw_file_mini_graph(ui, g, node.id, palette)
                                {
                                    action = Some(EditorAction::OpenFile {
                                        path: clicked_path,
                                        line: 1,
                                    });
                                }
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
                                ui.label(RichText::new("Symbols (click to highlight & jump)").strong());
                                ui.add_space(4.0);
                                for sym in &node.symbols {
                                    let live_line = resolve_live_symbol_line(&tab.content, sym);
                                    let is_active_sym = ui_state.highlighted_line == Some(live_line)
                                        && ui_state.highlighted_symbol.as_deref()
                                            == Some(sym.name.as_str());
                                    let row_bg = if is_active_sym {
                                        palette.accent_soft
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let row_resp = Frame::new()
                                        .fill(row_bg)
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(egui::Margin::symmetric(4, 2))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(sym.kind.badge())
                                                            .font(FontId::new(
                                                                10.5,
                                                                FontFamily::Monospace,
                                                            ))
                                                            .color(palette.accent),
                                                    )
                                                    .selectable(false),
                                                );
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&sym.name)
                                                            .font(FontId::new(
                                                                12.0,
                                                                FontFamily::Monospace,
                                                            ))
                                                            .color(palette.text_primary),
                                                    )
                                                    .selectable(false)
                                                    .truncate(),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(format!(
                                                                    ":{live_line}"
                                                                ))
                                                                .font(FontId::new(
                                                                    11.0,
                                                                    FontFamily::Monospace,
                                                                ))
                                                                .color(palette.text_muted),
                                                            )
                                                            .selectable(false),
                                                        );
                                                    },
                                                );
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click())
                                        .on_hover_cursor(egui::CursorIcon::PointingHand);

                                    if row_resp.clicked() {
                                        tab.cursor_line = live_line;
                                        ui_state.scroll_to_line = Some(live_line);
                                        ui_state.highlighted_line = Some(live_line);
                                        ui_state.highlighted_symbol = Some(sym.name.clone());
                                    }
                                    if row_resp.double_clicked()
                                        && let Some(ide) = settings.default_ide()
                                    {
                                        action = Some(EditorAction::OpenInIde {
                                            ide_id: ide.id.clone(),
                                            path: tab.path.clone(),
                                            line: live_line,
                                        });
                                    }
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
                    if code_zoom_controls(ui, &mut settings.code_font_size, palette) {
                        action = Some(EditorAction::FontSizeChanged);
                    }
                    ui.separator();
                    ui.toggle_value(&mut settings.word_wrap, "Wrap");
                });
            });
        });

    action
}

fn draw_file_mini_graph(
    ui: &mut Ui,
    graph: &ProjectGraph,
    center_id: usize,
    palette: &ThemePalette,
) -> Option<PathBuf> {
    let avail_w = ui.available_width().max(220.0);
    let height = 156.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(avail_w, height), egui::Sense::click());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, CornerRadius::same(8), palette.canvas_bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        Stroke::new(1.0_f32, palette.border),
        egui::StrokeKind::Inside,
    );

    let center_node = graph.node_by_id(center_id)?;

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

    let box_w = ((avail_w - 36.0) / 3.0).clamp(62.0, 96.0);
    let box_h = 26.0;
    let center_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(box_w + 8.0, 32.0));
    let font = FontId::new(10.0, FontFamily::Monospace);

    let hover_pos = ui.input(|i| i.pointer.hover_pos());
    let click_pos = if response.clicked() {
        response.interact_pointer_pos()
    } else {
        None
    };

    let mut clicked_path = None;
    let mut hovered_label: Option<String> = None;

    // Left: Callers (clickable!)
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
        let is_hov = hover_pos.is_some_and(|p| r.contains(p));
        if is_hov {
            hovered_label = Some(format!("Open {}", cn.rel_path));
        }
        if click_pos.is_some_and(|p| r.contains(p)) {
            clicked_path = Some(cn.file_path.clone());
        }

        let border_col = if is_hov { palette.accent } else { palette.crate_color };
        let fill_col = if is_hov { palette.accent_soft } else { palette.card_bg };
        painter.line_segment(
            [
                egui::pos2(r.max.x, r.center().y),
                egui::pos2(center_rect.min.x, center_rect.center().y),
            ],
            Stroke::new(if is_hov { 2.0_f32 } else { 1.4_f32 }, border_col),
        );
        painter.rect_filled(r, CornerRadius::same(5), fill_col);
        painter.rect_stroke(
            r,
            CornerRadius::same(5),
            Stroke::new(if is_hov { 1.6_f32 } else { 1.0_f32 }, border_col),
            egui::StrokeKind::Inside,
        );
        let short = cn.rel_path.rsplit('/').next().unwrap_or(&cn.rel_path);
        painter.with_clip_rect(r).text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            short,
            font.clone(),
            if is_hov { palette.text_primary } else { palette.text_secondary },
        );
    }

    // Right: Callees (clickable!)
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
        let is_hov = hover_pos.is_some_and(|p| r.contains(p));
        if is_hov {
            hovered_label = Some(format!("Open {}", tn.rel_path));
        }
        if click_pos.is_some_and(|p| r.contains(p)) {
            clicked_path = Some(tn.file_path.clone());
        }

        let border_col = if is_hov { palette.accent } else { palette.fn_color };
        let fill_col = if is_hov { palette.accent_soft } else { palette.card_bg };
        painter.line_segment(
            [
                egui::pos2(center_rect.max.x, center_rect.center().y),
                egui::pos2(r.min.x, r.center().y),
            ],
            Stroke::new(if is_hov { 2.0_f32 } else { 1.4_f32 }, border_col),
        );
        painter.rect_filled(r, CornerRadius::same(5), fill_col);
        painter.rect_stroke(
            r,
            CornerRadius::same(5),
            Stroke::new(if is_hov { 1.6_f32 } else { 1.0_f32 }, border_col),
            egui::StrokeKind::Inside,
        );
        let short = tn.rel_path.rsplit('/').next().unwrap_or(&tn.rel_path);
        painter.with_clip_rect(r).text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            short,
            font.clone(),
            if is_hov { palette.text_primary } else { palette.text_secondary },
        );
    }

    if let Some(tip) = hovered_label {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        response.on_hover_text(tip);
    }

    // Center active file card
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

    clicked_path
}
