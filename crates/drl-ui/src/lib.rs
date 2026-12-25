//! Interfaz en Slint, compartida por el agente y (más adelante) el launcher.
//!
//! Dentro del juego no hay ventana propia: [`UiThread`] dibuja por software, en
//! su hilo, un búfer RGBA que el agente sube a una textura.

mod offscreen;
mod thread;

pub use offscreen::{Input, Key, MouseButton, Screen, panel_size};
pub use thread::UiThread;

slint::include_modules!();
