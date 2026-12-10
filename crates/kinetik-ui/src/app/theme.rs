//! Thème sombre (défaut d'AE), accent orange Kinetik.

use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

/// Accent de l'interface (orange du guide de style).
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x73, 0x00);
/// Keyframe sélectionnée.
pub const KEY_SELECTED: Color32 = Color32::from_rgb(0x5A, 0xB4, 0xFF);
/// Tête de lecture.
pub const PLAYHEAD: Color32 = Color32::from_rgb(0x4F, 0x9D, 0xFF);

/// Couleurs d'étiquette des calques (cycle, comme les labels d'AE).
pub const LABELS: [Color32; 8] = [
    Color32::from_rgb(0xB5, 0x38, 0x38),
    Color32::from_rgb(0xE4, 0xD8, 0x4C),
    Color32::from_rgb(0xA9, 0xCB, 0xC7),
    Color32::from_rgb(0xE5, 0xBC, 0xC9),
    Color32::from_rgb(0xA9, 0xA9, 0xCA),
    Color32::from_rgb(0xE7, 0xC1, 0x9E),
    Color32::from_rgb(0xB3, 0xC7, 0xB3),
    Color32::from_rgb(0x67, 0x7D, 0xE0),
];

/// Police japonaise livrée, en repli des polices d'egui (noms de calques, textes 今夜…).
fn cjk_fallback() -> Option<Vec<u8>> {
    kinetik_text::fonts::bundled_font_dirs()
        .into_iter()
        .map(|d| d.join("ZenKakuGothicNew/ZenKakuGothicNew-Regular.ttf"))
        .find_map(|p| std::fs::read(p).ok())
}

fn fonts(ctx: &egui::Context) {
    let Some(data) = cjk_fallback() else {
        return;
    };
    let mut defs = egui::FontDefinitions::default();
    defs.font_data.insert(
        "cjk".into(),
        std::sync::Arc::new(egui::FontData::from_owned(data)),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        defs.families.entry(family).or_default().push("cjk".into());
    }
    ctx.set_fonts(defs);
}

pub fn apply(ctx: &egui::Context) {
    fonts(ctx);
    let mut v = Visuals::dark();
    let bg = Color32::from_rgb(0x1E, 0x1E, 0x21);
    v.panel_fill = bg;
    v.window_fill = Color32::from_rgb(0x26, 0x26, 0x2A);
    v.extreme_bg_color = Color32::from_rgb(0x15, 0x15, 0x17);
    v.faint_bg_color = Color32::from_rgb(0x23, 0x23, 0x27);
    v.selection.bg_fill = Color32::from_rgb(0x3A, 0x5F, 0x9A);
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    v.hyperlink_color = ACCENT;
    v.window_corner_radius = CornerRadius::same(6);
    v.widgets.active.bg_fill = ACCENT.gamma_multiply(0.8);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.button_padding = egui::vec2(6.0, 2.0);
    });
}
