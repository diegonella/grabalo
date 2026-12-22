//! Interfaz de la webcam: vista previa y controles de Ajustes.
//!
//! La vista previa usa `preview_rgba`, el MISMO recorte cuadrado que dibuja el
//! PiP en el video: lo que ves acá es lo que queda grabado.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, vec2, Align2, Color32, ColorImage, FontId, RichText, Rounding, TextureHandle,
    TextureOptions,
};
use grabalo_core::compose::preview_rgba;
use grabalo_core::pip::{PipCorner, PipShape, PipSize, WebcamSettings, SIZE_PCT_MAX, SIZE_PCT_MIN};
use grabalo_macos::camera::{CameraInfo, SharedCamera};

use crate::theme;
use crate::widgets::{self, Icon};

/// Lado de la textura de la vista previa, en píxeles. Alcanza para mostrarla
/// nítida en pantallas Retina a 64–96 puntos.
const PREVIEW_PX: u32 = 160;
/// La vista previa se refresca ~10 veces por segundo: no hace falta más y
/// cuesta CPU en cada repintado.
const REFRESH: Duration = Duration::from_millis(100);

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
    pub fn preview(&mut self, ui: &mut egui::Ui, side: f32, shape: PipShape) {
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
                "Oculta",
                FontId::proportional(11.5),
                theme::TEXT,
            );
        }
        ui.ctx().request_repaint_after(REFRESH);
    }

    /// Controles de la sección Webcam en Ajustes. Devuelve `true` si algo cambió.
    pub fn settings_ui(&mut self, ui: &mut egui::Ui, w: &mut WebcamSettings) -> bool {
        let mut changed = false;
        let full = ui.available_width();
        if widgets::toggle(ui, Icon::Camera, "Webcam sobre el video", w.enabled, full).clicked() {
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
                (PipShape::Circle, "Círculo"),
                (PipShape::Square, "Cuadrado"),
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
                (PipSize::Small, "Chica"),
                (PipSize::Medium, "Media"),
                (PipSize::Large, "Grande"),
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
            ui.label(RichText::new("Tamaño").size(12.0).color(theme::MUTED));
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
                (PipCorner::TopLeft, "Arriba izq."),
                (PipCorner::TopRight, "Arriba der."),
            ],
            [
                (PipCorner::BottomLeft, "Abajo izq."),
                (PipCorner::BottomRight, "Abajo der."),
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

        if self.cameras.len() > 1 {
            let current = w
                .device_id
                .as_ref()
                .and_then(|id| self.cameras.iter().find(|c| &c.id == id))
                .map_or("Predeterminada".to_owned(), |c| c.name.clone());
            egui::ComboBox::from_id_salt("camera-picker")
                .width(full)
                .selected_text(RichText::new(current).size(12.5))
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut w.device_id, None, "Predeterminada")
                        .changed();
                    for cam in &self.cameras {
                        changed |= ui
                            .selectable_value(&mut w.device_id, Some(cam.id.clone()), &cam.name)
                            .changed();
                    }
                });
        }

        ui.label(
            RichText::new("La cámara queda encendida mientras esta opción esté activada.")
                .size(10.5)
                .color(theme::MUTED),
        );
        changed
    }
}
