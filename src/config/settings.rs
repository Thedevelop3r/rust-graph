use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::theme::CustomTheme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    Dark,
    Light,
    CyberDark,
    CyberLight,
    SpaceDark,
    SpaceLight,
    Custom,
}

impl ThemeMode {
    pub fn builtin_modes() -> &'static [Self] {
        &[
            Self::Dark,
            Self::Light,
            Self::CyberDark,
            Self::CyberLight,
            Self::SpaceDark,
            Self::SpaceLight,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Dark",
            Self::Light => "Light",
            Self::CyberDark => "Cyber Dark",
            Self::CyberLight => "Cyber Light",
            Self::SpaceDark => "Space Dark",
            Self::SpaceLight => "Space Light",
            Self::Custom => "Custom",
        }
    }

    pub fn toggle(&mut self) {
        *self = match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
            Self::CyberDark => Self::CyberLight,
            Self::CyberLight => Self::CyberDark,
            Self::SpaceDark => Self::SpaceLight,
            Self::SpaceLight => Self::SpaceDark,
            Self::Custom => Self::Dark,
        };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CanvasGridStyle {
    #[default]
    Dots,
    Lines,
    Solid,
}

impl CanvasGridStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Dots => "Dot Grid",
            Self::Lines => "Line Grid",
            Self::Solid => "Solid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EdgeStyle {
    #[default]
    Bezier,
    Orthogonal,
    Straight,
}

impl EdgeStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Bezier => "Smooth Bezier",
            Self::Orthogonal => "Orthogonal",
            Self::Straight => "Straight",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NodeDensity {
    Compact,
    #[default]
    Comfortable,
    Expanded,
}

