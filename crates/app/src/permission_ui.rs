//! Qué permisos del sistema faltan y cómo se lo explicamos al usuario.
//!
//! Sin esto, un permiso denegado se ve como un error técnico de
//! ScreenCaptureKit, una lista de ventanas vacía o una grabación que se corta
//! sola: el usuario no tiene cómo saber qué hacer.

use grabalo_macos::permissions::{self, MediaAccess};

/// Un permiso que falta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Screen,
    Microphone,
    Camera,
}

impl Problem {
    pub fn message(self) -> &'static str {
        match self {
            Problem::Screen => {
                "Falta el permiso de Grabación de pantalla. Activá Grabalo en Ajustes del Sistema y reabrí la app."
            }
            Problem::Microphone => {
                "El micrófono está bloqueado: activalo en Ajustes del Sistema o apagá el micrófono."
            }
            Problem::Camera => {
                "La cámara está bloqueada: activala en Ajustes del Sistema o apagá la webcam."
            }
        }
    }

    fn settings_url(self) -> &'static str {
        match self {
            Problem::Screen => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
            }
            Problem::Microphone => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
            }
            Problem::Camera => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera"
            }
        }
    }

    /// Sin permiso de pantalla no hay grabación posible. Sin micrófono o cámara
    /// sí: se graba igual y se avisa.
    pub fn blocks_recording(self) -> bool {
        self == Problem::Screen
    }
}

/// Estado de los permisos en un momento dado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub screen: bool,
    pub microphone: MediaAccess,
    pub camera: MediaAccess,
}

impl Snapshot {
    /// Consulta al sistema. Es barata (no muestra diálogos).
    pub fn read() -> Self {
        Self {
            screen: permissions::screen_recording_granted(),
            microphone: permissions::microphone_status(),
            camera: permissions::camera_status(),
        }
    }
}

/// `NotDetermined` no es un problema: el sistema pregunta la primera vez que se
/// usa. Solo molesta lo que el usuario ya negó o lo que está bloqueado por política.
fn blocked(access: MediaAccess) -> bool {
    matches!(access, MediaAccess::Denied | MediaAccess::Restricted)
}

/// Permisos que faltan para lo que el usuario tiene activado ahora.
pub fn problems(s: &Snapshot, wants_microphone: bool, wants_camera: bool) -> Vec<Problem> {
    let mut out = Vec::new();
    if !s.screen {
        out.push(Problem::Screen);
    }
    if wants_microphone && blocked(s.microphone) {
        out.push(Problem::Microphone);
    }
    if wants_camera && blocked(s.camera) {
        out.push(Problem::Camera);
    }
    out
}

/// Abre el panel de Privacidad correspondiente en Ajustes del Sistema.
pub fn open_settings(problem: Problem) {
    if let Err(e) = std::process::Command::new("open")
        .arg(problem.settings_url())
        .spawn()
    {
        tracing::warn!("no se pudo abrir Ajustes del Sistema: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok() -> Snapshot {
        Snapshot {
            screen: true,
            microphone: MediaAccess::Authorized,
            camera: MediaAccess::Authorized,
        }
    }

    #[test]
    fn with_everything_granted_there_is_nothing_to_report() {
        assert!(problems(&ok(), true, true).is_empty());
    }

    #[test]
    fn missing_screen_permission_is_reported_and_blocks_recording() {
        let s = Snapshot {
            screen: false,
            ..ok()
        };
        let p = problems(&s, false, false);
        assert_eq!(p, vec![Problem::Screen]);
        assert!(p[0].blocks_recording());
    }

    #[test]
    fn denied_microphone_only_matters_if_the_microphone_is_on() {
        let s = Snapshot {
            microphone: MediaAccess::Denied,
            ..ok()
        };
        assert!(problems(&s, false, false).is_empty());
        let p = problems(&s, true, false);
        assert_eq!(p, vec![Problem::Microphone]);
        assert!(!p[0].blocks_recording());
    }

    #[test]
    fn a_permission_not_asked_yet_is_not_a_problem() {
        let s = Snapshot {
            microphone: MediaAccess::NotDetermined,
            camera: MediaAccess::NotDetermined,
            ..ok()
        };
        assert!(problems(&s, true, true).is_empty());
    }

    #[test]
    fn restricted_by_policy_counts_as_blocked() {
        let s = Snapshot {
            camera: MediaAccess::Restricted,
            ..ok()
        };
        assert_eq!(problems(&s, false, true), vec![Problem::Camera]);
    }

    #[test]
    fn several_problems_come_out_in_a_stable_order() {
        let s = Snapshot {
            screen: false,
            microphone: MediaAccess::Denied,
            camera: MediaAccess::Denied,
        };
        assert_eq!(
            problems(&s, true, true),
            vec![Problem::Screen, Problem::Microphone, Problem::Camera]
        );
    }
}
