//! Adapters de macOS. Todo el `unsafe` y el FFI de Apple vive acá y SOLO acá.

#[cfg(not(target_os = "macos"))]
compile_error!("grabalo-macos solo compila en macOS");

pub mod camera;
pub mod capture;
pub mod content;
pub mod engine;
pub mod error;
pub mod locale;
pub mod microphones;
pub mod permissions;
mod pixels;
pub mod writer;

pub use error::Error;
