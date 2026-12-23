//! Persistencia de las preferencias en `settings.toml`.
//!
//! Principios: nunca crashear por un archivo roto (se arranca con los valores
//! por defecto y se avisa) y nunca dejar un archivo a medio escribir (se escribe
//! a un temporal y se renombra, que es atómico en el mismo volumen).

use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use grabalo_core::settings::Settings;

pub fn settings_path() -> Option<PathBuf> {
    ProjectDirs::from("dev", "grabalo", "grabalo").map(|d| d.config_dir().join("settings.toml"))
}

/// Ruta del nombre anterior del proyecto ("capturo"), solo para migrar.
fn legacy_settings_path() -> Option<PathBuf> {
    ProjectDirs::from("dev", "capturo", "capturo").map(|d| d.config_dir().join("settings.toml"))
}

/// Copia los ajustes viejos al lugar nuevo, solo si el nuevo todavía no existe
/// (nunca pisa preferencias ya guardadas). Devuelve si migró.
fn migrate_legacy(old: &Path, new: &Path) -> bool {
    if new.exists() || !old.exists() {
        return false;
    }
    if let Some(dir) = new.parent() {
        if fs::create_dir_all(dir).is_err() {
            return false;
        }
    }
    fs::copy(old, new).is_ok()
}

pub fn parse(text: &str) -> Result<Settings, String> {
    toml::from_str::<Settings>(text)
        .map(Settings::sanitized)
        .map_err(|e| e.to_string())
}

pub fn render(settings: &Settings) -> Result<String, String> {
    toml::to_string_pretty(settings).map_err(|e| e.to_string())
}

/// Carga las preferencias. El `Option<LoadWarning>` es un aviso para mostrar al
/// usuario cuando hubo que descartar un archivo ilegible.
pub fn load() -> (Settings, Option<LoadWarning>) {
    let Some(path) = settings_path() else {
        return (Settings::default(), None);
    };
    if let Some(old) = legacy_settings_path() {
        migrate_legacy(&old, &path);
    }
    load_from(&path)
}

/// Qué pasó al leer los ajustes guardados. El texto lo pone la interfaz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadWarning {
    /// El archivo no se pudo interpretar; se dejó una copia en `backup`.
    Unreadable {
        err: String,
        backup: String,
    },
    CannotOpen(String),
}

fn load_from(path: &Path) -> (Settings, Option<LoadWarning>) {
    match fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Ok(settings) => (settings, None),
            Err(e) => {
                // Guardamos una copia: el usuario no pierde lo que editó a mano.
                let backup = path.with_extension("toml.bak");
                let _ = fs::copy(path, &backup);
                (
                    Settings::default(),
                    Some(LoadWarning::Unreadable {
                        err: e.to_string(),
                        backup: backup.display().to_string(),
                    }),
                )
            }
        },
        // Primera ejecución: no hay archivo y es lo normal.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Settings::default(), None),
        Err(e) => (
            Settings::default(),
            Some(LoadWarning::CannotOpen(e.to_string())),
        ),
    }
}

pub fn save(settings: &Settings) -> Result<(), String> {
    let path = settings_path().ok_or("no encuentro la carpeta de configuración")?;
    save_to(settings, &path)
}

