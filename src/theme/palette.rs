use egui::Color32;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::config::{AppSettings, ThemeMode};

pub fn contrast_on(bg: Color32) -> Color32 {
    let [r, g, b, _] = bg.to_srgba_unmultiplied();
    // WCAG relative luminance approximation
    let lum = 0.299 * (r as f32 / 255.0)
        + 0.587 * (g as f32 / 255.0)
        + 0.114 * (b as f32 / 255.0);
    if lum > 0.56 {
        Color32::from_rgb(12, 16, 24)
    } else {
        Color32::WHITE
    }
}

pub fn color_to_hex(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}

pub fn hex_to_color(s: &str) -> Result<Color32, String> {
    let h = s.trim().trim_start_matches('#');
    if !h.is_ascii() {
        return Err(format!("Invalid non-ASCII hex color '{s}'"));
    }
    match h.len() {
        6 => {
            let r = u8::from_str_radix(&h[0..2], 16).map_err(|e| e.to_string())?;
            let g = u8::from_str_radix(&h[2..4], 16).map_err(|e| e.to_string())?;
            let b = u8::from_str_radix(&h[4..6], 16).map_err(|e| e.to_string())?;
            Ok(Color32::from_rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&h[0..2], 16).map_err(|e| e.to_string())?;
            let g = u8::from_str_radix(&h[2..4], 16).map_err(|e| e.to_string())?;
            let b = u8::from_str_radix(&h[4..6], 16).map_err(|e| e.to_string())?;
            let a = u8::from_str_radix(&h[6..8], 16).map_err(|e| e.to_string())?;
            Ok(Color32::from_rgba_unmultiplied(r, g, b, a))
        }
        _ => Err(format!("Invalid hex color '{s}' (expected #RRGGBB or #RRGGBBAA)")),
    }
}

mod hex_color {
    use super::*;

