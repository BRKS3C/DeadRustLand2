//! El panel de Slint dentro de una ventana de imgui: textura, ratón y teclado.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use drl_protocol::MENU_KEY;
use drl_ui::{Input, Key, MouseButton, UiThread, panel_size};
use hudhook::RenderContext;
use hudhook::imgui::{self, Condition, Image, TextureId, Ui};
use hudhook::windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
};
use hudhook::windows::Win32::UI::WindowsAndMessaging::{WM_CHAR, WM_KEYDOWN, WM_KEYUP};
use tracing::{error, info};

use crate::stats::Stats;

const BUTTONS: [(imgui::MouseButton, MouseButton); 2] = [
    (imgui::MouseButton::Left, MouseButton::Left),
    (imgui::MouseButton::Right, MouseButton::Right),
];

#[derive(Default)]
pub struct SlintPanel {
    texture: Option<TextureId>,
    size: (u32, u32),
    scale: f32,
    thread: Option<UiThread>,
    /// El hilo está dibujando porque el panel está a la vista.
    shown: bool,
    /// Último fotograma subido a la textura; 0 si aún no hay ninguno.
    seen: u64,
    /// Teclas recibidas desde el fotograma anterior.
    keys: Mutex<Vec<Input>>,
    pointer: Option<[f32; 2]>,
    held: [bool; 2],
    /// Slint falló o se está quitando el mod: no volver a arrancarlo.
    disabled: bool,
}

impl SlintPanel {
    pub fn initialize(&mut self, display_height: f32, render: &mut dyn RenderContext) {
        self.scale = (display_height / 1080.0).clamp(1.0, 2.0);
        self.size = panel_size(self.scale);
        let (width, height) = self.size;
        let blank = vec![0; (width * height * 4) as usize];
        match render.load_texture(&blank, width, height) {
            Ok(texture) => self.texture = Some(texture),
            Err(e) => error!("no pude crear la textura de Slint: {e}"),
        }
        info!(
            "panel de Slint: {width}x{height} px, escala {:.2}",
            self.scale
        );
    }

    /// El teclado llega por mensajes de ventana y se guarda hasta el siguiente
    /// fotograma.
    pub fn key_message(&self, message: u32, wparam: usize) {
        if !self.shown {
            return;
        }
        let input = match message {
            WM_CHAR => u32::try_from(wparam)
                .ok()
                .and_then(char::from_u32)
                .filter(|c| !c.is_control() && *c != MENU_KEY)
                .map(Input::Text),
            WM_KEYDOWN | WM_KEYUP => key_of(wparam).map(|key| Input::Key {
                key,
                pressed: message == WM_KEYDOWN,
            }),
            _ => None,
        };
        if let Some(input) = input {
            self.keys().push(input);
        }
    }

    /// Antes de dibujar: arranca u oculta el hilo y sube el fotograma nuevo.
    pub fn update(&mut self, visible: bool, render: &mut dyn RenderContext, stats: &mut Stats) {
        if self.disabled {
            return;
        }
        if visible && self.thread.is_none() {
            match UiThread::start(self.scale) {
                Ok(thread) => {
                    self.thread = Some(thread);
                    self.shown = true;
                }
                Err(e) => {
                    error!("no pude arrancar el hilo de Slint: {e}");
                    self.disabled = true;
                }
            }
        }
        if visible != self.shown && self.thread.is_some() {
            if !visible {
                self.release();
            }
            self.shown = visible;
            if let Some(thread) = &self.thread {
                thread.set_visible(visible);
            }
        }

        let Some(thread) = &self.thread else {
            return;
        };
        if !thread.is_running() {
            error!("el hilo de Slint se ha parado; el panel queda desactivado");
            self.disabled = true;
            self.shown = false;
            self.thread = None;
            return;
        }
        if !visible {
            return;
        }

        for input in self.keys().drain(..) {
            thread.input(input);
        }

        let Some(texture) = self.texture else {
            return;
        };
        let (width, height) = self.size;
        let mut upload = None;
        let draw = thread.with_new_frame(&mut self.seen, |pixels| {
            let start = Instant::now();
            upload = Some(
                render
                    .replace_texture(texture, pixels, width, height)
                    .map(|()| start.elapsed()),
            );
        });
        match (draw, upload) {
            (Some(draw), Some(Ok(upload))) => stats.uploaded(draw, upload),
            (_, Some(Err(e))) => {
                error!("no pude subir la imagen de Slint: {e}");
                self.texture = None;
            }
            _ => {}
        }
    }

