//! Idiomas de la interfaz.
//!
//! Regla: el texto visible vive en un `enum` de claves y una función que lo
//! resuelve por idioma (`tr`). Si falta una traducción, no compila: nunca llega
//! una cadena vacía a la pantalla.

use serde::{Deserialize, Serialize};

/// Idioma efectivo de la interfaz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    Es,
    /// Idioma de respaldo: lo que no tenemos traducido se muestra en inglés.
    #[default]
    En,
    Pt,
}

impl Lang {
    /// Idioma de una etiqueta BCP-47 (`es-AR`, `pt_BR`, `en`…). `None` si la
    /// app no lo tiene.
    pub fn from_tag(tag: &str) -> Option<Self> {
        let primary = tag.split(['-', '_']).next()?.to_ascii_lowercase();
        match primary.as_str() {
            "es" => Some(Self::Es),
            "en" => Some(Self::En),
            "pt" => Some(Self::Pt),
            _ => None,
        }
    }

    /// Nombre del idioma en el propio idioma (así se reconoce aunque la
    /// interfaz esté en uno que no entendés).
    pub fn native_name(self) -> &'static str {
        match self {
            Self::Es => "Español",
            Self::En => "English",
            Self::Pt => "Português",
        }
    }
}

/// Lo que elige el usuario en Ajustes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LanguagePref {
    /// Seguir el idioma del sistema operativo.
    #[default]
    Auto,
    Es,
    En,
    Pt,
}

impl LanguagePref {
    pub const ALL: [Self; 4] = [Self::Auto, Self::Es, Self::En, Self::Pt];

    /// Idioma efectivo. En `Auto` se recorre la lista de idiomas preferidos del
    /// sistema (en orden) y gana el primero que la app tenga; si ninguno,
    /// inglés.
    pub fn resolve<S: AsRef<str>>(self, system_languages: &[S]) -> Lang {
        match self {
            Self::Es => Lang::Es,
            Self::En => Lang::En,
            Self::Pt => Lang::Pt,
            Self::Auto => system_languages
                .iter()
                .find_map(|tag| Lang::from_tag(tag.as_ref()))
                .unwrap_or(Lang::En),
        }
    }
}

/// Textos de la interfaz. Se agregan acá y en `tr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    LanguageSection,
    LanguageAuto,
}

/// Texto de `key` en `lang`.
pub fn tr(lang: Lang, key: Key) -> &'static str {
    match (key, lang) {
        (Key::LanguageSection, Lang::Es) => "Idioma",
        (Key::LanguageSection, Lang::En) => "Language",
        (Key::LanguageSection, Lang::Pt) => "Idioma",

        (Key::LanguageAuto, Lang::Es) => "Automático (idioma del sistema)",
        (Key::LanguageAuto, Lang::En) => "Automatic (system language)",
        (Key::LanguageAuto, Lang::Pt) => "Automático (idioma do sistema)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_LANGS: [Lang; 3] = [Lang::Es, Lang::En, Lang::Pt];
    const ALL_KEYS: [Key; 2] = [Key::LanguageSection, Key::LanguageAuto];

    #[test]
    fn tags_map_to_their_language_ignoring_region_and_case() {
        assert_eq!(Lang::from_tag("es-AR"), Some(Lang::Es));
        assert_eq!(Lang::from_tag("pt_BR"), Some(Lang::Pt));
        assert_eq!(Lang::from_tag("EN-us"), Some(Lang::En));
        assert_eq!(Lang::from_tag("zh-Hans-CN"), None);
        assert_eq!(Lang::from_tag(""), None);
    }

    #[test]
    fn an_unsupported_system_language_falls_back_to_english() {
        assert_eq!(LanguagePref::Auto.resolve(&["fr-FR"]), Lang::En);
        assert_eq!(LanguagePref::Auto.resolve(&["ja-JP", "de-DE"]), Lang::En);
        assert_eq!(LanguagePref::Auto.resolve::<&str>(&[]), Lang::En);
    }

    #[test]
    fn auto_takes_the_first_supported_language_in_the_system_list() {
        assert_eq!(
            LanguagePref::Auto.resolve(&["fr-FR", "pt-BR", "es"]),
            Lang::Pt
        );
        assert_eq!(LanguagePref::Auto.resolve(&["es-AR"]), Lang::Es);
    }

    #[test]
    fn an_explicit_choice_ignores_the_system() {
        assert_eq!(LanguagePref::En.resolve(&["es-AR"]), Lang::En);
        assert_eq!(LanguagePref::Pt.resolve::<&str>(&[]), Lang::Pt);
    }

    #[test]
    fn every_key_has_a_non_empty_text_in_every_language() {
        for lang in ALL_LANGS {
            for key in ALL_KEYS {
                assert!(!tr(lang, key).is_empty(), "{lang:?} {key:?}");
            }
        }
    }

    #[test]
    fn the_preference_is_stored_as_plain_text_and_old_files_default_to_auto() {
        #[derive(Serialize, Deserialize, Default)]
        #[serde(default)]
        struct Probe {
            language: LanguagePref,
        }
        let saved = toml::to_string(&Probe {
            language: LanguagePref::Pt,
        })
        .unwrap();
        assert!(saved.contains("\"pt\""), "{saved}");
        let legacy: Probe = toml::from_str("").unwrap();
        assert_eq!(legacy.language, LanguagePref::Auto);
    }
}
