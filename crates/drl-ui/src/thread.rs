//! El hilo de la interfaz: dibuja aparte para no frenar al juego.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use tracing::{error, info};

use crate::{Input, Screen};

/// Tiempo mínimo entre dos dibujos (unos 60 por segundo).
const MIN_FRAME: Duration = Duration::from_millis(16);

enum Message {
    Input(Input),
    Visible(bool),
    Status(String),
    Stop,
}

#[derive(Default)]
struct Frame {
    pixels: Vec<u8>,
    number: u64,
    draw_time: Duration,
}

fn lock(frame: &Mutex<Frame>) -> MutexGuard<'_, Frame> {
    frame.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Maneja la pantalla de Slint desde otro hilo.
pub struct UiThread {
    messages: Sender<Message>,
    frame: Arc<Mutex<Frame>>,
    handle: Option<JoinHandle<()>>,
}

impl UiThread {
    pub fn start(scale: f32) -> std::io::Result<Self> {
        let (messages, inbox) = mpsc::channel();
        let frame = Arc::new(Mutex::new(Frame::default()));
        let shared = Arc::clone(&frame);
        let handle = thread::Builder::new()
            .name("drl-ui".into())
            .spawn(move || run(scale, &inbox, &shared))?;

        Ok(Self {
            messages,
            frame,
            handle: Some(handle),
        })
    }

    /// `false` si el hilo ha terminado, es decir, si Slint ha fallado.
    pub fn is_running(&self) -> bool {
        self.handle.as_ref().is_some_and(|h| !h.is_finished())
    }

    pub fn input(&self, input: Input) {
        self.send(Message::Input(input));
    }

    /// Oculto no dibuja ni gasta nada.
    pub fn set_visible(&self, visible: bool) {
        self.send(Message::Visible(visible));
    }

    pub fn set_status(&self, status: String) {
        self.send(Message::Status(status));
    }

    /// Si hay un fotograma posterior a `seen`, se lo pasa a `use_pixels`,
    /// actualiza `seen` y devuelve lo que tardó Slint en dibujarlo.
    pub fn with_new_frame(
        &self,
        seen: &mut u64,
        use_pixels: impl FnOnce(&[u8]),
    ) -> Option<Duration> {
        let frame = lock(&self.frame);
        if frame.number == *seen {
            return None;
        }
        *seen = frame.number;
        use_pixels(&frame.pixels);
        Some(frame.draw_time)
    }

    /// Para el hilo y espera a que termine. Hay que hacerlo antes de sacar la
    /// DLL del juego.
    pub fn stop(&mut self) {
        self.send(Message::Stop);
        if let Some(handle) = self.handle.take()
            && handle.join().is_err()
        {
            error!("el hilo de Slint terminó con un pánico");
        }
    }

    fn send(&self, message: Message) {
        // Falla solo si el hilo ya no existe; `is_running` lo refleja.
        let _ = self.messages.send(message);
    }
}

impl Drop for UiThread {
    fn drop(&mut self) {
        self.stop();
    }
}

fn run(scale: f32, inbox: &Receiver<Message>, shared: &Mutex<Frame>) {
    let started = Instant::now();
    let mut screen = match Screen::new(scale) {
        Ok(screen) => screen,
        Err(e) => {
            error!("Slint no arranca: {e}");
            return;
        }
    };

    screen
        .panel()
        .on_button_clicked(|clicks| info!("Slint: botón pulsado ({clicks})"));
    screen
        .panel()
        .on_switch_toggled(|on| info!("Slint: interruptor {}", if on { "sí" } else { "no" }));

    let mut visible = true;
    let mut first_frame = true;
    let mut last_draw = Instant::now();

    loop {
        if visible {
            let start = Instant::now();
            if screen.draw() {
                let draw_time = start.elapsed();
                let mut frame = lock(shared);
                frame.pixels.clear();
                frame.pixels.extend_from_slice(screen.rgba());
                frame.number += 1;
                frame.draw_time = draw_time;
                drop(frame);
                last_draw = start;

                if first_frame {
                    first_frame = false;
                    info!(
                        "Slint: primer fotograma en {} ms (dibujo completo {} ms)",
                        started.elapsed().as_millis(),
                        draw_time.as_millis()
                    );
                }
            }
        }

        let idle = if visible { screen.idle_time() } else { None };
        let first = match idle {
            Some(time) => match inbox.recv_timeout(time.max(MIN_FRAME)) {
                Ok(message) => Some(message),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match inbox.recv() {
                Ok(message) => Some(message),
                Err(_) => return,
            },
        };
        // Lo que llegue mientras tanto se atiende junto, en un solo dibujo.
        thread::sleep(MIN_FRAME.saturating_sub(last_draw.elapsed()));

        for message in first.into_iter().chain(inbox.try_iter()) {
            match message {
                Message::Input(input) => screen.input(input),
                Message::Visible(now) => {
                    visible = now;
                    if now {
                        screen.request_redraw();
                    }
                }
                Message::Status(status) => screen.panel().set_status(status.into()),
                Message::Stop => return,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El hilo entrega fotogramas y `stop` lo termina: si no, "Quitar el mod"
    /// cerraría el juego.
    #[test]
    fn draws_and_stops() {
        let mut ui = UiThread::start(1.0).unwrap();
        let mut seen = 0;
        let mut bytes = 0;
        for _ in 0..500 {
            if ui
                .with_new_frame(&mut seen, |pixels| bytes = pixels.len())
                .is_some()
            {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let (width, height) = crate::panel_size(1.0);
        assert_eq!(bytes, (width * height * 4) as usize);

        ui.stop();
        assert!(!ui.is_running());
    }
}
