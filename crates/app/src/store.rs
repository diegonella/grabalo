//! Persistencia de las preferencias en `settings.toml`.
//!
//! Principios: nunca crashear por un archivo roto (se arranca con los valores
//! por defecto y se avisa) y nunca dejar un archivo a medio escribir (se escribe
//! a un temporal y se renombra, que es atómico en el mismo volumen).

use std::fs;
use std::path::{Path, PathBuf};

use capturo_core::settings::Settings;
use directories::ProjectDirs;

pub fn settings_path() -> Option<PathBuf> {
    ProjectDirs::from("dev", "capturo", "capturo").map(|d| d.config_dir().join("settings.toml"))
}

pub fn parse(text: &str) -> Result<Settings, String> {
    toml::from_str::<Settings>(text)
        .map(Settings::sanitized)
        .map_err(|e| e.to_string())
}

pub fn render(settings: &Settings) -> Result<String, String> {
    toml::to_string_pretty(settings).map_err(|e| e.to_string())
}

/// Carga las preferencias. El `Option<String>` es un aviso para mostrar al
/// usuario cuando hubo que descartar un archivo ilegible.
pub fn load() -> (Settings, Option<String>) {
    let Some(path) = settings_path() else {
        return (Settings::default(), None);
    };
    load_from(&path)
}

fn load_from(path: &Path) -> (Settings, Option<String>) {
    match fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Ok(settings) => (settings, None),
            Err(e) => {
                // Guardamos una copia: el usuario no pierde lo que editó a mano.
                let backup = path.with_extension("toml.bak");
                let _ = fs::copy(path, &backup);
                (
                    Settings::default(),
                    Some(format!(
                        "No pude leer los ajustes ({e}). Usé los valores por defecto; el archivo original quedó en {}",
                        backup.display()
                    )),
                )
            }
        },
        // Primera ejecución: no hay archivo y es lo normal.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Settings::default(), None),
        Err(e) => (
            Settings::default(),
            Some(format!("No pude abrir los ajustes: {e}")),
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
    use capturo_core::ports::{Container, VideoCodec};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("capturo-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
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
