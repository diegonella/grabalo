//! Permisos TCC (Transparency, Consent and Control) de macOS.
//!
//! * Grabación de pantalla: CoreGraphics (FFI directo).
//! * Micrófono: AVFoundation. Sin pedirlo explícitamente macOS NUNCA muestra
//!   el diálogo, y ScreenCaptureKit falla con un error genérico de TCC.
//!
//! Cámara entra en la Fase 3.

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};

#[link(name = "AppKit", kind = "framework")]
extern "C" {
    fn NSApplicationLoad() -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

/// ¿Ya tenemos permiso de grabación de pantalla? No muestra ningún diálogo.
pub fn screen_recording_granted() -> bool {
    // SAFETY: función C sin argumentos ni punteros, disponible desde macOS 10.15.
    unsafe { CGPreflightScreenCaptureAccess() }
}

/// Dispara el diálogo del sistema la primera vez. Devuelve el estado actual:
/// normalmente `false` hasta que el usuario lo otorga y reinicia la app.
pub fn request_screen_recording() -> bool {
    // SAFETY: igual que arriba.
    unsafe { CGRequestScreenCaptureAccess() }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaAccess {
    /// Todavía no se le preguntó al usuario.
    NotDetermined,
    /// Bloqueado por política (MDM, control parental): no se puede pedir.
    Restricted,
    /// El usuario dijo que no; solo se arregla desde Ajustes.
    Denied,
    Authorized,
}

/// Estado del permiso de micrófono, sin mostrar diálogos.
pub fn microphone_status() -> MediaAccess {
    // SAFETY: getter de clase; `AVMediaTypeAudio` es una constante del sistema.
    let status = unsafe {
        match AVMediaTypeAudio {
            Some(t) => AVCaptureDevice::authorizationStatusForMediaType(t),
            None => return MediaAccess::Denied,
        }
    };
    match status {
        AVAuthorizationStatus::Authorized => MediaAccess::Authorized,
        AVAuthorizationStatus::NotDetermined => MediaAccess::NotDetermined,
        AVAuthorizationStatus::Restricted => MediaAccess::Restricted,
        _ => MediaAccess::Denied,
    }
}

/// Pide acceso al micrófono y espera la respuesta del usuario (hasta 2 min).
/// Si ya estaba decidido, devuelve ese resultado sin mostrar nada.
pub fn request_microphone() -> bool {
    match microphone_status() {
        MediaAccess::Authorized => return true,
        MediaAccess::Denied | MediaAccess::Restricted => return false,
        MediaAccess::NotDetermined => {}
    }

    let Some(media_type) = (unsafe { AVMediaTypeAudio }) else {
        return false;
    };

    let (tx, rx) = mpsc::channel::<bool>();
    let handler = RcBlock::new(move |granted: Bool| {
        let _ = tx.send(granted.as_bool());
    });
    // SAFETY: el bloque solo captura un Sender; AVFoundation lo copia.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(media_type, &handler) };

    rx.recv_timeout(Duration::from_secs(120)).unwrap_or(false)
}

/// Inicializa la conexión con el window server para procesos SIN `NSApplication`
/// (como la CLI). Sin esto, las APIs de ventanas de CoreGraphics abortan el
/// proceso con `CGS_REQUIRE_INIT`. La app con ventana ya la tiene (winit/AppKit):
/// ahí NO hace falta llamarla.
pub fn init_window_server() {
    // SAFETY: función C sin argumentos; es idempotente.
    unsafe { NSApplicationLoad() };
}
