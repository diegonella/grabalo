//! Idiomas preferidos del usuario, en el orden que configuró en el sistema.

use objc2_foundation::NSLocale;

/// Etiquetas BCP-47 (`es-AR`, `pt-BR`…), la preferida primero.
pub fn preferred_languages() -> Vec<String> {
    NSLocale::preferredLanguages()
        .iter()
        .map(|tag| tag.to_string())
        .collect()
}
