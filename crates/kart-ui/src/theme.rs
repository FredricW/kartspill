//! Farger og mål. Samlet her så uttrykket kan endres ett sted.

use egui::Color32;

pub const SEA: [f32; 4] = [0.79, 0.87, 0.93, 1.0];
pub const CONTEXT: [u8; 4] = [226, 226, 220, 255];
pub const OUTSIDE_BOARD: [u8; 4] = [205, 208, 200, 255];
pub const NEUTRAL: [[u8; 4]; 4] = [
    [247, 242, 226, 255],
    [240, 234, 214, 255],
    [250, 246, 235, 255],
    [236, 232, 218, 255],
];
pub const CORRECT: [u8; 4] = [106, 190, 120, 255];
pub const CORRECT_LATE: [u8; 4] = [226, 200, 96, 255];
pub const MISSED: [u8; 4] = [226, 122, 98, 255];
pub const WRONG_FLASH: [u8; 4] = [214, 80, 70, 255];
pub const HIGHLIGHT: [u8; 4] = [66, 132, 222, 255];

pub const BORDER: [u8; 4] = [70, 78, 92, 255];
pub const COAST: [u8; 4] = [58, 78, 104, 255];
pub const FAINT: [u8; 4] = [150, 156, 160, 255];

pub const INK: Color32 = Color32::from_rgb(28, 34, 44);
pub const INK_SOFT: Color32 = Color32::from_rgb(92, 100, 112);
pub const PAPER: Color32 = Color32::from_rgb(252, 250, 245);
pub const ACCENT: Color32 = Color32::from_rgb(38, 98, 196);
pub const GOOD: Color32 = Color32::from_rgb(46, 140, 70);
pub const BAD: Color32 = Color32::from_rgb(196, 62, 52);

/// Minste trykkfelt, i skjermpunkter.
pub const TOUCH: f32 = 44.0;
pub const RADIUS: u8 = 12;

pub fn apply(ctx: &egui::Context) {
    ctx.set_visuals(egui::Visuals::light());
    ctx.global_style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(10.0, 10.0);
        style.spacing.button_padding = egui::vec2(16.0, 10.0);
        style.visuals.widgets.inactive.corner_radius = RADIUS.into();
        style.visuals.widgets.hovered.corner_radius = RADIUS.into();
        style.visuals.widgets.active.corner_radius = RADIUS.into();
        style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(238, 234, 224);
        style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(226, 232, 244);
        style.visuals.override_text_color = Some(INK);
        for (text_style, font) in style.text_styles.iter_mut() {
            font.size = match text_style {
                egui::TextStyle::Heading => 26.0,
                egui::TextStyle::Button => 17.0,
                egui::TextStyle::Small => 13.0,
                _ => 16.0,
            };
        }
    });
}
