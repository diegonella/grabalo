//! Micrófonos disponibles (integrado, auriculares, USB, Bluetooth, iPhone).
//!
//! Solo se listan: la captura la hace ScreenCaptureKit, que acepta el ID del
//! dispositivo en `microphoneCaptureDeviceID`.

use objc2_av_foundation::{
    AVCaptureDevice, AVCaptureDeviceDiscoverySession, AVCaptureDevicePosition,
    AVCaptureDeviceTypeExternal, AVCaptureDeviceTypeMicrophone, AVMediaTypeAudio,
};
use objc2_foundation::NSArray;

/// Un micrófono disponible en el sistema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MicInfo {
    pub id: String,
    pub name: String,
    /// El que el sistema usaría si no elegimos ninguno.
    pub is_default: bool,
}

/// Micrófonos conectados ahora mismo. Se vuelve a consultar cada vez porque los
/// auriculares se enchufan y desenchufan mientras la app está abierta.
pub fn list_microphones() -> Vec<MicInfo> {
    // SAFETY: constantes del sistema y getters sobre objetos recién creados.
    unsafe {
        let Some(media) = AVMediaTypeAudio else {
            return Vec::new();
        };
        let types =
            NSArray::from_slice(&[AVCaptureDeviceTypeMicrophone, AVCaptureDeviceTypeExternal]);
        let session =
            AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
                &types,
                Some(media),
                AVCaptureDevicePosition::Unspecified,
            );
        let default_id =
            AVCaptureDevice::defaultDeviceWithMediaType(media).map(|d| d.uniqueID().to_string());
        session
            .devices()
            .iter()
            .map(|d| {
                let id = d.uniqueID().to_string();
                MicInfo {
                    is_default: default_id.as_deref() == Some(id.as_str()),
                    name: d.localizedName().to_string(),
                    id,
                }
            })
            .collect()
    }
}
