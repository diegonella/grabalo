use grabalo_core::ports::EngineError;
use objc2_foundation::NSError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("missing permission: {0}")]
    Permission(&'static str),
    #[error("ScreenCaptureKit: {0}")]
    Sck(String),
    #[error("AVFoundation: {0}")]
    Av(String),
    #[error("display {0} does not exist")]
    NoDisplay(u32),
    #[error("window {0} no longer exists (was it closed?)")]
    NoWindow(u32),
    #[error("macOS did not respond in time ({0})")]
    Timeout(&'static str),
    #[error("invalid configuration: {0}")]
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
