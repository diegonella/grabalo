//! Mini barra flotante de grabación: cronómetro, pausa y detener.
//!
//! Aparece cuando la ventana principal se oculta durante la grabación. La
//! barra de menú puede esconder el ícono de la app si no hay lugar (sobre todo
//! con notch), y sin esto no habría forma visible de detener. La ventana es de
//! esta misma app, así que la captura de pantalla la excluye: no sale en el video.

use eframe::egui::{
    self, pos2, vec2, CursorIcon, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2,
    ViewportBuilder, ViewportCommand, ViewportId,
};

use grabalo_core::i18n::{tr, Key, Lang};

use crate::geometry;
use crate::theme;
use crate::widgets::{self, Icon};

/// Tamaño de la barra, en puntos.
pub const BAR_SIZE: Vec2 = vec2(188.0, 46.0);
/// Distancia al borde superior en la posición por defecto: debajo de la barra de
/// menú y del notch.
const TOP_MARGIN: f32 = 44.0;
const BUTTON: f32 = 30.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarAction {
    TogglePause,
    Stop,
}

/// Dónde abrir la barra: la posición guardada o, por defecto, arriba al centro.
pub fn bar_origin(saved: Option<(i32, i32)>, monitor: Option<Vec2>) -> Pos2 {
    let default = match monitor {
        Some(m) => pos2(((m.x - BAR_SIZE.x) / 2.0).max(0.0), TOP_MARGIN),
        None => pos2(100.0, 100.0),
    };
    geometry::saved_or_default(saved, monitor, default)
}

/// Dibuja la barra. Devuelve dónde está ahora (para recordarlo) y la acción pedida.
///
/// `origin` tiene que ser el mismo en todos los cuadros de una sesión: si
/// cambiara, egui lo trataría como una orden de mover la ventana y pelearía con
/// el arrastre del usuario.
pub fn show(
    ctx: &egui::Context,
    origin: Pos2,
    elapsed: &str,
    paused: bool,
    hint: &str,
    lang: Lang,
) -> (Option<(i32, i32)>, Option<BarAction>) {
    let builder = ViewportBuilder::default()
        .with_title("grabalo · controles")
        .with_position(origin)
        .with_inner_size(BAR_SIZE)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_resizable(false);

    let mut position = None;
    let mut action = None;
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of("grabalo-minibar"),
        builder,
        |ctx, _class| {
            egui::CentralPanel::default()
                .frame(egui::Frame::none())
                .show(ctx, |ui| {
                    let full = Rect::from_min_size(Pos2::ZERO, BAR_SIZE);
                    ui.painter().rect(
                        full.shrink(1.0),
                        Rounding::same(BAR_SIZE.y / 2.0),
                        theme::BG,
                        Stroke::new(1.0_f32, theme::SURFACE_ACTIVE),
                    );

                    // El fondo se arrastra; los botones, al estar encima, reciben sus clics.
                    let drag = ui.interact(full, ui.id().with("bar-drag"), Sense::drag());
                    if drag.hovered() {
                        ctx.set_cursor_icon(CursorIcon::Grab);
                    }
                    if drag.drag_started() {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                    drag.on_hover_text(hint);

                    let inner =
                        Rect::from_min_max(full.min + vec2(16.0, 0.0), full.max - vec2(8.0, 0.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
                        ui.horizontal_centered(|ui| {
                            let dot = if paused { theme::MUTED } else { theme::ACCENT };
                            let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                            ui.painter().circle_filled(r.center(), 5.0, dot);
                            ui.label(
                                egui::RichText::new(elapsed)
                                    .font(FontId::monospace(14.0))
                                    .color(theme::TEXT),
                            );
                            ui.add_space(ui.available_width() - (BUTTON * 2.0 + 8.0));
                            let icon = if paused { Icon::Play } else { Icon::Pause };
                            let tip = tr(lang, if paused { Key::Resume } else { Key::Pause });
                            if widgets::round_button(ui, icon, BUTTON, false)
                                .on_hover_text(tip)
                                .clicked()
                            {
                                action = Some(BarAction::TogglePause);
                            }
                            if widgets::round_button(ui, Icon::Stop, BUTTON, true)
                                .on_hover_text(tr(lang, Key::Stop))
                                .clicked()
                            {
                                action = Some(BarAction::Stop);
                            }
                        });
                    });
                });
            position = ctx
                .input(|i| i.viewport().outer_rect)
                .map(|r| (r.min.x.round() as i32, r.min.y.round() as i32));
        },
    );
    (position, action)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Vec2 = vec2(1512.0, 982.0);

    #[test]
    fn by_default_the_bar_is_centered_below_the_menu_bar() {
        let p = bar_origin(None, Some(SCREEN));
        assert!(
            (p.x + BAR_SIZE.x / 2.0 - SCREEN.x / 2.0).abs() < 1.0,
            "centrada"
        );
        assert!(p.y >= 30.0, "debajo de la barra de menú y del notch");
    }

    #[test]
    fn a_saved_position_wins_over_the_default() {
        let p = bar_origin(Some((200, 700)), Some(SCREEN));
        assert_eq!((p.x, p.y), (200.0, 700.0));
    }

    #[test]
    fn a_saved_position_on_a_vanished_monitor_falls_back_to_the_default() {
        assert_eq!(
            bar_origin(Some((30_000, 100)), Some(SCREEN)),
            bar_origin(None, Some(SCREEN))
        );
    }
}
