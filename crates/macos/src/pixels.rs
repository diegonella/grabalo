//! Acceso a los píxeles BGRA de un `CMSampleBuffer`.
//!
//! Bloquea el `CVPixelBuffer` y entrega un slice. El desbloqueo está en un
//! guard (`Drop`) para que ocurra incluso si el callback hace panic: un buffer
//! que se queda bloqueado frena la captura entera.

use objc2_core_media::CMSampleBuffer;
use objc2_core_video::{
    kCVPixelFormatType_32BGRA, CVPixelBuffer, CVPixelBufferGetBaseAddress,
    CVPixelBufferGetBytesPerRow, CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType,
    CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Access {
    ReadOnly,
    ReadWrite,
}

/// Dimensiones de un frame BGRA ya bloqueado.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Layout {
    pub width: u32,
    pub height: u32,
    pub stride: usize,
}

struct Locked<'a> {
    buffer: &'a CVPixelBuffer,
    flags: CVPixelBufferLockFlags,
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        // SAFETY: se bloqueó con exactamente estos flags en `with_bgra`.
        unsafe { CVPixelBufferUnlockBaseAddress(self.buffer, self.flags) };
    }
}

/// Ejecuta `f` con los bytes BGRA del frame. Devuelve `None` si el sample no
/// trae imagen, no es BGRA de 32 bits, o no se pudo bloquear.
pub(crate) fn with_bgra<R>(
    sample: &CMSampleBuffer,
    access: Access,
    f: impl FnOnce(&mut [u8], Layout) -> R,
) -> Option<R> {
    // SAFETY: getter sobre un sample válido durante este callback.
    let image = unsafe { sample.image_buffer() }?;
    let pixel_buffer: &CVPixelBuffer = &image;

    if CVPixelBufferGetPixelFormatType(pixel_buffer) != kCVPixelFormatType_32BGRA {
        return None;
    }

    let flags = match access {
        Access::ReadOnly => CVPixelBufferLockFlags::ReadOnly,
        Access::ReadWrite => CVPixelBufferLockFlags(0),
    };
    // SAFETY: el desbloqueo con los mismos flags lo hace `Locked::drop`.
    if unsafe { CVPixelBufferLockBaseAddress(pixel_buffer, flags) } != 0 {
        return None;
    }
    let _guard = Locked {
        buffer: pixel_buffer,
        flags,
    };

    // Con el buffer bloqueado, estos valores son estables.
    let (base, width, height, stride) = (
        CVPixelBufferGetBaseAddress(pixel_buffer),
        CVPixelBufferGetWidth(pixel_buffer),
        CVPixelBufferGetHeight(pixel_buffer),
        CVPixelBufferGetBytesPerRow(pixel_buffer),
    );
    if base.is_null() || width == 0 || height == 0 || stride < width * 4 {
        return None;
    }

    // SAFETY: `base` apunta a `stride * height` bytes válidos mientras esté
    // bloqueado; el slice no sale de este scope porque `f` no puede retenerlo.
    let bytes = unsafe { std::slice::from_raw_parts_mut(base.cast::<u8>(), stride * height) };
    Some(f(
        bytes,
        Layout {
            width: width as u32,
            height: height as u32,
            stride,
        },
    ))
}
