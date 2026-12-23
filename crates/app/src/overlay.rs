//! Selector de área: ventana transparente sobre el display donde se arrastra
//! un rectángulo. Enter/doble clic confirma, Esc cancela.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Key, Pos2, Rect, Rounding, Sense,
    Stroke, ViewportBuilder, ViewportId,
};
use grabalo_core::i18n::{tr, Key as Text, Lang};
use grabalo_core::ports::Rect as AreaRect;
use grabalo_macos::content::DisplayInfo;

use crate::geometry;
use crate::theme;
use crate::widgets::{self, Icon};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ToolbarAction {
    None,
    Confirm,
    Cancel,
}

pub enum Outcome {
    Pending,
    Confirmed(AreaRect),
    Cancelled,
}

pub struct Selector {
    display: DisplayInfo,
    lang: Lang,
    drag_start: Option<Pos2>,
    rect: Option<Rect>,
}

impl Selector {
    pub fn new(display: DisplayInfo, lang: Lang) -> Self {
        Self {
            display,
            lang,
            drag_start: None,
            rect: None,
        }
    }

    /// Dibuja el overlay (una ventana propia) y devuelve el resultado del frame.
    pub fn show(&mut self, ctx: &egui::Context) -> Outcome {
        let builder = ViewportBuilder::default()
            .with_title("grabalo · selector")
            .with_position([self.display.x as f32, self.display.y as f32])
            .with_inner_size([self.display.width as f32, self.display.height as f32])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_resizable(false)
            .with_active(true);

        ctx.show_viewport_immediate(
            ViewportId::from_hash_of("grabalo-selector"),
            builder,
            |ctx, _class| self.ui(ctx),
        )
    }

    fn confirm(&self, ctx: &egui::Context) -> Outcome {
        let Some(local) = self.rect.filter(|r| geometry::is_valid(*r)) else {
            return Outcome::Pending;
        };
        let display_origin = pos2(self.display.x as f32, self.display.y as f32);
        // Posición REAL de la ventana: si macOS la corrió, la compensamos.
        let window_origin = ctx
            .input(|i| i.viewport().inner_rect)
            .map(|r| r.min)
            .unwrap_or(display_origin);
        Outcome::Confirmed(geometry::to_display_space(
            local,
            window_origin,
            display_origin,
        ))
    }

    fn ui(&mut self, ctx: &egui::Context) -> Outcome {
        if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Escape)) {
            return Outcome::Cancelled;
        }
        ctx.set_cursor_icon(CursorIcon::Crosshair);

        let mut double_clicked = false;
        let mut action = ToolbarAction::None;
        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let full = ui.max_rect();
                let resp = ui.allocate_rect(full, Sense::click_and_drag());

                if resp.drag_started() {
                    self.drag_start = resp.interact_pointer_pos();
                    self.rect = None;
                }
                if resp.dragged() {
                    if let (Some(a), Some(b)) = (self.drag_start, resp.interact_pointer_pos()) {
                        self.rect = Some(Rect::from_two_pos(a, b).intersect(full));
                    }
                }
                double_clicked = resp.double_clicked();

                self.paint(ui, full);

                // La barra aparece al SOLTAR el mouse: mientras se arrastra tapa la vista.
                if !resp.dragged() {
                    if let Some(sel) = self.rect.filter(|r| geometry::is_valid(*r)) {
                        action = toolbar(ui, full, sel, self.lang);
                    }
                }
            });

        match action {
            ToolbarAction::Cancel => return Outcome::Cancelled,
            ToolbarAction::Confirm => return self.confirm(ctx),
            ToolbarAction::None => {}
        }
        if double_clicked || ctx.input(|i| i.key_pressed(Key::Enter)) {
            return self.confirm(ctx);
        }
        Outcome::Pending
    }

    fn paint(&self, ui: &egui::Ui, full: Rect) {
        let dim = Color32::from_black_alpha(125);
        let p = ui.painter();

        let Some(sel) = self.rect else {
            p.rect_filled(full, Rounding::ZERO, dim);
            hint(ui, full, tr(self.lang, Text::AreaDragToChoose));
            return;
        };

        // Cuatro rectángulos alrededor dejan el área elegida "transparente".
        p.rect_filled(
            Rect::from_min_max(full.min, pos2(full.max.x, sel.min.y)),
            Rounding::ZERO,
            dim,
        );
        p.rect_filled(
            Rect::from_min_max(pos2(full.min.x, sel.max.y), full.max),
            Rounding::ZERO,
            dim,
        );
        p.rect_filled(
            Rect::from_min_max(pos2(full.min.x, sel.min.y), pos2(sel.min.x, sel.max.y)),
            Rounding::ZERO,
            dim,
        );
        p.rect_filled(
            Rect::from_min_max(pos2(sel.max.x, sel.min.y), pos2(full.max.x, sel.max.y)),
            Rounding::ZERO,
            dim,
        );

        let valid = geometry::is_valid(sel);
        let border = if valid { Color32::WHITE } else { theme::ACCENT };
        p.rect_stroke(sel, Rounding::ZERO, Stroke::new(1.5_f32, border));

        // Etiqueta con las dimensiones, pegada a la esquina superior izquierda.
        let label = format!("{} × {}", sel.width().round(), sel.height().round());
        let galley = p.layout_no_wrap(label.clone(), FontId::proportional(12.0), Color32::WHITE);
        let size = galley.size() + vec2(14.0, 8.0);
        let mut at = sel.left_top() - vec2(0.0, size.y + 6.0);
        if at.y < full.top() + 4.0 {
            at.y = sel.top() + 6.0; // no hay lugar arriba: la ponemos adentro
            at.x = sel.left() + 6.0;
        }
        let pill = Rect::from_min_size(at, size);
        p.rect_filled(pill, Rounding::same(6.0), Color32::from_black_alpha(200));
        p.text(
            pill.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            Color32::WHITE,
        );

        hint(
            ui,
            full,
            if valid {
                tr(self.lang, Text::AreaConfirmHint)
            } else {
                tr(self.lang, Text::AreaTooSmall)
            },
        );
    }
}