impl NodeDensity {
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Comfortable => "Comfortable",
            Self::Expanded => "Expanded",
        }
    }

    pub fn card_width(self) -> f32 {
        match self {
            Self::Compact => 220.0,
            Self::Comfortable => 270.0,
            Self::Expanded => 330.0,
        }
    }

    pub fn max_symbols_shown(self) -> usize {
        match self {
            Self::Compact => 3,
            Self::Comfortable => 6,
            Self::Expanded => 12,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LayoutAlgorithm {
    #[default]
    Hierarchical,
    LayeredCrates,
    ForceDirected,
}

impl LayoutAlgorithm {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hierarchical => "Hierarchical",
            Self::LayeredCrates => "Layered by Crate",
            Self::ForceDirected => "Force-Directed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DiffViewMode {
    #[default]
    SideBySide,
    Unified,
    FullFile,
}

impl DiffViewMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::SideBySide => "Side-by-Side Diff",
            Self::Unified => "Unified",
            Self::FullFile => "Full File",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SidebarFontFamily {
    #[default]
    Proportional,
    Monospace,
}

impl SidebarFontFamily {
    pub fn label(self) -> &'static str {
        match self {
            Self::Proportional => "UI Sans",
            Self::Monospace => "Monospace",
        }
    }

    pub fn egui_family(self) -> egui::FontFamily {
        match self {
            Self::Proportional => egui::FontFamily::Proportional,
            Self::Monospace => egui::FontFamily::Monospace,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SidebarStyleSettings {
    pub width: f32,
    pub font_size: f32,
    pub font_family: SidebarFontFamily,
}

impl Default for SidebarStyleSettings {
    fn default() -> Self {
        Self {
            width: 255.0,
            font_size: 12.0,
            font_family: SidebarFontFamily::Proportional,
        }
    }
}

impl SidebarStyleSettings {
    pub fn clamp(&mut self, min_w: f32, max_w: f32) {
        self.width = self.width.clamp(min_w, max_w);
        self.font_size = self.font_size.clamp(9.0, 18.0);
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExternalIdeEntry {
    pub id: String,
    pub name: String,
    pub executable: PathBuf,
    /// Arguments template supporting `{file}`, `{line}`, and `{dir}` placeholders.
    pub args_template: Vec<String>,
    #[serde(default)]
    pub is_default: bool,
    #[serde(default)]
    pub detected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentProject {
    pub path: PathBuf,
    pub name: String,
    #[serde(default)]
    pub last_opened_unix: i64,
    #[serde(default)]
    pub crate_count: usize,
    #[serde(default)]
    pub file_count: usize,
    #[serde(default)]
    pub git_branch: Option<String>,
    #[serde(default)]
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme_mode: ThemeMode,
    pub ui_scale: f32,
    pub ui_font_size: f32,
    pub code_font_size: f32,
    pub graph_title_font_size: f32,
    pub graph_body_font_size: f32,
    pub code_line_height: f32,
    pub custom_ui_font_path: Option<PathBuf>,
    pub custom_code_font_path: Option<PathBuf>,

    pub card_corner_radius: f32,
    pub canvas_grid_style: CanvasGridStyle,
    pub edge_style: EdgeStyle,
    pub edge_thickness: f32,
    pub node_density: NodeDensity,
    pub enable_glow: bool,
    pub reduced_motion: bool,
    pub zoom_sensitivity: f32,

    pub default_layout: LayoutAlgorithm,
    pub show_private_symbols: bool,
    pub include_tests_and_examples: bool,
    pub deep_analysis: bool,
    pub auto_reload_on_save: bool,
    pub watcher_debounce_ms: u64,
    pub enable_git_indexing: bool,

    pub tab_size: usize,
    pub show_line_numbers: bool,
    pub show_inline_blame: bool,
    pub format_on_save: bool,
    pub word_wrap: bool,
    pub default_diff_mode: DiffViewMode,
    pub blast_radius_hops: usize,

    pub sidebar_width: f32,
    pub inspector_width: f32,
    pub explorer_sidebar: SidebarStyleSettings,
    pub tool_rail_sidebar: SidebarStyleSettings,
    pub inspector_sidebar: SidebarStyleSettings,

    pub external_ides: Vec<ExternalIdeEntry>,
    pub recent_projects: Vec<RecentProject>,
    pub custom_themes: Vec<CustomTheme>,
    pub active_custom_theme: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme_mode: ThemeMode::Dark,
            ui_scale: 1.0,
            ui_font_size: 13.5,
            code_font_size: 13.5,
            graph_title_font_size: 14.0,
            graph_body_font_size: 11.5,
            code_line_height: 1.4,
            custom_ui_font_path: None,
            custom_code_font_path: None,

            card_corner_radius: 10.0,
            canvas_grid_style: CanvasGridStyle::Dots,
            edge_style: EdgeStyle::Bezier,
            edge_thickness: 2.0,
            node_density: NodeDensity::Comfortable,
            enable_glow: true,
            reduced_motion: false,
            zoom_sensitivity: 1.0,

            default_layout: LayoutAlgorithm::Hierarchical,
            show_private_symbols: true,
            include_tests_and_examples: false,
            deep_analysis: false,
            auto_reload_on_save: true,
            watcher_debounce_ms: 350,
            enable_git_indexing: true,

            tab_size: 4,
            show_line_numbers: true,
            show_inline_blame: true,
            format_on_save: false,
            word_wrap: false,
            default_diff_mode: DiffViewMode::SideBySide,
            blast_radius_hops: 2,

            sidebar_width: 255.0,
            inspector_width: 300.0,
            explorer_sidebar: SidebarStyleSettings {
                width: 255.0,
                font_size: 11.5,
                font_family: SidebarFontFamily::Monospace,
            },
            tool_rail_sidebar: SidebarStyleSettings {
                width: 158.0,
                font_size: 12.0,
                font_family: SidebarFontFamily::Proportional,
            },
            inspector_sidebar: SidebarStyleSettings {
                width: 300.0,
                font_size: 12.0,
                font_family: SidebarFontFamily::Proportional,
            },

            external_ides: Vec::new(),
            recent_projects: Vec::new(),
            custom_themes: Vec::new(),
            active_custom_theme: None,
        }
    }
}

impl AppSettings {
    pub fn config_path() -> Option<PathBuf> {
        ProjectDirs::from("dev", "rust-graph", "rust-graph")
            .map(|dirs| dirs.config_dir().join("settings.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        match serde_json::from_str::<Self>(&raw) {
            Ok(mut parsed) => {
                parsed.clamp_values();
                parsed
            }
            Err(_) => {
                let backup = path.with_extension("json.bak");
                let _ = fs::copy(path, backup);
                Self::default()
            }
        }
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = Self::config_path() else {
            return Ok(());
        };
        self.save_to_path(&path)
    }

    pub fn save_to_path(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        if let Err(err) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        Ok(())
    }

    pub fn clamp_values(&mut self) {
        self.ui_scale = self.ui_scale.clamp(0.75, 2.0);
        self.ui_font_size = self.ui_font_size.clamp(10.0, 22.0);
        self.code_font_size = self.code_font_size.clamp(8.0, 32.0);
        self.graph_title_font_size = self.graph_title_font_size.clamp(10.0, 22.0);
        self.graph_body_font_size = self.graph_body_font_size.clamp(9.0, 18.0);
        self.code_line_height = self.code_line_height.clamp(1.1, 2.0);
        self.card_corner_radius = self.card_corner_radius.clamp(2.0, 18.0);
        self.edge_thickness = self.edge_thickness.clamp(1.0, 4.0);
        self.zoom_sensitivity = self.zoom_sensitivity.clamp(0.4, 2.5);
        self.tab_size = self.tab_size.clamp(2, 8);
        self.blast_radius_hops = self.blast_radius_hops.clamp(1, 4);
        self.sidebar_width = self.sidebar_width.clamp(180.0, 440.0);
        self.inspector_width = self.inspector_width.clamp(220.0, 520.0);
        self.explorer_sidebar.clamp(190.0, 440.0);
        self.tool_rail_sidebar.clamp(130.0, 260.0);
        self.inspector_sidebar.clamp(220.0, 520.0);
    }

    pub fn upsert_recent_project(&mut self, entry: RecentProject) {
        if let Some(existing) = self
            .recent_projects
            .iter_mut()
            .find(|p| p.path == entry.path)
        {
            existing.name = entry.name;
            existing.last_opened_unix = entry.last_opened_unix;
            existing.crate_count = entry.crate_count;
            existing.file_count = entry.file_count;
            existing.git_branch = entry.git_branch;
        } else {
            self.recent_projects.insert(0, entry);
        }
        self.recent_projects.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.last_opened_unix.cmp(&a.last_opened_unix))
        });
        if self.recent_projects.len() > 20 {
            self.recent_projects.truncate(20);
        }
    }

    pub fn default_ide(&self) -> Option<&ExternalIdeEntry> {
        self.external_ides
            .iter()
            .find(|ide| ide.is_default)
            .or_else(|| self.external_ides.first())
    }

    pub fn set_default_ide(&mut self, ide_id: &str) {
        for ide in &mut self.external_ides {
            ide.is_default = ide.id == ide_id;
        }
    }

    pub fn reset_visual_defaults(&mut self) {
        let defaults = Self::default();
        self.ui_scale = defaults.ui_scale;
        self.ui_font_size = defaults.ui_font_size;
        self.code_font_size = defaults.code_font_size;
        self.graph_title_font_size = defaults.graph_title_font_size;
        self.graph_body_font_size = defaults.graph_body_font_size;
        self.code_line_height = defaults.code_line_height;
        self.card_corner_radius = defaults.card_corner_radius;
        self.canvas_grid_style = defaults.canvas_grid_style;
        self.edge_style = defaults.edge_style;
        self.edge_thickness = defaults.edge_thickness;
        self.node_density = defaults.node_density;
        self.enable_glow = defaults.enable_glow;
        self.reduced_motion = defaults.reduced_motion;
        self.zoom_sensitivity = defaults.zoom_sensitivity;
        self.sidebar_width = defaults.sidebar_width;
        self.inspector_width = defaults.inspector_width;
        self.explorer_sidebar = defaults.explorer_sidebar;
        self.tool_rail_sidebar = defaults.tool_rail_sidebar;
        self.inspector_sidebar = defaults.inspector_sidebar;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_corrupt_recovery() {
        let dir = std::env::temp_dir().join("rust_graph_test_settings");
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("settings.json");

        let settings = AppSettings {
            theme_mode: ThemeMode::Light,
            ui_scale: 1.25,
            code_font_size: 15.0,
            ..AppSettings::default()
        };
        settings.save_to_path(&path).expect("save settings");

        let loaded = AppSettings::load_from_path(&path);
        assert_eq!(loaded.theme_mode, ThemeMode::Light);
        assert!((loaded.ui_scale - 1.25).abs() < f32::EPSILON);
        assert!((loaded.code_font_size - 15.0).abs() < f32::EPSILON);

        // Corrupt file should recover to defaults and create .bak
        fs::write(&path, "{ invalid json").expect("write corrupt");
        let recovered = AppSettings::load_from_path(&path);
        assert_eq!(recovered.theme_mode, ThemeMode::Dark);
        assert!(path.with_extension("json.bak").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
