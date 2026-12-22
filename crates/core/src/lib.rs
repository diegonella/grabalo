//! Dominio puro de capturo.
//!
//! Regla de oro de la arquitectura hexagonal: este crate NO conoce macOS.
//! Define *qué* queremos hacer (`ports`) y *cuándo* es válido hacerlo
//! (`session`). El *cómo* vive en los adapters (`capturo-macos`).

pub mod ports;
pub mod session;
pub mod settings;