fn hint(ui: &egui::Ui, full: Rect, text: &str) {
    let p = ui.painter();
    let galley = p.layout_no_wrap(text.to_owned(), FontId::proportional(13.0), Color32::WHITE);
    let size = galley.size() + vec2(24.0, 14.0);
    let pill = Rect::from_center_size(pos2(full.center().x, full.top() + 56.0), size);
    p.rect_filled(
        pill,
        Rounding::same(size.y / 2.0),
        Color32::from_black_alpha(190),
    );
    p.text(
        pill.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(13.0),
        Color32::WHITE,
    );
}

/// Barra flotante junto al área: cancelar (✕) y grabar. Es la forma VISIBLE de
/// confirmar; Enter y doble clic quedan como atajos.
fn toolbar(ui: &egui::Ui, full: Rect, sel: Rect, lang: Lang) -> ToolbarAction {
    const GAP: f32 = 12.0;
    let size = vec2(206.0, 48.0);

    // Preferimos abajo del área; si no entra, arriba; si tampoco, adentro.
    let mut pos = pos2(sel.center().x - size.x / 2.0, sel.bottom() + GAP);
    if pos.y + size.y > full.bottom() - 8.0 {
        pos.y = sel.top() - GAP - size.y;
    }
    if pos.y < full.top() + 8.0 {
        pos.y = sel.bottom() - size.y - GAP;
    }
    pos.x = pos.x.clamp(
        full.left() + 8.0,
        (full.right() - size.x - 8.0).max(full.left() + 8.0),
    );
    let bar = Rect::from_min_size(pos, size);

    let cancel_rect = Rect::from_min_size(bar.left_top() + vec2(8.0, 8.0), vec2(32.0, 32.0));
    let record_rect = Rect::from_min_max(
        pos2(cancel_rect.right() + 8.0, bar.top() + 8.0),
        bar.right_bottom() - vec2(8.0, 8.0),
    );

    // Después del área completa: al ser el widget más reciente, gana el clic.
    let cancel = ui.interact(cancel_rect, ui.id().with("sel-cancel"), Sense::click());
    let record = ui.interact(record_rect, ui.id().with("sel-record"), Sense::click());

    let p = ui.painter();
    p.rect_filled(bar, Rounding::same(14.0), Color32::from_black_alpha(225));

    let cancel_fill = if cancel.hovered() {
        theme::SURFACE_ACTIVE
    } else {
        theme::SURFACE_HOVER
    };
    p.circle_filled(cancel_rect.center(), 16.0, cancel_fill);
    widgets::draw_icon(p, Icon::Close, cancel_rect.center(), 7.0, Color32::WHITE);

    let record_fill = if record.hovered() {
        theme::ACCENT_HOVER
    } else {
        theme::ACCENT
    };
    p.rect_filled(record_rect, Rounding::same(10.0), record_fill);
    widgets::record_label(p, record_rect, tr(lang, Text::Record), 14.0);

    if cancel.hovered() || record.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    if record.clicked() {
        ToolbarAction::Confirm
    } else if cancel.clicked() {
        ToolbarAction::Cancel
    } else {
        ToolbarAction::None
    }
}
