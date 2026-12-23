//! Interfaz de la webcam: vista previa y controles de Ajustes.
//!
//! La vista previa usa `preview_rgba`, el MISMO recorte cuadrado que dibuja el
//! PiP en el video: lo que ves acá es lo que queda grabado.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, CursorIcon, FontId, Pos2, RichText, Rounding,
    Sense, TextureHandle, TextureOptions, Vec2, ViewportBuilder, ViewportCommand, ViewportId,
};
use grabalo_core::compose::preview_rgba;
use grabalo_core::i18n::{tr, Key, Lang};
use grabalo_core::pip::{PipCorner, PipShape, PipSize, WebcamSettings, SIZE_PCT_MAX, SIZE_PCT_MIN};
use grabalo_macos::camera::{CameraInfo, SharedCamera};

use crate::theme;
use crate::widgets::{self, Icon};

/// Lado de la textura de la vista previa, en píxeles. Alcanza para mostrarla
/// nítida en pantallas Retina a 64–96 puntos.
const PREVIEW_PX: u32 = 160;
/// Lado de la ventana flotante, en puntos.
pub const FLOAT_SIDE: f32 = 190.0;
/// Margen respecto del borde de la pantalla en la posición por defecto.
const FLOAT_MARGIN: f32 = 24.0;

/// Dónde abrir la ventana flotante.
///
/// Usa la posición guardada, salvo que haya quedado muy fuera de la pantalla
/// (por ejemplo, la dejaste en un monitor externo que ya no está conectado):
/// ahí cae en la esquina superior derecha, donde siempre se ve.
pub fn float_origin(saved: Option<(i32, i32)>, monitor: Option<Vec2>) -> Pos2 {
    let default = match monitor {
        Some(m) => pos2((m.x - FLOAT_SIDE - FLOAT_MARGIN).max(0.0), 60.0),
        None => pos2(100.0, 100.0),
    };
    crate::geometry::saved_or_default(saved, monitor, default)
}

/// La vista previa se refresca ~10 veces por segundo: no hace falta más y
/// cuesta CPU en cada repintado.
const REFRESH: Duration = Duration::from_millis(100);

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Vec2 = vec2(1512.0, 982.0);

    #[test]
    fn default_spot_is_the_top_right_corner() {
        let p = float_origin(None, Some(SCREEN));
        assert_eq!(p.y, 60.0);
        assert!(
            p.x + FLOAT_SIDE < SCREEN.x,
            "tiene que entrar en la pantalla"
        );
        assert!(p.x > SCREEN.x / 2.0, "y estar del lado derecho");
    }

    #[test]
    fn a_saved_spot_on_screen_is_kept() {
        let p = float_origin(Some((300, 400)), Some(SCREEN));
        assert_eq!((p.x, p.y), (300.0, 400.0));
    }

    #[test]
    fn a_spot_on_a_second_monitor_is_not_clamped_away() {
        // Monitor externo a la derecha o a la izquierda del principal.
        assert_eq!(float_origin(Some((1800, 100)), Some(SCREEN)).x, 1800.0);
        assert_eq!(float_origin(Some((-900, 100)), Some(SCREEN)).x, -900.0);
    }

    #[test]
    fn a_spot_far_outside_any_plausible_screen_falls_back_to_the_default() {
        let default = float_origin(None, Some(SCREEN));
        assert_eq!(float_origin(Some((20_000, 100)), Some(SCREEN)), default);
        assert_eq!(float_origin(Some((100, -9_000)), Some(SCREEN)), default);
    }

    #[test]
    fn without_monitor_info_a_saved_spot_is_trusted() {
        let p = float_origin(Some((50, 60)), None);
        assert_eq!((p.x, p.y), (50.0, 60.0));
        assert_eq!(float_origin(None, None), pos2(100.0, 100.0));
    }
}

#[derive(Default)]
pub struct WebcamUi {
    shared: Option<Arc<SharedCamera>>,
    visible: Option<Arc<AtomicBool>>,
    cameras: Vec<CameraInfo>,
    texture: Option<TextureHandle>,
    last_seq: u64,
    last_upload: Option<Instant>,
}

impl WebcamUi {
    pub fn on_ready(&mut self, shared: Arc<SharedCamera>, visible: Arc<AtomicBool>) {
        self.shared = Some(shared);
        self.visible = Some(visible);
        self.last_seq = 0;
        self.last_upload = None;
    }

