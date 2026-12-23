//! Preferencias del usuario. Modelo puro: no sabe dónde ni cómo se guarda.
//!
//! Todo campo tiene valor por defecto (`#[serde(default)]`): un archivo viejo o
//! incompleto sigue cargando, y agregar un ajuste nuevo no rompe a nadie.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::i18n::LanguagePref;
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
    /// Letra A–Z que muestra u oculta la webcam durante la grabación.
    pub pip_key: char,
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
            pip_key: 'W',
        }
    }
}

/// Por qué un conjunto de atajos no es válido. El texto lo pone la interfaz,
/// en el idioma elegido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyError {
    NeedModifier,
    LettersOnly,
    Distinct,
}

impl HotkeySettings {
    pub fn has_modifier(&self) -> bool {
        self.ctrl || self.alt || self.cmd || self.shift
    }

    /// Un atajo global sin modificadores secuestraría esa letra en TODAS las
    /// apps (no podrías escribir una "r"), así que se exige al menos uno.
    pub fn validate(&self) -> Result<(), HotkeyError> {
        if !self.has_modifier() {
            return Err(HotkeyError::NeedModifier);
        }
        let keys = [self.record_key, self.pause_key, self.pip_key];
        if !keys.iter().all(char::is_ascii_uppercase) {
            return Err(HotkeyError::LettersOnly);
        }
        if keys[0] == keys[1] || keys[0] == keys[2] || keys[1] == keys[2] {
            return Err(HotkeyError::Distinct);
        }
        Ok(())
    }

    /// Normaliza (minúsculas → mayúsculas) y, si aun así no es válido, vuelve al default.
    ///
    /// Un archivo guardado ANTES de existir el atajo de la webcam puede tener
    /// grabar o pausar en la tecla que hoy es el default de la webcam. En ese
    /// caso se mueve solo la tecla nueva a una libre: no se pisan las que el
    /// usuario eligió ni se reinicia todo el conjunto.
    pub fn sanitized(mut self) -> Self {
        self.record_key = self.record_key.to_ascii_uppercase();
        self.pause_key = self.pause_key.to_ascii_uppercase();
        self.pip_key = self.pip_key.to_ascii_uppercase();
        if self.pip_key == self.record_key || self.pip_key == self.pause_key {
            if let Some(free) = ['W', 'M', 'V', 'C', 'B', 'N']
                .into_iter()
                .chain('A'..='Z')
                .find(|k| *k != self.record_key && *k != self.pause_key)
            {
                self.pip_key = free;
            }
        }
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
    /// Oculta la ventana principal mientras se graba: los controles quedan en la
    /// barra de menú. Útil para tutoriales, donde la ventana estorba.
    pub hide_window_while_recording: bool,
    /// Dónde dejó el usuario la mini barra de grabación (esquina superior izquierda).
    pub minibar_pos: Option<(i32, i32)>,
    /// Últimas opciones usadas: se recuerdan entre sesiones.
    pub system_audio: bool,
    pub microphone: bool,
    /// `None` = el micrófono predeterminado del sistema.
    pub microphone_device: Option<String>,
    pub delay_secs: u32,
    pub hotkeys: HotkeySettings,
    pub webcam: WebcamSettings,
    /// Idioma de la interfaz; `Auto` sigue al del sistema.
    pub language: LanguagePref,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            output_dir: None,
            fps: 30,
            codec: VideoCodec::default(),
            container: Container::default(),
            show_cursor: true,
            hide_window_while_recording: true,
            minibar_pos: None,
            system_audio: true,
            microphone: false,
            microphone_device: None,
            delay_secs: 0,
            hotkeys: HotkeySettings::default(),
            webcam: WebcamSettings::default(),
            language: LanguagePref::default(),
        }
    }
}

/// Fuentes de audio a grabar: `(sistema, micrófono)`.
pub type AudioSources = (bool, bool);

