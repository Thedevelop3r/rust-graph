pub mod fonts;
pub mod palette;
pub mod style;

pub use fonts::apply_fonts;
pub use palette::{CustomTheme, ThemePalette, color_to_hex, contrast_on};
pub use style::apply_theme;