    pub fn on_off(&mut self) {
        self.shared = None;
        self.visible = None;
        self.texture = None;
    }

    pub fn set_cameras(&mut self, cameras: Vec<CameraInfo>) {
        self.cameras = cameras;
    }

    /// ¿Hay una cámara encendida?
    pub fn is_active(&self) -> bool {
        self.shared.is_some()
    }

    /// ¿El PiP se está dibujando en el video?
    pub fn is_visible(&self) -> bool {
        self.visible
            .as_ref()
            .is_some_and(|v| v.load(Ordering::Relaxed))
    }

    /// Alterna la visibilidad en el video. `None` si no hay cámara encendida.
    pub fn toggle_visible(&self) -> Option<bool> {
        let flag = self.visible.as_ref()?;
        let now_visible = !flag.load(Ordering::Relaxed);
        flag.store(now_visible, Ordering::Relaxed);
        Some(now_visible)
    }

    fn refresh_texture(&mut self, ctx: &egui::Context) {
        let Some(shared) = &self.shared else { return };
        let due = self.last_upload.is_none_or(|t| t.elapsed() >= REFRESH);
        if !due || shared.frames() == self.last_seq {
            return;
        }
        let rgba = shared
            .with_latest(|frame| preview_rgba(&frame.as_ref(), PREVIEW_PX))
            .flatten();
        let Some(rgba) = rgba else { return };
        let size = [PREVIEW_PX as usize; 2];
        let image = ColorImage::from_rgba_unmultiplied(size, &rgba);
        match &mut self.texture {
            Some(tex) => tex.set(image, TextureOptions::LINEAR),
            None => {
                self.texture =
                    Some(ctx.load_texture("webcam-preview", image, TextureOptions::LINEAR));
            }
        }
        self.last_seq = shared.frames();
        self.last_upload = Some(Instant::now());
    }

    /// Dibuja la vista previa de `side` puntos con la forma elegida.
    pub fn preview(&mut self, ui: &mut egui::Ui, side: f32, shape: PipShape, lang: Lang) {
        self.refresh_texture(ui.ctx());
        let (rect, _) = ui.allocate_exact_size(vec2(side, side), egui::Sense::hover());
        let rounding = match shape {
            PipShape::Circle => Rounding::same(side / 2.0),
            PipShape::Square => Rounding::same(10.0),
        };

        match &self.texture {
            Some(tex) => {
                egui::Image::new(tex)
                    .fit_to_exact_size(vec2(side, side))
                    .rounding(rounding)
                    .paint_at(ui, rect);
            }
            None => {
                // La cámara está encendida pero todavía no llegó el primer frame.
                ui.painter().rect_filled(rect, rounding, theme::SURFACE);
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "…",
                    FontId::proportional(18.0),
                    theme::MUTED,
                );
            }
        }

