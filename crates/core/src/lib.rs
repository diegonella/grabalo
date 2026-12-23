//! Dominio puro de grabalo.
//!
//! Regla de oro de la arquitectura hexagonal: este crate NO conoce macOS.
//! Define *qué* queremos hacer (`ports`) y *cuándo* es válido hacerlo
//! (`session`). El *cómo* vive en los adapters (`grabalo-macos`).

pub mod compose;
pub mod i18n;
pub mod pip;
pub mod ports;
pub mod session;
pub mod settings;
