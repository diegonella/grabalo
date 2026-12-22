//! Composición del picture-in-picture sobre un frame de pantalla.
//!
//! Rust puro sobre buffers BGRA de 8 bits (el formato nativo de
//! ScreenCaptureKit y de `AVCaptureVideoDataOutput` configurado en BGRA).
//! Como no conoce a macOS, se prueba con imágenes sintéticas.
//!
//! Solo se tocan los píxeles del cuadrado del PiP: en un frame Retina
//! (6 millones de píxeles) eso es una fracción mínima del trabajo.

use crate::pip::{center_square_crop, PipRect, PipShape};

/// Vista de solo lectura de un frame BGRA.
#[derive(Debug, Clone, Copy)]
pub struct FrameRef<'a> {
    pub data: &'a [u8],
    pub width: u32,
    pub height: u32,
    /// Bytes por fila. Puede ser mayor que `width * 4` (relleno de alineación).
    pub stride: usize,
}

/// Vista mutable de un frame BGRA.
#[derive(Debug)]
pub struct FrameMut<'a> {
    pub data: &'a mut [u8],
    pub width: u32,
    pub height: u32,
    pub stride: usize,
}

impl FrameRef<'_> {
    /// `true` si las dimensiones y el stride caben en `data`. Se valida antes
    /// de indexar para que un buffer mal armado no produzca un panic en pleno
    /// hilo de captura.
    fn is_consistent(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.stride >= self.width as usize * 4
            && self.data.len() >= self.stride * (self.height as usize - 1) + self.width as usize * 4
    }

    #[inline]
    fn px(&self, x: u32, y: u32) -> [f32; 3] {
        let i = y as usize * self.stride + x as usize * 4;
        [
            f32::from(self.data[i]),
            f32::from(self.data[i + 1]),
            f32::from(self.data[i + 2]),
        ]
    }

    /// Muestreo bilineal en coordenadas continuas (el centro del píxel (0,0) es (0,0)).
    #[inline]
    fn bilinear(&self, fx: f32, fy: f32, max_x: u32, max_y: u32) -> [f32; 3] {
        let fx = fx.clamp(0.0, max_x as f32);
        let fy = fy.clamp(0.0, max_y as f32);
        let (x0, y0) = (fx.floor() as u32, fy.floor() as u32);
        let (x1, y1) = ((x0 + 1).min(max_x), (y0 + 1).min(max_y));
        let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);

        let (a, b) = (self.px(x0, y0), self.px(x1, y0));
        let (c, d) = (self.px(x0, y1), self.px(x1, y1));
        let mut out = [0.0; 3];
        for k in 0..3 {
            let top = a[k] + (b[k] - a[k]) * tx;
            let bottom = c[k] + (d[k] - c[k]) * tx;
            out[k] = top + (bottom - top) * ty;
        }
        out
    }
}

/// Dibuja `camera` dentro de `rect` sobre `screen`.
///
/// - La cámara se recorta a un cuadrado centrado (suelen ser 16:9).
/// - Con `PipShape::Circle` el borde se suaviza ~1 px para que no se vea serrucho.
/// - Si `rect` se sale del frame se recorta; si algún buffer es inconsistente
///   no hace nada (mejor un frame sin PiP que tirar la grabación).
///
/// Devuelve `true` si dibujó algo.
pub fn blit_pip(
    screen: &mut FrameMut<'_>,
    camera: &FrameRef<'_>,
    rect: PipRect,
    shape: PipShape,
) -> bool {
    let screen_ok = screen.width > 0
        && screen.height > 0
        && screen.stride >= screen.width as usize * 4
        && screen.data.len()
            >= screen.stride * (screen.height as usize - 1) + screen.width as usize * 4;
    if !screen_ok || !camera.is_consistent() || rect.side == 0 {
        return false;
    }

    let (crop_x, crop_y, crop_side) = center_square_crop(camera.width, camera.height);
    let scale = crop_side as f32 / rect.side as f32;
    let (max_x, max_y) = (camera.width - 1, camera.height - 1);
    let radius = rect.side as f32 / 2.0;
    let mut drew = false;

    let y_end = (rect.y + rect.side).min(screen.height);
    let x_end = (rect.x + rect.side).min(screen.width);

    for y in rect.y..y_end {
        let local_y = (y - rect.y) as f32 + 0.5;
        let src_y = crop_y as f32 + local_y * scale - 0.5;

        for x in rect.x..x_end {
            let local_x = (x - rect.x) as f32 + 0.5;

            let coverage = match shape {
                PipShape::Square => 1.0,
                PipShape::Circle => {
                    let (dx, dy) = (local_x - radius, local_y - radius);
                    let dist = (dx * dx + dy * dy).sqrt();
                    (radius - dist + 0.5).clamp(0.0, 1.0)
                }
            };
            if coverage <= 0.0 {
                continue;
            }

            let src_x = crop_x as f32 + local_x * scale - 0.5;
            let color = camera.bilinear(src_x, src_y, max_x, max_y);

            let i = y as usize * screen.stride + x as usize * 4;
            for (k, c) in color.iter().enumerate() {
                let under = f32::from(screen.data[i + k]);
                screen.data[i + k] = (c * coverage + under * (1.0 - coverage)).round() as u8;
            }
            screen.data[i + 3] = 255;
            drew = true;
        }
    }
    drew
}

