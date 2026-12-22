//! Widgets propios. Los íconos se DIBUJAN con formas: las fuentes por defecto
//! de egui no traen glifos como ⏸ ● ■ y mostrarían cuadraditos.

use eframe::egui::{
    pos2, vec2, Align2, Color32, CursorIcon, FontId, Painter, Pos2, Rect, Response, Rounding,
    Sense, Shape, Stroke, Ui,
};

use crate::theme;

#[derive(Clone, Copy)]
pub enum Icon {
    Pause,
    Play,
    Stop,
    Close,
    Screen,
    Window,
    Area,
    Speaker,
    Mic,
    Camera,
}

/// Selector de opción exclusiva (estilo "segmented control"), con ícono.
pub fn chip(ui: &mut Ui, icon: Icon, label: &str, selected: bool, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    let fill = if selected {
        theme::SURFACE_ACTIVE
    } else if resp.hovered() {
        theme::SURFACE_HOVER
    } else {
        theme::SURFACE
    };
    let color = if selected { theme::TEXT } else { theme::MUTED };
    ui.painter().rect_filled(rect, Rounding::same(9.0), fill);
    icon_with_label(ui.painter(), rect, icon, label, color, color);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Opción exclusiva compacta, solo texto (para filas de valores cortos como el retraso).
pub fn pill(ui: &mut Ui, label: &str, selected: bool, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    let fill = if selected {
        theme::SURFACE_ACTIVE
    } else if resp.hovered() {
        theme::SURFACE_HOVER
    } else {
        theme::SURFACE
    };
    let color = if selected { theme::TEXT } else { theme::MUTED };
    ui.painter().rect_filled(rect, Rounding::same(8.0), fill);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(12.0),
        color,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Interruptor con ícono: verde = activo, apagado = gris.
pub fn toggle(ui: &mut Ui, icon: Icon, label: &str, on: bool, width: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    let fill = if resp.hovered() {
        theme::SURFACE_HOVER
    } else {
        theme::SURFACE
    };
    ui.painter().rect_filled(rect, Rounding::same(9.0), fill);

    let icon_color = if on {
        theme::OK
    } else {
        Color32::from_rgb(0x5A, 0x5F, 0x6A)
    };
    let text_color = if on { theme::TEXT } else { theme::MUTED };
    icon_with_label(ui.painter(), rect, icon, label, icon_color, text_color);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Ícono + texto centrados como un solo bloque dentro de `rect`.
fn icon_with_label(
    p: &Painter,
    rect: Rect,
    icon: Icon,
    label: &str,
    icon_color: Color32,
    text_color: Color32,
) {
    const ICON_R: f32 = 8.0;
    const GAP: f32 = 8.0;
    let galley = p.layout_no_wrap(label.to_owned(), FontId::proportional(13.0), text_color);
    let total = ICON_R * 2.0 + GAP + galley.size().x;
    let left = rect.center().x - total / 2.0;

    draw_icon(
        p,
        icon,
        pos2(left + ICON_R, rect.center().y),
        ICON_R,
        icon_color,
    );
    p.text(
        pos2(left + ICON_R * 2.0 + GAP, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        text_color,
    );
}

/// Botón principal de grabar: pastilla roja ancha con punto blanco.
pub fn record_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let width = ui.available_width();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 46.0), sense);

    let fill = match (enabled, resp.hovered()) {
        (false, _) => Color32::from_rgb(0x5A, 0x2E, 0x33),
        (true, true) => theme::ACCENT_HOVER,
        (true, false) => theme::ACCENT,
    };
    ui.painter().rect_filled(rect, Rounding::same(12.0), fill);
    record_label(ui.painter(), rect, label, 15.0);

    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Punto blanco + texto, centrados en `rect`. Lo usan el botón del panel y el
/// de la barra flotante del selector.
pub fn record_label(p: &Painter, rect: Rect, label: &str, size: f32) {
    let galley = p.layout_no_wrap(label.to_owned(), FontId::proportional(size), Color32::WHITE);
    let total = 12.0 + 10.0 + galley.size().x;
    let left = rect.center().x - total / 2.0;
    p.circle_filled(pos2(left + 6.0, rect.center().y), 6.0, Color32::WHITE);
    p.text(
        pos2(left + 22.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(size),
        Color32::WHITE,
    );
}

/// Botón circular con ícono dibujado.
pub fn round_button(ui: &mut Ui, icon: Icon, diameter: f32, accent: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(diameter, diameter), Sense::click());
    let fill = match (accent, resp.hovered()) {
        (true, true) => theme::ACCENT_HOVER,
        (true, false) => theme::ACCENT,
        (false, true) => theme::SURFACE_ACTIVE,
        (false, false) => theme::SURFACE_HOVER,
    };
    ui.painter()
        .circle_filled(rect.center(), diameter / 2.0, fill);
    draw_icon(
        ui.painter(),
        icon,
        rect.center(),
        diameter * 0.34,
        Color32::WHITE,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Dibuja `icon` centrado en `c`; `r` es el radio (el ícono mide ~2r).
pub fn draw_icon(p: &Painter, icon: Icon, c: Pos2, r: f32, color: Color32) {
    let line = Stroke::new(1.6_f32, color);
    match icon {
        Icon::Pause => {
            let bar = vec2(r * 0.55, r * 2.0);
            for dx in [-r * 0.55, r * 0.55] {
                p.rect_filled(
                    Rect::from_center_size(c + vec2(dx, 0.0), bar),
                    Rounding::same(1.5),
                    color,
                );
            }
        }
        Icon::Play => {
            let pts = vec![
                c + vec2(-r * 0.7, -r),
                c + vec2(-r * 0.7, r),
                c + vec2(r * 0.95, 0.0),
            ];
            p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Stop => {
            p.rect_filled(
                Rect::from_center_size(c, vec2(r * 1.7, r * 1.7)),
                Rounding::same(2.5),
                color,
            );
        }
        Icon::Close => {
            let d = r * 0.75;
            let s = Stroke::new(1.9_f32, color);
            p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], s);
            p.line_segment([c + vec2(-d, d), c + vec2(d, -d)], s);
        }
        Icon::Screen => {
            let body = Rect::from_center_size(c + vec2(0.0, -r * 0.2), vec2(r * 2.0, r * 1.35));
            p.rect_stroke(body, Rounding::same(2.0), line);
            let foot = body.bottom() + r * 0.45;
            p.line_segment([pos2(c.x, body.bottom()), pos2(c.x, foot)], line);
            p.line_segment([pos2(c.x - r * 0.5, foot), pos2(c.x + r * 0.5, foot)], line);
        }
        Icon::Window => {
            // Ventana con barra de título.
            let body = Rect::from_center_size(c, vec2(r * 2.0, r * 1.6));
            p.rect_stroke(body, Rounding::same(2.5), line);
            let bar_y = body.top() + r * 0.5;
            p.line_segment([pos2(body.left(), bar_y), pos2(body.right(), bar_y)], line);
        }
        Icon::Area => {
            // Cuatro esquinas, como el recorte de una foto.
            let half = r * 0.95;
            let len = r * 0.6;
            for (sx, sy) in [(-1.0_f32, -1.0_f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let corner = c + vec2(sx * half, sy * half);
                p.line_segment([corner, corner + vec2(-sx * len, 0.0)], line);
                p.line_segment([corner, corner + vec2(0.0, -sy * len)], line);
            }
        }
        Icon::Speaker => {
            let body = Rect::from_min_max(c + vec2(-r, -r * 0.35), c + vec2(-r * 0.4, r * 0.35));
            p.rect_filled(body, Rounding::same(1.0), color);
            let cone = vec![
                c + vec2(-r * 0.4, -r * 0.35),
                c + vec2(r * 0.15, -r * 0.9),
                c + vec2(r * 0.15, r * 0.9),
                c + vec2(-r * 0.4, r * 0.35),
            ];
            p.add(Shape::convex_polygon(cone, color, Stroke::NONE));
            for radius in [r * 0.55, r * 0.95] {
                let pts = arc(c + vec2(r * 0.15, 0.0), radius, -0.7, 0.7, 8);
                p.add(Shape::line(pts, line));
            }
        }
        Icon::Camera => {
            // Cuerpo + visor superior + lente.
            let body = Rect::from_center_size(c + vec2(0.0, r * 0.1), vec2(r * 2.1, r * 1.5));
            p.rect_stroke(body, Rounding::same(2.5), line);
            let bump = Rect::from_min_max(
                pos2(c.x - r * 0.55, body.top() - r * 0.3),
                pos2(c.x + r * 0.15, body.top()),
            );
            p.rect_filled(bump, Rounding::same(1.5), color);
            p.circle_stroke(c + vec2(0.0, r * 0.1), r * 0.45, line);
        }
        Icon::Mic => {
            let cap = Rect::from_center_size(c + vec2(0.0, -r * 0.35), vec2(r * 0.95, r * 1.45));
            p.rect_filled(cap, Rounding::same(r * 0.47), color);
            // U de soporte + pie.
            let pts = arc(
                c + vec2(0.0, -r * 0.1),
                r * 0.8,
                0.0,
                std::f32::consts::PI,
                12,
            );
            p.add(Shape::line(pts, line));
            p.line_segment([c + vec2(0.0, r * 0.7), c + vec2(0.0, r * 1.05)], line);
            p.line_segment(
                [c + vec2(-r * 0.4, r * 1.05), c + vec2(r * 0.4, r * 1.05)],
                line,
            );
        }
    }
}

/// Puntos de un arco de circunferencia (ángulos en radianes, eje Y hacia abajo).
fn arc(center: Pos2, radius: f32, from: f32, to: f32, steps: usize) -> Vec<Pos2> {
    (0..=steps)
        .map(|i| {
            let t = from + (to - from) * (i as f32 / steps as f32);
            center + vec2(t.cos(), t.sin()) * radius
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_endpoints_match_the_angles() {
        let pts = arc(pos2(10.0, 10.0), 4.0, 0.0, std::f32::consts::PI, 8);
        assert_eq!(pts.len(), 9);
        assert!((pts[0].x - 14.0).abs() < 1e-4 && (pts[0].y - 10.0).abs() < 1e-4);
        assert!((pts[8].x - 6.0).abs() < 1e-4);
    }

    #[test]
    fn arc_bottom_half_points_down() {
        // En pantalla Y crece hacia abajo: la mitad inferior tiene y > centro.
        let pts = arc(pos2(0.0, 0.0), 5.0, 0.0, std::f32::consts::PI, 4);
        assert!(pts[2].y > 4.9);
    }
}
