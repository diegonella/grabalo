use grabalo_core::ports::EngineError;
use objc2_foundation::NSError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("falta el permiso de {0}")]
    Permission(&'static str),
    #[error("ScreenCaptureKit: {0}")]
    Sck(String),
    #[error("AVFoundation: {0}")]
    Av(String),
    #[error("no existe el display {0}")]
    NoDisplay(u32),
    #[error("la ventana {0} ya no existe (¿se cerró?)")]
    NoWindow(u32),
    #[error("macOS no respondió a tiempo ({0})")]
    Timeout(&'static str),
    #[error("configuración inválida: {0}")]
    Config(&'static str),
}

impl From<Error> for EngineError {
    fn from(e: Error) -> Self {
        match e {
            Error::Permission(p) => EngineError::PermissionDenied(p),
            Error::Config(m) => EngineError::InvalidConfig(m),
            other => EngineError::Platform(other.to_string()),
        }
    }
}

pub(crate) fn describe(err: &NSError) -> String {
    err.localizedDescription().to_string()
}
