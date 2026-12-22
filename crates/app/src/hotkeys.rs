//! Atajos globales: funcionan aunque capturo no tenga el foco.

use std::sync::mpsc::{self, Receiver};

use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    /// Empieza a grabar; si ya graba (o cuenta regresiva), detiene.
    ToggleRecord,
    TogglePause,
}

/// Texto para mostrar en la UI. Va en ASCII: las fuentes de egui no traen ⌃ ⌥.
pub const RECORD_HINT: &str = "Ctrl+Opt+R";
pub const PAUSE_HINT: &str = "Ctrl+Opt+P";

pub struct Hotkeys {
    // Si se suelta el manager, los atajos dejan de estar registrados.
    _manager: GlobalHotKeyManager,
    pub actions: Receiver<HotkeyAction>,
}

impl Hotkeys {
    /// `wake` despierta el loop de egui cuando se aprieta un atajo.
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let manager = GlobalHotKeyManager::new().map_err(|e| e.to_string())?;

        let mods = Modifiers::CONTROL | Modifiers::ALT;
        let record = HotKey::new(Some(mods), Code::KeyR);
        let pause = HotKey::new(Some(mods), Code::KeyP);

        // Si otra app ya tiene la combinación, avisamos cuál falló.
        manager
            .register(record)
            .map_err(|e| format!("{RECORD_HINT}: {e}"))?;
        manager
            .register(pause)
            .map_err(|e| format!("{PAUSE_HINT}: {e}"))?;

        let (tx, actions) = mpsc::channel();
        let (record_id, pause_id) = (record.id(), pause.id());
        GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
            // El sistema avisa al apretar Y al soltar: solo nos interesa apretar.
            if event.state != HotKeyState::Pressed {
                return;
            }
            let action = if event.id == record_id {
                HotkeyAction::ToggleRecord
            } else if event.id == pause_id {
                HotkeyAction::TogglePause
            } else {
                return;
            };
            let _ = tx.send(action);
            wake();
        }));

        Ok(Self {
            _manager: manager,
            actions,
        })
    }
}