    pub fn serialize<S: Serializer>(c: &Color32, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&color_to_hex(*c))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Color32, D::Error> {
        let s = String::deserialize(d)?;
        hex_to_color(&s).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyntaxColors {
    #[serde(with = "hex_color")]
    pub plain: Color32,
    #[serde(with = "hex_color")]
    pub keyword: Color32,
    #[serde(with = "hex_color")]
    pub type_name: Color32,
    #[serde(with = "hex_color")]
    pub function: Color32,
    #[serde(with = "hex_color")]
    pub string: Color32,
    #[serde(with = "hex_color")]
    pub number: Color32,
    #[serde(with = "hex_color")]
    pub comment: Color32,
    #[serde(with = "hex_color")]
    pub macro_call: Color32,
    #[serde(with = "hex_color")]
    pub lifetime: Color32,
    #[serde(with = "hex_color")]
    pub attribute: Color32,
}

fn default_pr_changed() -> Color32 {
    Color32::from_rgb(249, 115, 22)
}

fn default_symlink_color() -> Color32 {
    Color32::from_rgb(6, 182, 212)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct ThemePalette {
    pub is_dark: bool,
    #[serde(with = "hex_color")]
    pub canvas_bg: Color32,
    #[serde(with = "hex_color")]
    pub canvas_grid: Color32,
    #[serde(with = "hex_color")]
    pub panel_bg: Color32,
    #[serde(with = "hex_color")]
    pub elevated_bg: Color32,
    #[serde(with = "hex_color")]
    pub card_bg: Color32,
    #[serde(with = "hex_color")]
    pub card_header_bg: Color32,
    #[serde(with = "hex_color")]
    pub border: Color32,
    #[serde(with = "hex_color")]
    pub border_strong: Color32,
    #[serde(with = "hex_color")]
    pub text_primary: Color32,
    #[serde(with = "hex_color")]
    pub text_secondary: Color32,
    #[serde(with = "hex_color")]
    pub text_muted: Color32,

    #[serde(with = "hex_color")]
    pub accent: Color32,
    #[serde(with = "hex_color")]
    pub accent_soft: Color32,
    #[serde(with = "hex_color")]
    pub entry_color: Color32,
    #[serde(with = "hex_color")]
    pub crate_color: Color32,
    #[serde(with = "hex_color")]
    pub module_color: Color32,
    #[serde(with = "hex_color")]
    pub fn_color: Color32,
    #[serde(with = "hex_color")]
    pub struct_color: Color32,
    #[serde(with = "hex_color")]
    pub trait_color: Color32,
    #[serde(with = "hex_color")]
    pub var_color: Color32,

    #[serde(with = "hex_color")]
    pub error: Color32,
    #[serde(with = "hex_color")]
    pub error_soft: Color32,
    #[serde(with = "hex_color")]
    pub warning: Color32,
    #[serde(with = "hex_color")]
    pub warning_soft: Color32,
    #[serde(with = "hex_color")]
    pub success: Color32,
    #[serde(with = "hex_color")]
    pub success_soft: Color32,
    #[serde(with = "hex_color")]
    pub diff_add_bg: Color32,
    #[serde(with = "hex_color")]
    pub diff_del_bg: Color32,
    #[serde(with = "hex_color")]
    pub diff_mod_bg: Color32,
    #[serde(default = "default_pr_changed", with = "hex_color")]
    pub pr_changed: Color32,
    #[serde(default = "default_symlink_color", with = "hex_color")]
    pub symlink_color: Color32,

    pub syntax: SyntaxColors,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomTheme {
    pub name: String,
    pub palette: ThemePalette,
}

impl ThemePalette {
    pub fn on_accent(&self) -> Color32 {
        contrast_on(self.accent)
    }

    pub fn pr_card_bg(&self) -> Color32 {
        let mix = |a: u8, b: u8, t: f32| (a as f32 * (1.0 - t) + b as f32 * t).round() as u8;
        let t = if self.is_dark { 0.16 } else { 0.10 };
        Color32::from_rgb(
            mix(self.card_bg.r(), self.pr_changed.r(), t),
            mix(self.card_bg.g(), self.pr_changed.g(), t),
            mix(self.card_bg.b(), self.pr_changed.b(), t),
        )
    }

    pub fn pr_header_bg(&self) -> Color32 {
        let mix = |a: u8, b: u8, t: f32| (a as f32 * (1.0 - t) + b as f32 * t).round() as u8;
        let t = if self.is_dark { 0.34 } else { 0.24 };
        Color32::from_rgb(
            mix(self.card_header_bg.r(), self.pr_changed.r(), t),
            mix(self.card_header_bg.g(), self.pr_changed.g(), t),
            mix(self.card_header_bg.b(), self.pr_changed.b(), t),
        )
    }

    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
            ThemeMode::CyberDark => Self::cyber_dark(),
            ThemeMode::CyberLight => Self::cyber_light(),
            ThemeMode::SpaceDark => Self::space_dark(),
            ThemeMode::SpaceLight => Self::space_light(),
            ThemeMode::Custom => Self::dark(),
        }
    }

    pub fn for_settings(settings: &AppSettings) -> Self {
        if settings.theme_mode == ThemeMode::Custom
            && let Some(active_name) = settings.active_custom_theme.as_deref()
            && let Some(found) = settings
                .custom_themes
                .iter()
                .find(|t| t.name == active_name)
        {
            return found.palette;
        }
        Self::for_mode(settings.theme_mode)
    }

    pub fn dark() -> Self {
        Self {
            is_dark: true,
            canvas_bg: Color32::from_rgb(14, 17, 23),
            canvas_grid: Color32::from_rgb(31, 38, 51),
            panel_bg: Color32::from_rgb(22, 27, 34),
            elevated_bg: Color32::from_rgb(30, 36, 46),
            card_bg: Color32::from_rgb(22, 27, 34),
            card_header_bg: Color32::from_rgb(29, 36, 48),
            border: Color32::from_rgb(40, 48, 61),
            border_strong: Color32::from_rgb(66, 78, 98),
            text_primary: Color32::from_rgb(230, 237, 243),
            text_secondary: Color32::from_rgb(160, 172, 188),
            text_muted: Color32::from_rgb(110, 122, 138),

            accent: Color32::from_rgb(247, 76, 0),
            accent_soft: Color32::from_rgba_unmultiplied(247, 76, 0, 38),
            entry_color: Color32::from_rgb(247, 76, 0),
            crate_color: Color32::from_rgb(56, 189, 248),
            module_color: Color32::from_rgb(96, 165, 250),
            fn_color: Color32::from_rgb(52, 211, 153),
            struct_color: Color32::from_rgb(167, 139, 250),
            trait_color: Color32::from_rgb(192, 132, 252),
            var_color: Color32::from_rgb(251, 191, 36),

            error: Color32::from_rgb(239, 68, 68),
            error_soft: Color32::from_rgba_unmultiplied(239, 68, 68, 36),
            warning: Color32::from_rgb(245, 158, 11),
            warning_soft: Color32::from_rgba_unmultiplied(245, 158, 11, 36),
            success: Color32::from_rgb(34, 197, 94),
            success_soft: Color32::from_rgba_unmultiplied(34, 197, 94, 34),
            diff_add_bg: Color32::from_rgba_unmultiplied(34, 197, 94, 32),
            diff_del_bg: Color32::from_rgba_unmultiplied(239, 68, 68, 36),
            diff_mod_bg: Color32::from_rgba_unmultiplied(245, 158, 11, 30),
            pr_changed: default_pr_changed(),
            symlink_color: default_symlink_color(),

            syntax: SyntaxColors {
                plain: Color32::from_rgb(230, 237, 243),
                keyword: Color32::from_rgb(255, 123, 114),
                type_name: Color32::from_rgb(121, 192, 255),
                function: Color32::from_rgb(210, 168, 255),
                string: Color32::from_rgb(126, 231, 135),
                number: Color32::from_rgb(255, 166, 87),
                comment: Color32::from_rgb(125, 133, 144),
                macro_call: Color32::from_rgb(56, 189, 248),
                lifetime: Color32::from_rgb(247, 129, 102),
                attribute: Color32::from_rgb(165, 214, 255),
            },
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            canvas_bg: Color32::from_rgb(246, 248, 250),
            canvas_grid: Color32::from_rgb(216, 222, 230),
            panel_bg: Color32::from_rgb(255, 255, 255),
            elevated_bg: Color32::from_rgb(241, 245, 249),
            card_bg: Color32::from_rgb(255, 255, 255),
            card_header_bg: Color32::from_rgb(248, 250, 252),
            border: Color32::from_rgb(216, 222, 230),
            border_strong: Color32::from_rgb(180, 191, 206),
            text_primary: Color32::from_rgb(15, 23, 42),
            text_secondary: Color32::from_rgb(71, 85, 105),
            text_muted: Color32::from_rgb(116, 130, 150),

            accent: Color32::from_rgb(234, 88, 12),
            accent_soft: Color32::from_rgba_unmultiplied(234, 88, 12, 28),
            entry_color: Color32::from_rgb(234, 88, 12),
            crate_color: Color32::from_rgb(37, 99, 235),
            module_color: Color32::from_rgb(59, 130, 246),
            fn_color: Color32::from_rgb(13, 148, 136),
            struct_color: Color32::from_rgb(124, 58, 237),
            trait_color: Color32::from_rgb(147, 51, 234),
            var_color: Color32::from_rgb(217, 119, 6),

            error: Color32::from_rgb(220, 38, 38),
            error_soft: Color32::from_rgba_unmultiplied(220, 38, 38, 28),
            warning: Color32::from_rgb(217, 119, 6),
            warning_soft: Color32::from_rgba_unmultiplied(217, 119, 6, 28),
            success: Color32::from_rgb(22, 163, 74),
            success_soft: Color32::from_rgba_unmultiplied(22, 163, 74, 26),
            diff_add_bg: Color32::from_rgba_unmultiplied(34, 197, 94, 34),
            diff_del_bg: Color32::from_rgba_unmultiplied(239, 68, 68, 32),
            diff_mod_bg: Color32::from_rgba_unmultiplied(245, 158, 11, 30),
            pr_changed: default_pr_changed(),
            symlink_color: default_symlink_color(),

            syntax: SyntaxColors {
                plain: Color32::from_rgb(15, 23, 42),
                keyword: Color32::from_rgb(207, 34, 46),
                type_name: Color32::from_rgb(5, 80, 174),
                function: Color32::from_rgb(130, 80, 223),
                string: Color32::from_rgb(17, 99, 41),
                number: Color32::from_rgb(180, 83, 9),
                comment: Color32::from_rgb(110, 119, 129),
                macro_call: Color32::from_rgb(13, 148, 136),
                lifetime: Color32::from_rgb(234, 88, 12),
                attribute: Color32::from_rgb(37, 99, 235),
            },
        }
    }

    /// Neon Cyberpunk Dark theme (electric cyan, hot magenta, obsidian terminal)
    pub fn cyber_dark() -> Self {
        Self {
            is_dark: true,
            canvas_bg: Color32::from_rgb(8, 10, 18),
            canvas_grid: Color32::from_rgb(22, 34, 54),
            panel_bg: Color32::from_rgb(13, 17, 29),
            elevated_bg: Color32::from_rgb(20, 26, 44),
            card_bg: Color32::from_rgb(14, 19, 32),
            card_header_bg: Color32::from_rgb(22, 28, 48),
            border: Color32::from_rgb(34, 52, 82),
            border_strong: Color32::from_rgb(0, 194, 218),
            text_primary: Color32::from_rgb(228, 248, 255),
            text_secondary: Color32::from_rgb(142, 186, 208),
            text_muted: Color32::from_rgb(88, 120, 148),

            accent: Color32::from_rgb(0, 240, 255),
            accent_soft: Color32::from_rgba_unmultiplied(0, 240, 255, 36),
            entry_color: Color32::from_rgb(255, 42, 133),
            crate_color: Color32::from_rgb(0, 240, 255),
            module_color: Color32::from_rgb(99, 155, 255),
            fn_color: Color32::from_rgb(0, 255, 163),
            struct_color: Color32::from_rgb(189, 107, 255),
            trait_color: Color32::from_rgb(255, 85, 212),
            var_color: Color32::from_rgb(255, 214, 10),

            error: Color32::from_rgb(255, 51, 102),
            error_soft: Color32::from_rgba_unmultiplied(255, 51, 102, 38),
            warning: Color32::from_rgb(255, 200, 0),
            warning_soft: Color32::from_rgba_unmultiplied(255, 200, 0, 36),
            success: Color32::from_rgb(0, 255, 159),
            success_soft: Color32::from_rgba_unmultiplied(0, 255, 159, 34),
            diff_add_bg: Color32::from_rgba_unmultiplied(0, 255, 159, 30),
            diff_del_bg: Color32::from_rgba_unmultiplied(255, 51, 102, 36),
            diff_mod_bg: Color32::from_rgba_unmultiplied(255, 200, 0, 28),
            pr_changed: Color32::from_rgb(255, 128, 32),
            symlink_color: Color32::from_rgb(0, 232, 255),

            syntax: SyntaxColors {
                plain: Color32::from_rgb(228, 248, 255),
                keyword: Color32::from_rgb(255, 42, 133),
                type_name: Color32::from_rgb(0, 240, 255),
                function: Color32::from_rgb(0, 255, 163),
                string: Color32::from_rgb(255, 214, 10),
                number: Color32::from_rgb(255, 138, 0),
                comment: Color32::from_rgb(92, 118, 148),
                macro_call: Color32::from_rgb(255, 85, 212),
                lifetime: Color32::from_rgb(189, 107, 255),
                attribute: Color32::from_rgb(122, 226, 255),
            },
        }
    }

    /// High-Tech Cyber Light theme (clean lab white, electric cyan-teal & magenta accents)
    pub fn cyber_light() -> Self {
        Self {
            is_dark: false,
            canvas_bg: Color32::from_rgb(240, 247, 252),
            canvas_grid: Color32::from_rgb(198, 222, 236),
            panel_bg: Color32::from_rgb(250, 253, 255),
            elevated_bg: Color32::from_rgb(230, 242, 250),
            card_bg: Color32::from_rgb(255, 255, 255),
            card_header_bg: Color32::from_rgb(236, 246, 252),
            border: Color32::from_rgb(182, 214, 232),
            border_strong: Color32::from_rgb(0, 150, 188),
            text_primary: Color32::from_rgb(12, 24, 42),
            text_secondary: Color32::from_rgb(48, 76, 104),
            text_muted: Color32::from_rgb(96, 126, 152),

            accent: Color32::from_rgb(0, 148, 198),
            accent_soft: Color32::from_rgba_unmultiplied(0, 148, 198, 30),
            entry_color: Color32::from_rgb(219, 24, 112),
            crate_color: Color32::from_rgb(0, 136, 192),
            module_color: Color32::from_rgb(56, 102, 235),
            fn_color: Color32::from_rgb(0, 152, 118),
            struct_color: Color32::from_rgb(126, 48, 225),
            trait_color: Color32::from_rgb(188, 28, 162),
            var_color: Color32::from_rgb(196, 120, 0),

            error: Color32::from_rgb(218, 28, 78),
            error_soft: Color32::from_rgba_unmultiplied(218, 28, 78, 28),
            warning: Color32::from_rgb(198, 128, 0),
            warning_soft: Color32::from_rgba_unmultiplied(198, 128, 0, 28),
            success: Color32::from_rgb(0, 152, 102),
            success_soft: Color32::from_rgba_unmultiplied(0, 152, 102, 28),
            diff_add_bg: Color32::from_rgba_unmultiplied(0, 168, 112, 30),
            diff_del_bg: Color32::from_rgba_unmultiplied(218, 28, 78, 28),
            diff_mod_bg: Color32::from_rgba_unmultiplied(198, 128, 0, 28),
            pr_changed: Color32::from_rgb(234, 88, 12),
            symlink_color: Color32::from_rgb(2, 132, 199),

            syntax: SyntaxColors {
                plain: Color32::from_rgb(12, 24, 42),
                keyword: Color32::from_rgb(214, 20, 106),
                type_name: Color32::from_rgb(0, 122, 178),
                function: Color32::from_rgb(112, 42, 214),
                string: Color32::from_rgb(0, 134, 96),
                number: Color32::from_rgb(192, 92, 0),
                comment: Color32::from_rgb(104, 132, 154),
                macro_call: Color32::from_rgb(184, 24, 156),
                lifetime: Color32::from_rgb(0, 148, 198),
                attribute: Color32::from_rgb(56, 102, 235),
            },
        }
    }

    /// Deep Space / Universe Dark theme (cosmic obsidian, nebula violet, starlight gold)
    pub fn space_dark() -> Self {
        Self {
            is_dark: true,
            canvas_bg: Color32::from_rgb(7, 8, 20),
            canvas_grid: Color32::from_rgb(28, 30, 62),
            panel_bg: Color32::from_rgb(13, 15, 34),
            elevated_bg: Color32::from_rgb(22, 25, 54),
            card_bg: Color32::from_rgb(15, 17, 38),
            card_header_bg: Color32::from_rgb(25, 27, 58),
            border: Color32::from_rgb(44, 48, 92),
            border_strong: Color32::from_rgb(116, 104, 214),
            text_primary: Color32::from_rgb(236, 238, 255),
            text_secondary: Color32::from_rgb(166, 172, 214),
            text_muted: Color32::from_rgb(108, 114, 162),

            accent: Color32::from_rgb(156, 118, 255),
            accent_soft: Color32::from_rgba_unmultiplied(156, 118, 255, 42),
            entry_color: Color32::from_rgb(255, 202, 88),
            crate_color: Color32::from_rgb(92, 206, 255),
            module_color: Color32::from_rgb(129, 140, 248),
            fn_color: Color32::from_rgb(74, 232, 196),
            struct_color: Color32::from_rgb(196, 144, 255),
            trait_color: Color32::from_rgb(244, 114, 182),
            var_color: Color32::from_rgb(255, 209, 102),

            error: Color32::from_rgb(251, 113, 133),
            error_soft: Color32::from_rgba_unmultiplied(251, 113, 133, 38),
            warning: Color32::from_rgb(251, 191, 36),
            warning_soft: Color32::from_rgba_unmultiplied(251, 191, 36, 36),
            success: Color32::from_rgb(52, 211, 153),
            success_soft: Color32::from_rgba_unmultiplied(52, 211, 153, 34),
            diff_add_bg: Color32::from_rgba_unmultiplied(52, 211, 153, 30),
            diff_del_bg: Color32::from_rgba_unmultiplied(251, 113, 133, 36),
            diff_mod_bg: Color32::from_rgba_unmultiplied(251, 191, 36, 30),
            pr_changed: Color32::from_rgb(249, 115, 22),
            symlink_color: Color32::from_rgb(34, 211, 238),

            syntax: SyntaxColors {
                plain: Color32::from_rgb(236, 238, 255),
                keyword: Color32::from_rgb(244, 114, 182),
                type_name: Color32::from_rgb(92, 206, 255),
                function: Color32::from_rgb(196, 144, 255),
                string: Color32::from_rgb(74, 232, 196),
                number: Color32::from_rgb(255, 202, 88),
                comment: Color32::from_rgb(112, 118, 168),
                macro_call: Color32::from_rgb(156, 118, 255),
                lifetime: Color32::from_rgb(251, 146, 60),
                attribute: Color32::from_rgb(147, 197, 253),
            },
        }
    }

    /// Astral Space / Universe Light theme (starlight alabaster, cosmic indigo & supernova gold)
    pub fn space_light() -> Self {
        Self {
            is_dark: false,
            canvas_bg: Color32::from_rgb(244, 243, 252),
            canvas_grid: Color32::from_rgb(214, 212, 236),
            panel_bg: Color32::from_rgb(252, 251, 255),
            elevated_bg: Color32::from_rgb(236, 234, 249),
            card_bg: Color32::from_rgb(255, 255, 255),
            card_header_bg: Color32::from_rgb(242, 240, 252),
            border: Color32::from_rgb(206, 202, 234),
            border_strong: Color32::from_rgb(114, 92, 212),
            text_primary: Color32::from_rgb(22, 20, 48),
            text_secondary: Color32::from_rgb(74, 70, 116),
            text_muted: Color32::from_rgb(122, 118, 164),

            accent: Color32::from_rgb(102, 68, 224),
            accent_soft: Color32::from_rgba_unmultiplied(102, 68, 224, 28),
            entry_color: Color32::from_rgb(212, 124, 12),
            crate_color: Color32::from_rgb(36, 114, 216),
            module_color: Color32::from_rgb(79, 70, 229),
            fn_color: Color32::from_rgb(14, 142, 134),
            struct_color: Color32::from_rgb(124, 58, 237),
            trait_color: Color32::from_rgb(190, 42, 138),
            var_color: Color32::from_rgb(194, 112, 12),

            error: Color32::from_rgb(216, 42, 76),
            error_soft: Color32::from_rgba_unmultiplied(216, 42, 76, 28),
            warning: Color32::from_rgb(202, 122, 10),
            warning_soft: Color32::from_rgba_unmultiplied(202, 122, 10, 28),
            success: Color32::from_rgb(18, 152, 104),
            success_soft: Color32::from_rgba_unmultiplied(18, 152, 104, 26),
            diff_add_bg: Color32::from_rgba_unmultiplied(18, 152, 104, 30),
            diff_del_bg: Color32::from_rgba_unmultiplied(216, 42, 76, 30),
            diff_mod_bg: Color32::from_rgba_unmultiplied(202, 122, 10, 28),
            pr_changed: Color32::from_rgb(234, 88, 12),
            symlink_color: Color32::from_rgb(8, 145, 178),

            syntax: SyntaxColors {
                plain: Color32::from_rgb(22, 20, 48),
                keyword: Color32::from_rgb(190, 36, 124),
                type_name: Color32::from_rgb(32, 98, 204),
                function: Color32::from_rgb(102, 68, 224),
                string: Color32::from_rgb(14, 132, 108),
                number: Color32::from_rgb(194, 104, 10),
                comment: Color32::from_rgb(122, 118, 164),
                macro_call: Color32::from_rgb(124, 58, 237),
                lifetime: Color32::from_rgb(212, 102, 24),
                attribute: Color32::from_rgb(56, 98, 214),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_theme_json_roundtrip() {
        let theme = CustomTheme {
            name: "Nebula Test".to_owned(),
            palette: ThemePalette::space_dark(),
        };
        let json = serde_json::to_string_pretty(&theme).unwrap();
        assert!(json.contains("#070814"));
        let decoded: CustomTheme = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, theme);
        // Non-ASCII 6-byte string must return Err rather than panicking
        assert!(hex_to_color("#ééé").is_err());
    }
}