/// Reduce el recorte cuadrado de la cámara a `side × side` y lo devuelve en
/// **RGBA** (para texturas de la interfaz). Mismo recorte que usa el PiP, así
/// la vista previa muestra exactamente lo que va a quedar grabado.
pub fn preview_rgba(camera: &FrameRef<'_>, side: u32) -> Option<Vec<u8>> {
    if side == 0 || !camera.is_consistent() {
        return None;
    }
    let (crop_x, crop_y, crop_side) = center_square_crop(camera.width, camera.height);
    let scale = crop_side as f32 / side as f32;
    let (max_x, max_y) = (camera.width - 1, camera.height - 1);

    let mut out = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        let src_y = crop_y as f32 + (y as f32 + 0.5) * scale - 0.5;
        for x in 0..side {
            let src_x = crop_x as f32 + (x as f32 + 0.5) * scale - 0.5;
            let [b, g, r] = camera.bilinear(src_x, src_y, max_x, max_y);
            out.extend_from_slice(&[r.round() as u8, g.round() as u8, b.round() as u8, 255]);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: [u8; 4] = [0, 0, 0, 255];

    fn solid(w: u32, h: u32, bgra: [u8; 4]) -> Vec<u8> {
        bgra.iter()
            .copied()
            .cycle()
            .take((w * h * 4) as usize)
            .collect()
    }

    fn pixel(data: &[u8], stride: usize, x: u32, y: u32) -> [u8; 4] {
        let i = y as usize * stride + x as usize * 4;
        [data[i], data[i + 1], data[i + 2], data[i + 3]]
    }

    fn screen(data: &mut [u8], w: u32, h: u32) -> FrameMut<'_> {
        FrameMut {
            data,
            width: w,
            height: h,
            stride: w as usize * 4,
        }
    }

    fn cam(data: &[u8], w: u32, h: u32) -> FrameRef<'_> {
        FrameRef {
            data,
            width: w,
            height: h,
            stride: w as usize * 4,
        }
    }

    const BLUE: [u8; 4] = [255, 0, 0, 255]; // BGRA

    #[test]
    fn square_pip_paints_only_its_rect() {
        let mut buf = solid(20, 20, BLACK);
        let camera = solid(8, 8, BLUE);
        let rect = PipRect {
            x: 10,
            y: 10,
            side: 6,
        };

        assert!(blit_pip(
            &mut screen(&mut buf, 20, 20),
            &cam(&camera, 8, 8),
            rect,
            PipShape::Square
        ));

        assert_eq!(pixel(&buf, 80, 12, 12), BLUE);
        assert_eq!(pixel(&buf, 80, 10, 10), BLUE); // esquina del cuadrado
        assert_eq!(pixel(&buf, 80, 15, 15), BLUE);
        assert_eq!(pixel(&buf, 80, 9, 9), BLACK); // justo afuera
        assert_eq!(pixel(&buf, 80, 16, 16), BLACK);
        assert_eq!(pixel(&buf, 80, 0, 0), BLACK);
    }

    #[test]
    fn circle_pip_keeps_the_corners_of_its_rect_untouched() {
        let mut buf = solid(60, 60, BLACK);
        let camera = solid(40, 40, BLUE);
        let rect = PipRect {
            x: 10,
            y: 10,
            side: 40,
        };

        blit_pip(
            &mut screen(&mut buf, 60, 60),
            &cam(&camera, 40, 40),
            rect,
            PipShape::Circle,
        );

        assert_eq!(pixel(&buf, 240, 30, 30), BLUE, "el centro se pinta");
        assert_eq!(
            pixel(&buf, 240, 10, 10),
            BLACK,
            "la esquina del cuadrado queda afuera del círculo"
        );
        assert_eq!(pixel(&buf, 240, 49, 10), BLACK);
        assert_eq!(pixel(&buf, 240, 10, 49), BLACK);
        assert_eq!(pixel(&buf, 240, 49, 49), BLACK);
        // Medio del borde izquierdo: pintado (está sobre el círculo).
        assert_eq!(pixel(&buf, 240, 11, 30)[0], 255);
    }

    #[test]
    fn circle_edge_is_antialiased() {
        let mut buf = solid(60, 60, BLACK);
        let camera = solid(40, 40, BLUE);
        let rect = PipRect {
            x: 10,
            y: 10,
            side: 40,
        };
        blit_pip(
            &mut screen(&mut buf, 60, 60),
            &cam(&camera, 40, 40),
            rect,
            PipShape::Circle,
        );

        // Algún píxel del borde tiene que ser intermedio (ni negro ni azul puro).
        let blended = (0..60u32)
            .flat_map(|y| (0..60u32).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let b = pixel(&buf, 240, x, y)[0];
                b > 0 && b < 255
            })
            .count();
        assert!(
            blended > 20,
            "se esperaba un borde suavizado, hubo {blended} px intermedios"
        );
    }

    #[test]
    fn wide_camera_is_cropped_to_its_center() {
        // 8x4: mitad izquierda roja, mitad derecha verde. El recorte cuadrado
        // central (cols 2..6) deja 2 columnas rojas y 2 verdes.
        let (w, h) = (8u32, 4u32);
        let mut camera = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let (b, g, r) = if x < 4 { (0, 0, 255) } else { (0, 255, 0) };
                camera[i..i + 4].copy_from_slice(&[b, g, r, 255]);
            }
        }
        let mut buf = solid(4, 4, BLACK);
        let rect = PipRect {
            x: 0,
            y: 0,
            side: 4,
        };
        blit_pip(
            &mut screen(&mut buf, 4, 4),
            &cam(&camera, w, h),
            rect,
            PipShape::Square,
        );

        assert_eq!(
            pixel(&buf, 16, 0, 2),
            [0, 0, 255, 255],
            "rojo a la izquierda"
        );
        assert_eq!(pixel(&buf, 16, 1, 2), [0, 0, 255, 255]);
        assert_eq!(
            pixel(&buf, 16, 2, 2),
            [0, 255, 0, 255],
            "verde a la derecha"
        );
        assert_eq!(pixel(&buf, 16, 3, 2), [0, 255, 0, 255]);
    }

    #[test]
    fn rect_partly_outside_the_frame_is_clipped_not_a_panic() {
        let mut buf = solid(10, 10, BLACK);
        let camera = solid(8, 8, BLUE);
        let rect = PipRect {
            x: 7,
            y: 7,
            side: 6,
        }; // se sale 3 px por derecha y abajo
        assert!(blit_pip(
            &mut screen(&mut buf, 10, 10),
            &cam(&camera, 8, 8),
            rect,
            PipShape::Square
        ));
        assert_eq!(pixel(&buf, 40, 9, 9), BLUE);
        assert_eq!(pixel(&buf, 40, 6, 6), BLACK);
    }

    #[test]
    fn row_padding_bytes_are_never_touched() {
        // Stride de 48 bytes con solo 10 px útiles (40 B): 8 B de relleno por fila.
        let (w, h, stride) = (10u32, 10u32, 48usize);
        let mut buf = vec![7u8; stride * h as usize];
        let camera = solid(8, 8, BLUE);
        let mut dst = FrameMut {
            data: &mut buf,
            width: w,
            height: h,
            stride,
        };
        let rect = PipRect {
            x: 4,
            y: 4,
            side: 6,
        };
        blit_pip(&mut dst, &cam(&camera, 8, 8), rect, PipShape::Square);

        for y in 0..h as usize {
            assert!(
                buf[y * stride + 40..(y + 1) * stride]
                    .iter()
                    .all(|&b| b == 7),
                "fila {y}: relleno pisado"
            );
        }
    }

    #[test]
    fn inconsistent_buffers_do_nothing_instead_of_panicking() {
        let camera = solid(8, 8, BLUE);
        let rect = PipRect {
            x: 0,
            y: 0,
            side: 4,
        };

        // Pantalla con datos de menos.
        let mut short = vec![0u8; 10];
        assert!(!blit_pip(
            &mut screen(&mut short, 20, 20),
            &cam(&camera, 8, 8),
            rect,
            PipShape::Square
        ));

        // Cámara con datos de menos.
        let mut buf = solid(20, 20, BLACK);
        let bad_cam = FrameRef {
            data: &camera[..10],
            width: 8,
            height: 8,
            stride: 32,
        };
        assert!(!blit_pip(
            &mut screen(&mut buf, 20, 20),
            &bad_cam,
            rect,
            PipShape::Square
        ));

        // Lado cero.
        let zero = PipRect {
            x: 0,
            y: 0,
            side: 0,
        };
        assert!(!blit_pip(
            &mut screen(&mut buf, 20, 20),
            &cam(&camera, 8, 8),
            zero,
            PipShape::Square
        ));
        assert_eq!(buf, solid(20, 20, BLACK), "no debe haber tocado nada");
    }

    #[test]
    fn preview_is_rgba_square_and_swaps_channels() {
        // Cámara azul (BGRA 255,0,0) → en RGBA tiene que salir (0,0,255).
        let camera = solid(16, 9, BLUE);
        let out = preview_rgba(&cam(&camera, 16, 9), 4).unwrap();
        assert_eq!(out.len(), 4 * 4 * 4);
        assert_eq!(&out[0..4], &[0, 0, 255, 255]);
        assert!(preview_rgba(&cam(&camera, 16, 9), 0).is_none());
    }
}
