//! Mide cuánto cuesta el panel de Slint, para saber si sirve dentro del juego.

use std::fmt;
use std::time::{Duration, Instant};

use tracing::info;

/// Cada cuánto se resume lo medido.
const PERIOD: Duration = Duration::from_secs(2);

/// Qué se está dibujando encima del juego.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Closed,
    Menu,
    MenuAndSlint,
}

#[derive(Default, Clone, Copy)]
struct Timing {
    count: u32,
    total: Duration,
    max: Duration,
}

impl Timing {
    fn add(&mut self, time: Duration) {
        self.count += 1;
        self.total += time;
        self.max = self.max.max(time);
    }
}

impl fmt::Display for Timing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ms = |time: Duration| time.as_secs_f64() * 1000.0;
        let average = ms(self.total) / f64::from(self.count.max(1));
        write!(f, "{average:.2} ms (máx. {:.2})", ms(self.max))
    }
}

pub struct Stats {
    view: View,
    since: Instant,
    frames: u32,
    draw: Timing,
    upload: Timing,
    fps_closed: Option<f32>,
    closed_logged: bool,
}

impl Default for Stats {
    fn default() -> Self {
        Self {
            view: View::Closed,
            since: Instant::now(),
            frames: 0,
            draw: Timing::default(),
            upload: Timing::default(),
            fps_closed: None,
            closed_logged: false,
        }
    }
}

impl Stats {
    /// Un fotograma de Slint subido a la textura.
    pub fn uploaded(&mut self, draw: Duration, upload: Duration) {
        self.draw.add(draw);
        self.upload.add(upload);
    }

    /// Cuenta un fotograma del juego. Cada pocos segundos devuelve un resumen.
    pub fn frame(&mut self, view: View) -> Option<String> {
        // Cada tanda mide una sola situación.
        if view != self.view {
            self.view = view;
            self.closed_logged = false;
            self.restart();
            return None;
        }

        self.frames += 1;
        let elapsed = self.since.elapsed();
        if elapsed < PERIOD {
            return None;
        }

        let seconds = elapsed.as_secs_f32();
        let fps = self.frames as f32 / seconds;
        if view == View::Closed {
            self.fps_closed = Some(fps);
        }
        let closed = self
            .fps_closed
            .map_or_else(|| "sin medir".into(), |fps| format!("{fps:.0}"));
        let summary = format!(
            "Juego: {fps:.0} fps (con el menú cerrado: {closed}) · Slint: {:.0} dibujos/s, \
             dibujo {}, subida {}",
            self.draw.count as f32 / seconds,
            self.draw,
            self.upload,
        );

        // Con el menú cerrado basta una línea cada vez que se cierra.
        if view != View::Closed || !self.closed_logged {
            info!("medida {view:?}: {summary}");
            self.closed_logged = view == View::Closed;
        }
        self.restart();
        Some(summary)
    }

    fn restart(&mut self) {
        self.since = Instant::now();
        self.frames = 0;
        self.draw = Timing::default();
        self.upload = Timing::default();
    }
}
