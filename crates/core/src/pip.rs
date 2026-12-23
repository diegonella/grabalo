//! Webcam en picture-in-picture: modelo y geometría, sin tocar la cámara.
//!
//! Todo está en **píxeles del frame grabado, con el origen arriba a la
//! izquierda**. El adapter de macOS convierte al sistema de coordenadas que
//! necesite (Core Image usa origen abajo-izquierda).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipShape {
    #[default]
    Circle,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl PipSize {
    /// Lado del PiP como fracción del lado MÁS CORTO del frame. Se mide contra
    /// el lado corto para que en áreas verticales no se coma toda la imagen.
    pub fn fraction(self) -> f64 {
        match self {
            PipSize::Small => 0.16,
            PipSize::Medium => 0.24,
            PipSize::Large => 0.32,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WebcamSettings {
    pub enabled: bool,
    pub shape: PipShape,
    pub corner: PipCorner,
    pub size: PipSize,
    /// Tamaño libre, en % del lado corto del video. Si está, manda sobre `size`;
    /// `None` = usar el preset. Así los archivos viejos conservan su elección.
    pub size_pct: Option<u8>,
    /// Muestra una vista previa flotante de la cámara mientras se graba (no sale
    /// en el video). Opcional: por defecto apagada.
    pub float_preview: bool,
    /// Dónde dejó el usuario la vista previa flotante: esquina superior izquierda
    /// de la ventana, en puntos de pantalla.
    pub float_pos: Option<(i32, i32)>,
    /// `None` = la cámara predeterminada del sistema.
    pub device_id: Option<String>,
}

/// Límites del tamaño libre, en % del lado corto del video. Por debajo la cara
/// no se distingue; por encima el PiP tapa casi toda la grabación.
pub const SIZE_PCT_MIN: u8 = 10;
pub const SIZE_PCT_MAX: u8 = 45;

impl WebcamSettings {
    /// Tamaño efectivo, en % del lado corto (acotado a los límites).
    pub fn size_percent(&self) -> u8 {
        self.size_pct
            .unwrap_or_else(|| (self.size.fraction() * 100.0).round() as u8)
            .clamp(SIZE_PCT_MIN, SIZE_PCT_MAX)
    }

    /// Lado del PiP como fracción del lado corto, listo para `pip_rect_fraction`.
    pub fn fraction(&self) -> f64 {
        f64::from(self.size_percent()) / 100.0
    }
}

/// Cuadrado donde se dibuja la cámara.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PipRect {
    pub x: u32,
    pub y: u32,
    pub side: u32,
}

/// Lado mínimo: por debajo la cara deja de distinguirse.
const MIN_SIDE: u32 = 16;

/// Dónde cae el PiP dentro de un frame de `frame_w × frame_h`.
///
/// Garantías (cubiertas por tests de propiedad): el cuadrado siempre queda
/// dentro del frame, el lado es par (los encoders lo prefieren) y el margen
/// respecto del borde es proporcional al tamaño.
pub fn pip_rect(frame_w: u32, frame_h: u32, corner: PipCorner, size: PipSize) -> PipRect {
    pip_rect_fraction(frame_w, frame_h, corner, size.fraction())
}

/// Igual que [`pip_rect`] pero con el lado como fracción libre del lado corto.
pub fn pip_rect_fraction(frame_w: u32, frame_h: u32, corner: PipCorner, fraction: f64) -> PipRect {
    let short = frame_w.min(frame_h);
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.24
    };

    let mut side = ((f64::from(short) * fraction).round() as u32).max(MIN_SIDE);
    let mut margin = (f64::from(short) * 0.03).round().max(4.0) as u32;

    // Frame diminuto: achicamos hasta que entre con su margen.
    if side + 2 * margin > short {
        margin = margin.min(short / 8);
        side = short.saturating_sub(2 * margin).max(1);
    }
    side &= !1; // par
    let side = side.max(1);

    let x = match corner {
        PipCorner::TopLeft | PipCorner::BottomLeft => margin,
        PipCorner::TopRight | PipCorner::BottomRight => frame_w.saturating_sub(side + margin),
    };
    let y = match corner {
        PipCorner::TopLeft | PipCorner::TopRight => margin,
        PipCorner::BottomLeft | PipCorner::BottomRight => frame_h.saturating_sub(side + margin),
    };
    PipRect { x, y, side }
}

/// Recorte cuadrado centrado de una imagen `w × h` (la cámara suele ser 16:9
/// y el PiP es cuadrado o circular). Devuelve `(x, y, lado)`.
pub fn center_square_crop(w: u32, h: u32) -> (u32, u32, u32) {
    let side = w.min(h);
    ((w - side) / 2, (h - side) / 2, side)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORNERS: [PipCorner; 4] = [
        PipCorner::TopLeft,
        PipCorner::TopRight,
        PipCorner::BottomLeft,
        PipCorner::BottomRight,
    ];
    const SIZES: [PipSize; 3] = [PipSize::Small, PipSize::Medium, PipSize::Large];

    #[test]
    fn corners_land_where_their_names_say() {
        let (w, h) = (1920, 1080);
        let tl = pip_rect(w, h, PipCorner::TopLeft, PipSize::Medium);
        let tr = pip_rect(w, h, PipCorner::TopRight, PipSize::Medium);
        let bl = pip_rect(w, h, PipCorner::BottomLeft, PipSize::Medium);
        let br = pip_rect(w, h, PipCorner::BottomRight, PipSize::Medium);

        assert!(tl.x < w / 2 && tl.y < h / 2);
        assert!(tr.x > w / 2 && tr.y < h / 2);
        assert!(bl.x < w / 2 && bl.y > h / 2);
        assert!(br.x > w / 2 && br.y > h / 2);
        // Simetría: mismos márgenes a ambos lados.
        assert_eq!(tl.x, h - (bl.y + bl.side));
        assert_eq!(tr.x + tr.side + tl.x, w);
    }

    #[test]
    fn rect_always_fits_inside_the_frame() {
        // Propiedad: para cualquier tamaño razonable de frame, esquina y tamaño.
        let dims = [
            (3024, 1964),
            (1920, 1080),
            (1080, 1920),
            (640, 480),
            (320, 200),
            (200, 800),
            (120, 90),
            (64, 64),
            (33, 31),
            (17, 17),
        ];
        for (w, h) in dims {
            for c in CORNERS {
                for s in SIZES {
                    let r = pip_rect(w, h, c, s);
                    assert!(r.side >= 1, "{w}x{h} {c:?} {s:?}: lado 0");
                    assert!(
                        r.x + r.side <= w,
                        "{w}x{h} {c:?} {s:?}: se sale en x: {r:?}"
                    );
                    assert!(
                        r.y + r.side <= h,
                        "{w}x{h} {c:?} {s:?}: se sale en y: {r:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn side_is_even_and_scales_with_the_short_edge() {
        for s in SIZES {
            let r = pip_rect(1920, 1080, PipCorner::BottomRight, s);
            assert_eq!(r.side % 2, 0);
        }
        let small = pip_rect(1920, 1080, PipCorner::TopLeft, PipSize::Small).side;
        let large = pip_rect(1920, 1080, PipCorner::TopLeft, PipSize::Large).side;
        assert!(small < large);
    }

    #[test]
    fn tall_area_is_measured_against_its_short_side() {
        // Un área vertical 400x1200: el PiP no puede ser más ancho que el frame.
        let r = pip_rect(400, 1200, PipCorner::BottomRight, PipSize::Large);
        assert!(r.side <= 400);
        assert!(r.side >= 100, "demasiado chico para verse: {r:?}");
    }

    #[test]
    fn center_crop_is_square_and_centered() {
        assert_eq!(center_square_crop(1920, 1080), (420, 0, 1080));
        assert_eq!(center_square_crop(1080, 1920), (0, 420, 1080));
        assert_eq!(center_square_crop(500, 500), (0, 0, 500));
    }

    #[test]
    fn presets_report_their_percentage_and_free_size_wins() {
        let mut w = WebcamSettings::default();
        assert_eq!(w.size_percent(), 24); // Media
        w.size = PipSize::Large;
        assert_eq!(w.size_percent(), 32);
        w.size_pct = Some(18);
        assert_eq!(w.size_percent(), 18);
        assert!((w.fraction() - 0.18).abs() < 1e-9);
    }

    #[test]
    fn free_size_is_clamped_to_sane_limits() {
        let w = WebcamSettings {
            size_pct: Some(0),
            ..Default::default()
        };
        assert_eq!(w.size_percent(), SIZE_PCT_MIN);
        let w = WebcamSettings {
            size_pct: Some(255),
            ..Default::default()
        };
        assert_eq!(w.size_percent(), SIZE_PCT_MAX);
    }

    #[test]
    fn a_larger_fraction_gives_a_larger_rect_that_still_fits() {
        let (w, h) = (1920, 1080);
        let mut last = 0;
        for pct in SIZE_PCT_MIN..=SIZE_PCT_MAX {
            let r = pip_rect_fraction(w, h, PipCorner::BottomRight, f64::from(pct) / 100.0);
            assert!(r.side >= last, "el lado no puede achicarse al subir el %");
            assert!(r.x + r.side <= w && r.y + r.side <= h);
            last = r.side;
        }
        // Valores absurdos no rompen nada.
        for f in [f64::NAN, f64::INFINITY, -1.0, 9.0] {
            let r = pip_rect_fraction(w, h, PipCorner::TopLeft, f);
            assert!(r.side >= 1 && r.x + r.side <= w && r.y + r.side <= h);
        }
    }

    #[test]
    fn preset_rect_matches_the_equivalent_free_fraction() {
        for s in SIZES {
            assert_eq!(
                pip_rect(1920, 1080, PipCorner::BottomLeft, s),
                pip_rect_fraction(1920, 1080, PipCorner::BottomLeft, s.fraction())
            );
        }
    }

    #[test]
    fn webcam_is_off_by_default() {
        assert!(!WebcamSettings::default().enabled);
    }
}
