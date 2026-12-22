//! Puertos (interfaces) que el dominio exige a los adapters.
//!
//! La UI y el scheduler hablan con estos traits; nunca con ScreenCaptureKit
//! directamente. Si mañana cambia la API de captura, solo cambia el adapter.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Rectángulo en puntos lógicos del display (origen arriba-izquierda).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CaptureTarget {
    Display { id: u32 },
    Window { id: u32 },
    Area { display_id: u32, rect: Rect },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VideoCodec {
    #[default]
    H264,
    Hevc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Container {
    #[default]
    Mp4,
    Mov,
}

impl Container {
    pub fn extension(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Mov => "mov",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecordingConfig {
    pub target: CaptureTarget,
    pub output: PathBuf,
    pub fps: u32,
    pub codec: VideoCodec,
    pub container: Container,
    pub show_cursor: bool,
    pub capture_system_audio: bool,
    pub capture_microphone: bool,
    /// ID del micrófono a usar. `None` = el predeterminado del sistema.
    pub microphone_device: Option<String>,
    /// Corta automáticamente al llegar a este tiempo.
    pub max_duration: Option<Duration>,
}

impl RecordingConfig {
    pub fn new(target: CaptureTarget, output: PathBuf) -> Self {
        Self {
            target,
            output,
            fps: 30,
            codec: VideoCodec::default(),
            container: Container::default(),
            show_cursor: true,
            capture_system_audio: false,
            capture_microphone: false,
            microphone_device: None,
            max_duration: None,
        }
    }

    pub fn validate(&self) -> Result<(), EngineError> {
        if !(1..=120).contains(&self.fps) {
            return Err(EngineError::InvalidConfig("fps debe estar entre 1 y 120"));
        }
        if let CaptureTarget::Area { rect, .. } = self.target {
            if rect.width < 1.0 || rect.height < 1.0 {
                return Err(EngineError::InvalidConfig(
                    "el área debe medir al menos 1x1",
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("configuración inválida: {0}")]
    InvalidConfig(&'static str),
    #[error("falta el permiso de {0}")]
    PermissionDenied(&'static str),
    #[error("error de la plataforma: {0}")]
    Platform(String),
}

/// Motor de grabación. Un adapter por plataforma (hoy solo macOS).
pub trait RecordingEngine {
    fn start(&mut self, config: &RecordingConfig) -> Result<(), EngineError>;
    fn pause(&mut self) -> Result<(), EngineError>;
    fn resume(&mut self) -> Result<(), EngineError>;
    /// Cierra el archivo y devuelve su ruta final.
    fn stop(&mut self) -> Result<PathBuf, EngineError>;
}

/// Reloj inyectable: el scheduler se testea sin esperar tiempo real.
pub trait Clock {
    fn now(&self) -> Duration;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> RecordingConfig {
        RecordingConfig::new(CaptureTarget::Display { id: 1 }, PathBuf::from("out.mp4"))
    }

    #[test]
    fn default_config_is_valid() {
        assert!(base().validate().is_ok());
    }

    #[test]
    fn rejects_out_of_range_fps() {
        let mut c = base();
        c.fps = 0;
        assert!(c.validate().is_err());
        c.fps = 240;
        assert!(c.validate().is_err());
    }

    #[test]
    fn rejects_degenerate_area() {
        let mut c = base();
        c.target = CaptureTarget::Area {
            display_id: 1,
            rect: Rect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 100.0,
            },
        };
        assert!(c.validate().is_err());
    }
}
