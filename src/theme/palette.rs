use egui::Color32;

use crate::config::ThemeMode;

#[derive(Debug, Clone, Copy)]
pub struct SyntaxColors {
    pub plain: Color32,
    pub keyword: Color32,
    pub type_name: Color32,
    pub function: Color32,
    pub string: Color32,
    pub number: Color32,
    pub comment: Color32,
    pub macro_call: Color32,
    pub lifetime: Color32,
    pub attribute: Color32,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub canvas_bg: Color32,
    pub canvas_grid: Color32,
    pub panel_bg: Color32,
    pub elevated_bg: Color32,
    pub card_bg: Color32,
    pub card_header_bg: Color32,
    pub border: Color32,
    pub border_strong: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,

    pub accent: Color32,
    pub accent_soft: Color32,
    pub entry_color: Color32,
    pub crate_color: Color32,
    pub module_color: Color32,
    pub fn_color: Color32,
    pub struct_color: Color32,
    pub trait_color: Color32,
    pub var_color: Color32,

    pub error: Color32,
    pub error_soft: Color32,
    pub warning: Color32,
    pub warning_soft: Color32,
    pub success: Color32,
    pub success_soft: Color32,
    pub diff_add_bg: Color32,
    pub diff_del_bg: Color32,
    pub diff_mod_bg: Color32,

    pub syntax: SyntaxColors,
}

impl ThemePalette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Dark => Self::dark(),
            ThemeMode::Light => Self::light(),
        }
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
}
