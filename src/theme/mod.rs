pub mod fonts;
pub mod palette;
pub mod style;

pub use fonts::apply_fonts;
pub use palette::{CustomTheme, ThemePalette, color_to_hex};
pub use style::apply_theme;
