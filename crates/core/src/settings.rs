//! Preferencias del usuario. Modelo puro: no sabe dónde ni cómo se guarda.
//!
//! Todo campo tiene valor por defecto (`#[serde(default)]`): un archivo viejo o
//! incompleto sigue cargando, y agregar un ajuste nuevo no rompe a nadie.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::pip::WebcamSettings;
use crate::ports::{Container, VideoCodec};

pub const FPS_CHOICES: [u32; 3] = [24, 30, 60];
/// Segundos de retraso ofrecidos antes de grabar. 0 = sin cuenta regresiva.
pub const DELAY_CHOICES: [u32; 4] = [0, 3, 5, 10];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeySettings {
    pub ctrl: bool,
    pub alt: bool,
    pub cmd: bool,
    pub shift: bool,
    /// Letra A–Z que graba/detiene.
    pub record_key: char,
    /// Letra A–Z que pausa/reanuda.
    pub pause_key: char,
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            ctrl: true,
            alt: true,
            cmd: false,
            shift: false,
            record_key: 'R',
            pause_key: 'P',
        }
    }
}

impl HotkeySettings {
    pub fn has_modifier(&self) -> bool {
        self.ctrl || self.alt || self.cmd || self.shift
    }

    /// Un atajo global sin modificadores secuestraría esa letra en TODAS las
    /// apps (no podrías escribir una "r"), así que se exige al menos uno.
    pub fn validate(&self) -> Result<(), &'static str> {
        if !self.has_modifier() {
            return Err("Elegí al menos un modificador (Ctrl, Opt, Cmd o Shift)");
        }
        if !self.record_key.is_ascii_uppercase() || !self.pause_key.is_ascii_uppercase() {
            return Err("Las teclas deben ser letras de la A a la Z");
        }
        if self.record_key == self.pause_key {
            return Err("Grabar y pausar no pueden usar la misma tecla");
        }
        Ok(())
    }

    /// Normaliza (minúsculas → mayúsculas) y, si aun así no es válido, vuelve al default.
    pub fn sanitized(mut self) -> Self {
        self.record_key = self.record_key.to_ascii_uppercase();
        self.pause_key = self.pause_key.to_ascii_uppercase();
        if self.validate().is_ok() {
            self
        } else {
            Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// `None` = carpeta por defecto del sistema (Películas/grabalo).
    pub output_dir: Option<PathBuf>,
    pub fps: u32,
    pub codec: VideoCodec,
    pub container: Container,
    pub show_cursor: bool,
    /// Últimas opciones usadas: se recuerdan entre sesiones.
    pub system_audio: bool,
    pub microphone: bool,
    pub delay_secs: u32,
    pub hotkeys: HotkeySettings,
    pub webcam: WebcamSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            output_dir: None,
            fps: 30,
            codec: VideoCodec::default(),
            container: Container::default(),
            show_cursor: true,
            system_audio: true,
            microphone: false,
            delay_secs: 0,
            hotkeys: HotkeySettings::default(),
            webcam: WebcamSettings::default(),
        }
    }
}

impl Settings {
    /// Corrige valores fuera de rango (archivo editado a mano, versión vieja…)
    /// en lugar de rechazar todo el archivo.
    pub fn sanitized(mut self) -> Self {
        if !FPS_CHOICES.contains(&self.fps) {
            self.fps = Self::default().fps;
        }
        if !DELAY_CHOICES.contains(&self.delay_secs) {
            self.delay_secs = 0;
        }
        self.hotkeys = self.hotkeys.sanitized();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        assert!(HotkeySettings::default().validate().is_ok());
        assert_eq!(Settings::default().clone().sanitized(), Settings::default());
    }

    #[test]
    fn hotkeys_require_a_modifier() {
        let h = HotkeySettings {
            ctrl: false,
            alt: false,
            ..HotkeySettings::default()
        };
        assert!(h.validate().is_err());
    }

    #[test]
    fn hotkeys_reject_non_letters_and_duplicates() {
        let digit = HotkeySettings {
            record_key: '7',
            ..HotkeySettings::default()
        };
        assert!(digit.validate().is_err());

        let same = HotkeySettings {
            pause_key: 'R',
            ..HotkeySettings::default()
        };
        assert!(same.validate().is_err());
    }

    #[test]
    fn lowercase_keys_are_normalized_not_discarded() {
        let h = HotkeySettings {
            record_key: 'g',
            pause_key: 'h',
            ..HotkeySettings::default()
        }
        .sanitized();
        assert_eq!((h.record_key, h.pause_key), ('G', 'H'));
    }

    #[test]
    fn invalid_hotkeys_fall_back_to_defaults() {
        let h = HotkeySettings {
            ctrl: false,
            alt: false,
            ..HotkeySettings::default()
        }
        .sanitized();
        assert_eq!(h, HotkeySettings::default());
    }

    #[test]
    fn out_of_range_values_are_corrected() {
        let s = Settings {
            fps: 144,
            delay_secs: 7,
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(s.fps, 30);
        assert_eq!(s.delay_secs, 0);
    }

    #[test]
    fn valid_non_default_values_survive_sanitizing() {
        let s = Settings {
            fps: 60,
            delay_secs: 5,
            codec: VideoCodec::Hevc,
            ..Settings::default()
        };
        assert_eq!(s.clone().sanitized(), s);
    }

    #[test]
    fn container_extension_matches() {
        assert_eq!(Container::Mp4.extension(), "mp4");
        assert_eq!(Container::Mov.extension(), "mov");
    }
}