/// Interruptor maestro de audio. Devuelve `(fuentes nuevas, qué recordar)`.
///
/// - Con alguna fuente activa: apaga todo y recuerda cuáles estaban activas.
/// - Con todo apagado: recupera lo recordado; si no hay nada que recuperar,
///   enciende el audio del sistema (lo que el usuario espera al "activar audio").
pub fn toggle_audio(
    current: AudioSources,
    remembered: Option<AudioSources>,
) -> (AudioSources, Option<AudioSources>) {
    let any = |(system, mic): AudioSources| system || mic;
    if any(current) {
        ((false, false), Some(current))
    } else {
        (
            remembered.filter(|r| any(*r)).unwrap_or((true, false)),
            None,
        )
    }
}

/// Qué micrófono usar de verdad: el guardado si todavía está conectado; si no
/// (desenchufaste los auriculares), `None` = el predeterminado del sistema.
/// Así una grabación nunca falla por un dispositivo que ya no existe.
pub fn resolve_microphone<'a>(
    saved: Option<&str>,
    available: impl IntoIterator<Item = &'a str>,
) -> Option<String> {
    let saved = saved?;
    available
        .into_iter()
        .any(|id| id == saved)
        .then(|| saved.to_owned())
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
    #[test]
    fn muting_remembers_which_sources_were_on() {
        let (now, mem) = super::toggle_audio((true, true), None);
        assert_eq!(now, (false, false));
        assert_eq!(mem, Some((true, true)));
    }

    #[test]
    fn unmuting_restores_exactly_what_was_on() {
        let (now, _) = super::toggle_audio((false, false), Some((false, true)));
        assert_eq!(now, (false, true));
    }

    #[test]
    fn unmuting_with_nothing_remembered_turns_on_system_audio() {
        let (now, _) = super::toggle_audio((false, false), None);
        assert_eq!(now, (true, false));
        // Una memoria "todo apagado" no vale: no se puede restaurar el silencio.
        let (now, _) = super::toggle_audio((false, false), Some((false, false)));
        assert_eq!(now, (true, false));
    }

    #[test]
    fn two_toggles_in_a_row_are_a_round_trip() {
        let start = (true, false);
        let (off, mem) = super::toggle_audio(start, None);
        let (back, _) = super::toggle_audio(off, mem);
        assert_eq!(back, start);
    }

    #[test]
    fn a_connected_saved_microphone_is_used() {
        assert_eq!(
            super::resolve_microphone(Some("usb-1"), ["builtin", "usb-1"]),
            Some("usb-1".to_owned())
        );
    }

    #[test]
    fn an_unplugged_microphone_falls_back_to_the_system_default() {
        assert_eq!(
            super::resolve_microphone(Some("airpods"), ["builtin"]),
            None
        );
        assert_eq!(super::resolve_microphone(Some("airpods"), []), None);
    }

    #[test]
    fn no_saved_microphone_means_the_system_default() {
        assert_eq!(super::resolve_microphone(None, ["builtin"]), None);
    }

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
    fn the_webcam_key_must_differ_from_the_others() {
        for (record, pause, pip) in [('R', 'P', 'R'), ('R', 'P', 'P'), ('W', 'W', 'W')] {
            let h = HotkeySettings {
                record_key: record,
                pause_key: pause,
                pip_key: pip,
                ..HotkeySettings::default()
            };
            assert!(
                h.validate().is_err(),
                "{record}{pause}{pip} debería ser inválido"
            );
        }
        let ok = HotkeySettings {
            pip_key: 'M',
            ..HotkeySettings::default()
        };
        assert!(ok.validate().is_ok());
    }

    #[test]
    fn a_colliding_webcam_key_moves_instead_of_resetting_everything() {
        // Alguien que ya usaba 'W' para grabar y 'H' para pausar.
        let h = HotkeySettings {
            record_key: 'W',
            pause_key: 'H',
            ..HotkeySettings::default()
        }
        .sanitized();
        assert_eq!(
            (h.record_key, h.pause_key),
            ('W', 'H'),
            "sus elecciones se conservan"
        );
        assert_ne!(h.pip_key, 'W');
        assert_ne!(h.pip_key, 'H');
        assert!(h.validate().is_ok());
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
