//! Identidad visual: oscuro, plano, un solo color de acento.

use eframe::egui::{self, Color32, Rounding, Stroke};

pub const BG: Color32 = Color32::from_rgb(0x14, 0x16, 0x1B);
pub const SURFACE: Color32 = Color32::from_rgb(0x1E, 0x21, 0x27);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x27, 0x2B, 0x33);
pub const SURFACE_ACTIVE: Color32 = Color32::from_rgb(0x30, 0x35, 0x40);
pub const TEXT: Color32 = Color32::from_rgb(0xE8, 0xEA, 0xEE);
pub const MUTED: Color32 = Color32::from_rgb(0x8B, 0x90, 0x9A);
pub const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x4B, 0x55);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xFF, 0x66, 0x6F);
pub const OK: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);

pub fn apply(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = BG;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT;
    v.widgets.noninteractive.bg_stroke = Stroke::NONE;
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
    ] {
        w.rounding = Rounding::same(8.0);
    }
    v.widgets.inactive.weak_bg_fill = SURFACE;
    v.widgets.hovered.weak_bg_fill = SURFACE_HOVER;
    v.widgets.active.weak_bg_fill = SURFACE_ACTIVE;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    ctx.set_visuals(v);

    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(10.0, 6.0);
    });
}