fn save_to(settings: &Settings, path: &Path) -> Result<(), String> {
    let text = render(settings)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use grabalo_core::pip::{PipCorner, PipShape, PipSize};
    use grabalo_core::ports::{Container, VideoCodec};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("grabalo-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn legacy_settings_are_copied_once_and_never_overwrite() {
        let dir = temp_dir("migrate");
        let (old, new) = (dir.join("old.toml"), dir.join("sub").join("new.toml"));
        fs::write(&old, "fps = 60").unwrap();

        assert!(migrate_legacy(&old, &new));
        assert_eq!(fs::read_to_string(&new).unwrap(), "fps = 60");

        // Ya hay ajustes nuevos: el viejo no los pisa.
        fs::write(&new, "fps = 24").unwrap();
        assert!(!migrate_legacy(&old, &new));
        assert_eq!(fs::read_to_string(&new).unwrap(), "fps = 24");

        // Sin archivo viejo no hay nada que migrar.
        assert!(!migrate_legacy(&dir.join("nope.toml"), &dir.join("x.toml")));
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn render_then_parse_is_identity() {
        let mut s = Settings {
            fps: 60,
            codec: VideoCodec::Hevc,
            container: Container::Mov,
            show_cursor: false,
            output_dir: Some(PathBuf::from("/tmp/grabaciones")),
            ..Settings::default()
        };
        s.hotkeys.cmd = true;
        s.hotkeys.record_key = 'G';

        let text = render(&s).unwrap();
        assert_eq!(parse(&text).unwrap(), s);
    }

    #[test]
    fn webcam_settings_round_trip_with_stable_names_on_disk() {
        let mut s = Settings::default();
        s.webcam.enabled = true;
        s.webcam.shape = PipShape::Square;
        s.webcam.corner = PipCorner::TopLeft;
        s.webcam.size = PipSize::Large;
        s.webcam.device_id = Some("camara-123".into());

        let text = render(&s).unwrap();
        // Estos nombres quedan en archivos de usuarios: no pueden cambiar sin migración.
        assert!(text.contains("corner = \"top_left\""), "{text}");
        assert!(text.contains("shape = \"square\""), "{text}");
        assert!(text.contains("size = \"large\""), "{text}");
        assert_eq!(parse(&text).unwrap(), s);
    }

    #[test]
    fn hotkeys_saved_before_the_webcam_key_existed_still_load() {
        // Archivo de la versión con dos atajos: solo conoce record_key y pause_key.
        let s = parse("[hotkeys]\nrecord_key = \"G\"\npause_key = \"H\"\n").unwrap();
        assert_eq!((s.hotkeys.record_key, s.hotkeys.pause_key), ('G', 'H'));
        assert_eq!(
            s.hotkeys.pip_key, 'W',
            "la tecla nueva toma su valor por defecto"
        );
    }

    #[test]
    fn a_saved_record_key_that_collides_with_the_new_default_keeps_the_users_choice() {
        let s = parse("[hotkeys]\nrecord_key = \"W\"\npause_key = \"H\"\n").unwrap();
        assert_eq!((s.hotkeys.record_key, s.hotkeys.pause_key), ('W', 'H'));
        assert!(s.hotkeys.validate().is_ok());
    }

    #[test]
    fn old_files_without_webcam_section_keep_it_disabled() {
        let s = parse("fps = 60").unwrap();
        assert!(!s.webcam.enabled);
    }

    #[test]
    fn a_preset_size_saved_by_an_older_version_still_means_the_same() {
        // Antes del tamaño libre solo existía `size`: "large" tiene que seguir siendo 32 %.
        let s = parse("[webcam]\nenabled = true\nsize = \"large\"").unwrap();
        assert_eq!(s.webcam.size_pct, None);
        assert_eq!(s.webcam.size_percent(), 32);
    }

    #[test]
    fn a_free_size_survives_the_disk_and_out_of_range_values_are_clamped() {
        let s = parse("[webcam]\nsize = \"small\"\nsize_pct = 37").unwrap();
        assert_eq!(s.webcam.size_percent(), 37);
        let s = parse("[webcam]\nsize_pct = 200").unwrap();
        assert_eq!(s.webcam.size_percent(), 45);
        let s = parse("[webcam]\nsize_pct = 1").unwrap();
        assert_eq!(s.webcam.size_percent(), 10);
    }

    #[test]
    fn the_chosen_microphone_is_remembered_and_old_files_default_to_the_system_one() {
        let s = parse("microphone = true\nmicrophone_device = \"AppleUSBAudioEngine:1\"").unwrap();
        assert_eq!(
            s.microphone_device.as_deref(),
            Some("AppleUSBAudioEngine:1")
        );
        // Un archivo anterior a este campo: sigue funcionando con el predeterminado.
        let old = parse("microphone = true").unwrap();
        assert_eq!(old.microphone_device, None);
    }

    #[test]
    fn hiding_the_window_while_recording_is_on_by_default_and_can_be_turned_off() {
        // Un archivo anterior a esta opción: queda activada.
        assert!(parse("fps = 60").unwrap().hide_window_while_recording);
        let off = parse("hide_window_while_recording = false").unwrap();
        assert!(!off.hide_window_while_recording);
    }

    #[test]
    fn the_language_choice_survives_a_save_and_old_files_follow_the_system() {
        use grabalo_core::i18n::LanguagePref;
        // Un archivo anterior al selector de idioma: sigue al sistema.
        assert_eq!(parse("fps = 60").unwrap().language, LanguagePref::Auto);
        for pref in LanguagePref::ALL {
            let settings = Settings {
                language: pref,
                ..Settings::default()
            };
            let back = parse(&render(&settings).unwrap()).unwrap();
            assert_eq!(back.language, pref);
        }
    }

    #[test]
    fn empty_file_gives_defaults() {
        assert_eq!(parse("").unwrap(), Settings::default());
    }

    #[test]
    fn missing_fields_keep_their_defaults() {
        // Un archivo de una versión vieja que solo conocía "fps".
        let s = parse("fps = 60").unwrap();
        assert_eq!(s.fps, 60);
        assert_eq!(s.codec, Settings::default().codec);
        assert_eq!(s.hotkeys, Settings::default().hotkeys);
    }

    #[test]
    fn out_of_range_values_are_sanitized_on_load() {
        let s = parse("fps = 999\ndelay_secs = 42").unwrap();
        assert_eq!(s.fps, 30);
        assert_eq!(s.delay_secs, 0);
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        assert!(parse("esto no es toml ===").is_err());
        assert!(parse("fps = \"muchos\"").is_err());
    }

    #[test]
    fn corrupt_file_falls_back_to_defaults_and_keeps_a_backup() {
        let dir = temp_dir("corrupt");
        let path = dir.join("settings.toml");
        fs::write(&path, "esto no es toml ===").unwrap();

        let (settings, warning) = load_from(&path);
        assert_eq!(settings, Settings::default());
        assert!(warning.is_some());
        assert_eq!(
            fs::read_to_string(dir.join("settings.toml.bak")).unwrap(),
            "esto no es toml ==="
        );
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_file_is_a_normal_first_run() {
        let dir = temp_dir("missing");
        let (settings, warning) = load_from(&dir.join("nope.toml"));
        assert_eq!(settings, Settings::default());
        assert!(warning.is_none());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn save_creates_directories_and_leaves_no_temp_file() {
        let dir = temp_dir("save");
        let path = dir.join("nested").join("settings.toml");

        let s = Settings {
            fps: 24,
            ..Settings::default()
        };
        save_to(&s, &path).unwrap();

        assert_eq!(load_from(&path).0, s);
        assert!(!path.with_extension("toml.tmp").exists());
        let _ = fs::remove_dir_all(dir);
    }
}
