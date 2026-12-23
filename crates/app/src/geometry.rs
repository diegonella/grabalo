//! Geometría del selector de área, sin dependencias de UI en vivo (testeable).
//!
//! Tres espacios de coordenadas, todos en puntos lógicos con el eje Y hacia abajo:
//!   * local   : dentro de la ventana overlay (0,0 = su esquina superior izquierda)
//!   * global  : pantalla completa (0,0 = esquina del display principal)
//!   * display : relativo al display capturado: lo que espera `sourceRect` de SCK

use eframe::egui::{Pos2, Rect, Vec2};
use grabalo_core::ports::Rect as AreaRect;

/// Lado mínimo aceptable. Por debajo es casi seguro un clic accidental.
pub const MIN_SIDE: f32 = 32.0;

pub fn is_valid(rect: Rect) -> bool {
    rect.width() >= MIN_SIDE && rect.height() >= MIN_SIDE
}

/// Posición guardada de una ventana flotante, o `default` si no hay o quedó
/// claramente fuera de la pantalla (por ejemplo, en un monitor externo que ya
/// no está conectado).
///
/// Con varios monitores las coordenadas pueden ser negativas o pasar del ancho
/// de uno solo, así que NO se recorta a la pantalla actual: solo se descarta lo
/// claramente ajeno (a más de dos pantallas de distancia).
pub fn saved_or_default(saved: Option<(i32, i32)>, monitor: Option<Vec2>, default: Pos2) -> Pos2 {
    let Some((x, y)) = saved else { return default };
    let (x, y) = (x as f32, y as f32);
    let plausible =
        monitor.is_none_or(|m| x > -m.x * 2.0 && x < m.x * 2.0 && y > -m.y * 2.0 && y < m.y * 2.0);
    if plausible {
        Pos2::new(x, y)
    } else {
        default
    }
}

/// Pasa un rectángulo local del overlay al espacio del display.
///
/// `window_origin`: esquina superior izquierda REAL del overlay en coordenadas
/// globales (la que informa el sistema, no la que pedimos: macOS puede
/// desplazarla, por ejemplo por la barra de menú).
/// `display_origin`: origen del display capturado en coordenadas globales.
pub fn to_display_space(local: Rect, window_origin: Pos2, display_origin: Pos2) -> AreaRect {
    let r = local.translate(window_origin - display_origin);
    AreaRect {
        x: f64::from(r.min.x.round()),
        y: f64::from(r.min.y.round()),
        width: f64::from(r.width().round()),
        height: f64::from(r.height().round()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), vec2(w, h))
    }

    #[test]
    fn rejects_tiny_selections() {
        assert!(!is_valid(rect(0.0, 0.0, 10.0, 200.0)));
        assert!(!is_valid(rect(0.0, 0.0, 200.0, 31.0)));
        assert!(is_valid(rect(0.0, 0.0, 32.0, 32.0)));
    }

    #[test]
    fn aligned_overlay_keeps_coordinates() {
        let r = to_display_space(
            rect(100.0, 50.0, 400.0, 300.0),
            pos2(0.0, 0.0),
            pos2(0.0, 0.0),
        );
        assert_eq!((r.x, r.y, r.width, r.height), (100.0, 50.0, 400.0, 300.0));
    }

    #[test]
    fn overlay_shifted_by_menu_bar_is_compensated() {
        // macOS puso la ventana 37pt más abajo que el origen del display.
        let r = to_display_space(
            rect(100.0, 50.0, 400.0, 300.0),
            pos2(0.0, 37.0),
            pos2(0.0, 0.0),
        );
        assert_eq!(r.y, 87.0);
        assert_eq!(r.x, 100.0);
    }

    #[test]
    fn secondary_display_origin_is_subtracted() {
        // Display secundario a la derecha del principal (origen x=1512).
        let r = to_display_space(
            rect(10.0, 20.0, 300.0, 200.0),
            pos2(1512.0, 0.0),
            pos2(1512.0, 0.0),
        );
        assert_eq!((r.x, r.y), (10.0, 20.0));

        // Y si el overlay está en un display distinto al capturado, se nota.
        let r = to_display_space(
            rect(10.0, 20.0, 300.0, 200.0),
            pos2(1512.0, 0.0),
            pos2(0.0, 0.0),
        );
        assert_eq!(r.x, 1522.0);
    }

    #[test]
    fn fractional_points_round_to_whole_points() {
        let r = to_display_space(rect(10.4, 20.6, 99.5, 50.2), pos2(0.0, 0.0), pos2(0.0, 0.0));
        assert_eq!((r.x, r.y), (10.0, 21.0));
        assert_eq!(r.height, 50.0);
    }
}
