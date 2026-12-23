//! Atajos globales: funcionan aunque grabalo no tenga el foco.
//! Se pueden re-registrar en caliente cuando el usuario los cambia en Ajustes.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use grabalo_core::settings::HotkeySettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    /// Empieza a grabar; si ya graba (o cuenta regresiva), detiene.
    Record,
    Pause,
    /// Muestra u oculta la webcam sobre el video.
    Pip,
}

/// Por qué no se pudieron aplicar unos atajos. El texto de `Invalid` lo pone la
/// interfaz en el idioma elegido; `Register` trae el motivo del sistema.
#[derive(Debug)]
pub enum ApplyError {
    Invalid(grabalo_core::settings::HotkeyError),
    Register(String),
}

impl std::fmt::Display for ApplyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(e) => write!(f, "invalid shortcuts: {e:?}"),
            Self::Register(reason) => f.write_str(reason),
        }
    }
}

pub struct Hotkeys {
    manager: GlobalHotKeyManager,
    registered: Vec<HotKey>,
    // Ids vigentes, leídos desde el hilo del handler: cambian al re-registrar.
    record_id: Arc<AtomicU32>,
    pause_id: Arc<AtomicU32>,
    pip_id: Arc<AtomicU32>,
    pub actions: Receiver<HotkeyAction>,
}

impl Hotkeys {
    /// `wake` despierta el loop de egui cuando se aprieta un atajo.
    pub fn new(
        settings: &HotkeySettings,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;
        let record_id = Arc::new(AtomicU32::new(0));
        let pause_id = Arc::new(AtomicU32::new(0));
        let pip_id = Arc::new(AtomicU32::new(0));
        let (tx, actions) = mpsc::channel();

        let (rid, pid, wid) = (
            Arc::clone(&record_id),
            Arc::clone(&pause_id),
            Arc::clone(&pip_id),
        );
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            // El sistema avisa al apretar Y al soltar: solo nos interesa apretar.
            if event.state != HotKeyState::Pressed {
                return;
            }
            let action = if event.id == rid.load(Ordering::Relaxed) {
                HotkeyAction::Record
            } else if event.id == pid.load(Ordering::Relaxed) {
                HotkeyAction::Pause
            } else if event.id == wid.load(Ordering::Relaxed) {
                HotkeyAction::Pip
            } else {
                return;
            };
            let _ = tx.send(action);
            wake();
        }));

        let mut hotkeys = Self {
            manager,
            registered: Vec::new(),
            record_id,
            pause_id,
            pip_id,
            actions,
        };
        hotkeys.apply(settings).map_err(|e| e.to_string())?;
        Ok(hotkeys)
    }

    /// Reemplaza los atajos vigentes. Si el registro falla (otra app ya usa la
    /// combinación) deja registrado lo anterior intacto.
    pub fn apply(&mut self, settings: &HotkeySettings) -> Result<(), ApplyError> {
        settings.validate().map_err(ApplyError::Invalid)?;

        let mods = modifiers(settings);
        let record = HotKey::new(Some(mods), code_for(settings.record_key));
        let pause = HotKey::new(Some(mods), code_for(settings.pause_key));
        let pip = HotKey::new(Some(mods), code_for(settings.pip_key));

        let previous = std::mem::take(&mut self.registered);
        let _ = self.manager.unregister_all(&previous);

        for (hk, label) in [
            (record, settings.record_key),
            (pause, settings.pause_key),
            (pip, settings.pip_key),
        ] {
            if let Err(e) = self.manager.register(hk) {
                // Volvemos atrás: sin esto el usuario se queda sin atajos por un typo.
                let _ = self.manager.unregister_all(&self.registered);
                self.registered.clear();
                if !previous.is_empty() && self.manager.register_all(&previous).is_ok() {
                    self.registered = previous;
                }
                return Err(ApplyError::Register(format!(
                    "{}: {e}",
                    describe(settings, label)
                )));
            }
            self.registered.push(hk);
        }

        self.record_id.store(record.id(), Ordering::Relaxed);
        self.pause_id.store(pause.id(), Ordering::Relaxed);
        self.pip_id.store(pip.id(), Ordering::Relaxed);
        Ok(())
    }
}

fn modifiers(s: &HotkeySettings) -> Modifiers {
    let mut m = Modifiers::empty();
    if s.ctrl {
        m |= Modifiers::CONTROL;
    }
    if s.alt {
        m |= Modifiers::ALT;
    }
    if s.cmd {
        m |= Modifiers::META;
    }
    if s.shift {
        m |= Modifiers::SHIFT;
    }
    m
}

fn code_for(letter: char) -> Code {
    match letter.to_ascii_uppercase() {
        'A' => Code::KeyA,
        'B' => Code::KeyB,
        'C' => Code::KeyC,
        'D' => Code::KeyD,
        'E' => Code::KeyE,
        'F' => Code::KeyF,
        'G' => Code::KeyG,
        'H' => Code::KeyH,
        'I' => Code::KeyI,
        'J' => Code::KeyJ,
        'K' => Code::KeyK,
        'L' => Code::KeyL,
        'M' => Code::KeyM,
        'N' => Code::KeyN,
        'O' => Code::KeyO,
        'P' => Code::KeyP,
        'Q' => Code::KeyQ,
        'R' => Code::KeyR,
        'S' => Code::KeyS,
        'T' => Code::KeyT,
        'U' => Code::KeyU,
        'V' => Code::KeyV,
        'W' => Code::KeyW,
        'X' => Code::KeyX,
        'Y' => Code::KeyY,
        // `validate` garantiza A–Z, así que el resto es Z.
        _ => Code::KeyZ,
    }
}

/// Texto legible para la UI. ASCII a propósito: las fuentes de egui no traen ⌃ ⌥ ⌘.
pub fn describe(s: &HotkeySettings, key: char) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if s.ctrl {
        parts.push("Ctrl");
    }
    if s.alt {
        parts.push("Opt");
    }
    if s.shift {
        parts.push("Shift");
    }
    if s.cmd {
        parts.push("Cmd");
    }
    let key = key.to_ascii_uppercase().to_string();
    parts.push(&key);
    parts.join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_maps_to_its_own_code() {
        let codes: Vec<Code> = ('A'..='Z').map(code_for).collect();
        for (i, a) in codes.iter().enumerate() {
            for b in &codes[i + 1..] {
                assert_ne!(a, b, "dos letras comparten tecla");
            }
        }
    }

    #[test]
    fn describe_lists_modifiers_in_a_stable_order() {
        let s = HotkeySettings {
            cmd: true,
            shift: true,
            ..HotkeySettings::default()
        };
        assert_eq!(describe(&s, 'g'), "Ctrl+Opt+Shift+Cmd+G");
    }

    #[test]
    fn default_describes_like_the_old_hint() {
        let s = HotkeySettings::default();
        assert_eq!(describe(&s, s.record_key), "Ctrl+Opt+R");
        assert_eq!(describe(&s, s.pause_key), "Ctrl+Opt+P");
        assert_eq!(describe(&s, s.pip_key), "Ctrl+Opt+W");
    }
}
