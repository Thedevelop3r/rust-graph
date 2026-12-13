pub mod settings;
pub mod workspace_state;

pub use settings::{
    AppSettings, CanvasGridStyle, DiffViewMode, EdgeStyle, ExternalIdeEntry, LayoutAlgorithm,
    NodeDensity, RecentProject, ThemeMode,
};
pub use workspace_state::WorkspaceState;