    pub fn set_status(&self, status: String) {
        if let Some(thread) = &self.thread
            && self.shown
        {
            thread.set_status(status);
        }
    }

    /// Dibuja la ventana con la imagen y le pasa el ratón.
    pub fn draw(&mut self, ui: &Ui) {
        ui.window("Panel en Slint")
            .position([440.0, 40.0], Condition::FirstUseEver)
            .always_auto_resize(true)
            .build(|| {
                let Some(texture) = self.texture.filter(|_| !self.disabled) else {
                    ui.text("Slint ha fallado: mira el log.");
                    return;
                };
                if self.seen == 0 {
                    ui.text("Arrancando Slint...");
                    return;
                }
                let size = [self.size.0 as f32, self.size.1 as f32];
                let start = ui.cursor_pos();
                Image::new(texture, size).build(ui);
                // El botón invisible evita que arrastrar dentro mueva la ventana.
                ui.set_cursor_pos(start);
                ui.invisible_button("slint", size);
                self.mouse(ui);
            });
    }

    /// Para el hilo de Slint para siempre.
    pub fn stop(&mut self) {
        self.disabled = true;
        self.shown = false;
        if let Some(mut thread) = self.thread.take() {
            thread.stop();
            info!("hilo de Slint parado");
        }
    }

    /// Pasa el ratón a Slint cuando está sobre la imagen (el último elemento).
    fn mouse(&mut self, ui: &Ui) {
        let Some(thread) = &self.thread else {
            return;
        };
        let hovered = ui.is_item_hovered();
        let origin = ui.item_rect_min();
        let mouse = ui.io().mouse_pos;
        let [x, y] = [mouse[0] - origin[0], mouse[1] - origin[1]];

        if hovered || ui.is_item_active() || self.held.contains(&true) {
            if self.pointer != Some([x, y]) {
                self.pointer = Some([x, y]);
                thread.input(Input::PointerMoved { x, y });
            }
        } else if self.pointer.take().is_some() {
            thread.input(Input::PointerLeft);
        }

        for (held, (imgui_button, button)) in self.held.iter_mut().zip(BUTTONS) {
            let pressed = if hovered && ui.is_mouse_clicked(imgui_button) {
                true
            } else if *held && !ui.is_mouse_down(imgui_button) {
                false
            } else {
                continue;
            };
            *held = pressed;
            thread.input(Input::PointerButton {
                x,
                y,
                button,
                pressed,
            });
        }

        let notches = ui.io().mouse_wheel;
        if hovered && notches != 0.0 {
            thread.input(Input::Wheel { x, y, notches });
        }
    }

    /// Suelta todo antes de ocultar, para que no quede nada pulsado.
    fn release(&mut self) {
        self.keys().clear();
        let Some(thread) = &self.thread else {
            return;
        };
        for key in [Key::Shift, Key::Control] {
            thread.input(Input::Key {
                key,
                pressed: false,
            });
        }
        let [x, y] = self.pointer.take().unwrap_or_default();
        for (held, (_, button)) in self.held.iter_mut().zip(BUTTONS) {
            if std::mem::take(held) {
                thread.input(Input::PointerButton {
                    x,
                    y,
                    button,
                    pressed: false,
                });
            }
        }
        thread.input(Input::PointerLeft);
    }

    fn keys(&self) -> MutexGuard<'_, Vec<Input>> {
        self.keys.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn key_of(virtual_key: usize) -> Option<Key> {
    Some(match VIRTUAL_KEY(u16::try_from(virtual_key).ok()?) {
        VK_TAB => Key::Tab,
        VK_RETURN => Key::Enter,
        VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete,
        VK_ESCAPE => Key::Escape,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_SHIFT => Key::Shift,
        VK_CONTROL => Key::Control,
        _ => return None,
    })
}
