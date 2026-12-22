//! Descubrimiento de qué se puede capturar (displays, ventanas).

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{SCDisplay, SCShareableContent, SCWindow};

use crate::error::{describe, Error};

const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq)]
pub struct DisplayInfo {
    pub id: u32,
    /// Origen del display en coordenadas globales (puntos, y hacia abajo,
    /// origen = esquina superior izquierda del display principal).
    pub x: f64,
    pub y: f64,
    /// Tamaño en puntos lógicos.
    pub width: usize,
    pub height: usize,
}

/// Pide a macOS el contenido compartible. Es la primera llamada que dispara
/// el diálogo de permiso de Screen Recording si todavía no se otorgó.
pub(crate) fn shareable_content() -> Result<Retained<SCShareableContent>, Error> {
    let (tx, rx) = mpsc::channel::<Result<Retained<SCShareableContent>, String>>();

    let handler = RcBlock::new(move |content: *mut SCShareableContent, err: *mut NSError| {
        // SAFETY: SCK nos pasa punteros válidos (o nulos) durante la llamada.
        let result = match unsafe { Retained::retain(content) } {
            Some(content) => Ok(content),
            None => Err(unsafe { err.as_ref() }
                .map(describe)
                .unwrap_or_else(|| "error desconocido".into())),
        };
        let _ = tx.send(result);
    });

    // SAFETY: el bloque vive hasta que termina la llamada y SCK lo copia si lo necesita.
    unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&handler) };

    rx.recv_timeout(REPLY_TIMEOUT)
        .map_err(|_| Error::Timeout("SCShareableContent"))?
        .map_err(Error::Sck)
}

pub fn list_displays() -> Result<Vec<DisplayInfo>, Error> {
    let content = shareable_content()?;
    // SAFETY: getters de objetos inmutables recién creados.
    let displays = unsafe { content.displays() };
    Ok(displays.iter().map(|d| display_info(&d)).collect())
}

fn display_info(d: &SCDisplay) -> DisplayInfo {
    // SAFETY: getters triviales.
    unsafe {
        let frame = d.frame();
        DisplayInfo {
            id: d.displayID(),
            x: frame.origin.x,
            y: frame.origin.y,
            width: d.width().max(0) as usize,
            height: d.height().max(0) as usize,
        }
    }
}

pub(crate) fn find_display(
    content: &SCShareableContent,
    id: u32,
) -> Result<Retained<SCDisplay>, Error> {
    // SAFETY: getters triviales.
    let displays = unsafe { content.displays() };
    displays
        .iter()
        .find(|d| unsafe { d.displayID() } == id)
        .ok_or(Error::NoDisplay(id))
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowInfo {
    pub id: u32,
    pub app: String,
    pub title: String,
    /// Tamaño en puntos lógicos.
    pub width: f64,
    pub height: f64,
}

impl WindowInfo {
    /// "Safari — Documentación" o solo "Safari" si la ventana no tiene título.
    pub fn label(&self) -> String {
        if self.title.trim().is_empty() {
            self.app.clone()
        } else {
            format!("{} — {}", self.app, self.title)
        }
    }
}

/// ¿Vale la pena ofrecer esta ventana al usuario? Descarta barras de menú,
/// docks, sombras, ventanas ocultas y cosas diminutas.
fn is_capturable(layer: isize, on_screen: bool, width: f64, height: f64, app: &str) -> bool {
    layer == 0 && on_screen && width >= 100.0 && height >= 80.0 && !app.trim().is_empty()
}

/// Ventanas visibles que se pueden grabar, sin las de esta misma app.
pub fn list_windows() -> Result<Vec<WindowInfo>, Error> {
    let content = shareable_content()?;
    let own_pid = std::process::id() as i32;

    // SAFETY: getters sobre objetos inmutables devueltos por SCK.
    let mut out: Vec<WindowInfo> = unsafe { content.windows() }
        .iter()
        .filter_map(|w| unsafe {
            let app = w.owningApplication()?;
            if app.processID() == own_pid {
                return None;
            }
            let app_name = app.applicationName().to_string();
            let frame = w.frame();
            if !is_capturable(
                w.windowLayer(),
                w.isOnScreen(),
                frame.size.width,
                frame.size.height,
                &app_name,
            ) {
                return None;
            }
            Some(WindowInfo {
                id: w.windowID(),
                app: app_name,
                title: w.title().map(|t| t.to_string()).unwrap_or_default(),
                width: frame.size.width,
                height: frame.size.height,
            })
        })
        .collect();

    out.sort_by(|a, b| {
        a.app
            .to_lowercase()
            .cmp(&b.app.to_lowercase())
            .then_with(|| a.title.cmp(&b.title))
    });
    Ok(out)
}

pub(crate) fn find_window(
    content: &SCShareableContent,
    id: u32,
) -> Result<Retained<SCWindow>, Error> {
    // SAFETY: getters triviales.
    let windows = unsafe { content.windows() };
    windows
        .iter()
        .find(|w| unsafe { w.windowID() } == id)
        .ok_or(Error::NoWindow(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_normal_app_windows() {
        assert!(is_capturable(0, true, 800.0, 600.0, "Safari"));
    }

    #[test]
    fn drops_non_zero_layers_like_menu_bar_and_dock() {
        assert!(!is_capturable(25, true, 1512.0, 37.0, "Window Server"));
        assert!(!is_capturable(20, true, 800.0, 600.0, "Dock"));
    }

    #[test]
    fn drops_hidden_tiny_and_ownerless_windows() {
        assert!(!is_capturable(0, false, 800.0, 600.0, "Safari"));
        assert!(!is_capturable(0, true, 40.0, 600.0, "Safari"));
        assert!(!is_capturable(0, true, 800.0, 30.0, "Safari"));
        assert!(!is_capturable(0, true, 800.0, 600.0, "  "));
    }

    #[test]
    fn label_falls_back_to_app_name_without_title() {
        let mut w = WindowInfo {
            id: 1,
            app: "Notas".into(),
            title: "".into(),
            width: 400.0,
            height: 300.0,
        };
        assert_eq!(w.label(), "Notas");
        w.title = "Compras".into();
        assert_eq!(w.label(), "Notas — Compras");
    }
}
