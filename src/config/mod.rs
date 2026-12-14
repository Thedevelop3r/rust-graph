pub mod settings;
pub mod workspace_state;

pub use settings::{
    AppSettings, CanvasGridStyle, DiffViewMode, EdgeStyle, ExternalIdeEntry, LayoutAlgorithm,
    NodeDensity, RecentProject, SidebarFontFamily, SidebarStyleSettings, ThemeMode,
};
pub use workspace_state::WorkspaceState;