        if !self.is_visible() {
            ui.painter()
                .rect_filled(rect, rounding, Color32::from_black_alpha(165));
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                tr(lang, Key::HiddenShort),
                FontId::proportional(11.5),
                theme::TEXT,
            );
        }
        ui.ctx().request_repaint_after(REFRESH);
    }

    /// Ventana flotante con la vista previa. Devuelve dónde está ahora (para
    /// recordarlo). Se arrastra desde cualquier punto de la imagen.
    ///
    /// `origin` tiene que ser el MISMO en todos los cuadros de una sesión: si
    /// cambiara, egui lo trataría como una orden de mover la ventana y pelearía
    /// con el arrastre del usuario.
    pub fn show_float(
        &mut self,
        ctx: &egui::Context,
        shape: PipShape,
        origin: Pos2,
        lang: Lang,
    ) -> Option<(i32, i32)> {
        let builder = ViewportBuilder::default()
            .with_title("grabalo · webcam")
            .with_position(origin)
            .with_inner_size([FLOAT_SIDE, FLOAT_SIDE])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_resizable(false);

        let mut position = None;
        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("grabalo-webcam-float"),
            builder,
            |ctx, _class| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                        self.preview(ui, FLOAT_SIDE, shape, lang);
                        let area = egui::Rect::from_min_size(Pos2::ZERO, Vec2::splat(FLOAT_SIDE));
                        let drag = ui.interact(area, ui.id().with("float-drag"), Sense::drag());
                        if drag.hovered() {
                            ctx.set_cursor_icon(CursorIcon::Grab);
                        }
                        if drag.drag_started() {
                            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                        }
                    });
                position = ctx
                    .input(|i| i.viewport().outer_rect)
                    .map(|r| (r.min.x.round() as i32, r.min.y.round() as i32));
            },
        );
        position
    }

    /// Controles de la sección Webcam en Ajustes. Devuelve `true` si algo cambió.
    pub fn settings_ui(&mut self, ui: &mut egui::Ui, w: &mut WebcamSettings, lang: Lang) -> bool {
        let mut changed = false;
        let full = ui.available_width();
        if widgets::toggle(
            ui,
            Icon::Camera,
            tr(lang, Key::WebcamOverVideo),
            w.enabled,
            full,
        )
        .clicked()
        {
            w.enabled = !w.enabled;
            changed = true;
        }
        if !w.enabled {
            return changed;
        }

        let gap = ui.spacing().item_spacing.x;

        ui.horizontal(|ui| {
            let width = (ui.available_width() - gap) / 2.0;
            for (shape, label) in [
                (PipShape::Circle, tr(lang, Key::ShapeCircle)),
                (PipShape::Square, tr(lang, Key::ShapeSquare)),
            ] {
                if widgets::pill(ui, label, w.shape == shape, width).clicked() {
                    w.shape = shape;
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            let width = (ui.available_width() - gap * 2.0) / 3.0;
            for (size, label) in [
                (PipSize::Small, tr(lang, Key::SizeSmall)),
                (PipSize::Medium, tr(lang, Key::SizeMedium)),
                (PipSize::Large, tr(lang, Key::SizeLarge)),
            ] {
                // Un preset está activo solo si no hay un tamaño libre que lo pise.
                let active = w.size_pct.is_none() && w.size == size;
                if widgets::pill(ui, label, active, width).clicked() {
                    w.size = size;
                    w.size_pct = None;
                    changed = true;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(tr(lang, Key::SizeLabel))
                    .size(12.0)
                    .color(theme::MUTED),
            );
            let mut pct = w.size_percent();
            let slider = egui::Slider::new(&mut pct, SIZE_PCT_MIN..=SIZE_PCT_MAX)
                .suffix(" %")
                .trailing_fill(true);
            if ui.add_sized([ui.available_width(), 18.0], slider).changed() {
                w.size_pct = Some(pct);
                changed = true;
            }
        });
        for row in [
            [
                (PipCorner::TopLeft, tr(lang, Key::CornerTopLeft)),
                (PipCorner::TopRight, tr(lang, Key::CornerTopRight)),
            ],
            [
                (PipCorner::BottomLeft, tr(lang, Key::CornerBottomLeft)),
                (PipCorner::BottomRight, tr(lang, Key::CornerBottomRight)),
            ],
        ] {
            ui.horizontal(|ui| {
                let width = (ui.available_width() - gap) / 2.0;
                for (corner, label) in row {
                    if widgets::pill(ui, label, w.corner == corner, width).clicked() {
                        w.corner = corner;
                        changed = true;
                    }
                }
            });
        }

        if widgets::toggle(
            ui,
            Icon::Window,
            tr(lang, Key::FloatingPreview),
            w.float_preview,
            full,
        )
        .clicked()
        {
            w.float_preview = !w.float_preview;
            changed = true;
        }
        if w.float_preview {
            ui.label(
                RichText::new(tr(lang, Key::FloatingPreviewNote))
                    .size(10.5)
                    .color(theme::MUTED),
            );
        }

        if self.cameras.len() > 1 {
            let current = w
                .device_id
                .as_ref()
                .and_then(|id| self.cameras.iter().find(|c| &c.id == id))
                .map_or(tr(lang, Key::CameraDefault).to_owned(), |c| c.name.clone());
            egui::ComboBox::from_id_salt("camera-picker")
                .width(full)
                .selected_text(RichText::new(current).size(12.5))
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut w.device_id, None, tr(lang, Key::CameraDefault))
                        .changed();
                    for cam in &self.cameras {
                        changed |= ui
                            .selectable_value(&mut w.device_id, Some(cam.id.clone()), &cam.name)
                            .changed();
                    }
                });
        }

        ui.label(
            RichText::new(tr(lang, Key::CameraOnlyWhileRecording))
                .size(10.5)
                .color(theme::MUTED),
        );
        changed
    }
}
