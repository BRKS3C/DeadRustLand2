//! Slint sin ventana: la pantalla se dibuja en memoria y recibe la entrada a mano.

use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, PhysicalSize, PlatformError, SharedString};

use crate::TestPanel;

/// Tamaño del panel antes de aplicar la escala.
const PANEL_WIDTH: f32 = 600.0;
const PANEL_HEIGHT: f32 = 420.0;

/// Tamaño del panel en píxeles para una escala.
pub fn panel_size(scale: f32) -> (u32, u32) {
    (
        (PANEL_WIDTH * scale).round() as u32,
        (PANEL_HEIGHT * scale).round() as u32,
    )
}

/// Entrada del jugador. Las posiciones son píxeles desde la esquina del panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    PointerMoved {
        x: f32,
        y: f32,
    },
    PointerButton {
        x: f32,
        y: f32,
        button: MouseButton,
        pressed: bool,
    },
    Wheel {
        x: f32,
        y: f32,
        /// Muescas de la rueda; positivo hacia arriba.
        notches: f32,
    },
    PointerLeft,
    /// Tecla que no escribe ningún carácter.
    Key {
        key: Key,
        pressed: bool,
    },
    /// Carácter escrito, ya con la distribución de teclado aplicada.
    Text(char),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Tab,
    Enter,
    Backspace,
    Delete,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Shift,
    Control,
}

impl From<Key> for SharedString {
    fn from(key: Key) -> Self {
        use slint::platform::Key as Code;
        match key {
            Key::Tab => Code::Tab,
            Key::Enter => Code::Return,
            Key::Backspace => Code::Backspace,
            Key::Delete => Code::Delete,
            Key::Escape => Code::Escape,
            Key::Left => Code::LeftArrow,
            Key::Right => Code::RightArrow,
            Key::Up => Code::UpArrow,
            Key::Down => Code::DownArrow,
            Key::Home => Code::Home,
            Key::End => Code::End,
            Key::Shift => Code::Shift,
            Key::Control => Code::Control,
        }
        .into()
    }
}

struct Offscreen {
    window: Rc<MinimalSoftwareWindow>,
}

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.window.clone())
    }
}

/// La pantalla de Slint. Solo puede haber una por hilo y no sale de él.
pub struct Screen {
    window: Rc<MinimalSoftwareWindow>,
    panel: TestPanel,
    scale: f32,
    width: u32,
    pixels: Vec<PremultipliedRgbaColor>,
}

impl Screen {
    pub fn new(scale: f32) -> Result<Self, PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
        slint::platform::set_platform(Box::new(Offscreen {
            window: window.clone(),
        }))
        .map_err(|e| PlatformError::Other(e.to_string()))?;

        let panel = TestPanel::new()?;
        window.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: scale,
        });
        let (width, height) = panel_size(scale);
        window.set_size(PhysicalSize::new(width, height));
        panel.show()?;
        window.dispatch_event(WindowEvent::WindowActiveChanged(true));

        Ok(Self {
            window,
            panel,
            scale,
            width,
            pixels: vec![PremultipliedRgbaColor::default(); (width * height) as usize],
        })
    }

    pub fn panel(&self) -> &TestPanel {
        &self.panel
    }

    pub fn input(&self, input: Input) {
        let position = |x: f32, y: f32| LogicalPosition::new(x / self.scale, y / self.scale);
        let event = match input {
            Input::PointerMoved { x, y } => WindowEvent::PointerMoved {
                position: position(x, y),
            },
            Input::PointerButton {
                x,
                y,
                button,
                pressed,
            } => {
                let position = position(x, y);
                let button = match button {
                    MouseButton::Left => PointerEventButton::Left,
                    MouseButton::Right => PointerEventButton::Right,
                };
                if pressed {
                    WindowEvent::PointerPressed { position, button }
                } else {
                    WindowEvent::PointerReleased { position, button }
                }
            }
            Input::Wheel { x, y, notches } => WindowEvent::PointerScrolled {
                position: position(x, y),
                delta_x: 0.0,
                delta_y: notches * 60.0,
            },
            Input::PointerLeft => WindowEvent::PointerExited,
            Input::Key { key, pressed } => {
                let text = key.into();
                if pressed {
                    WindowEvent::KeyPressed { text }
                } else {
                    WindowEvent::KeyReleased { text }
                }
            }
            Input::Text(character) => {
                let text = SharedString::from(character);
                self.window
                    .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                WindowEvent::KeyReleased { text }
            }
        };
        self.window.dispatch_event(event);
    }

    /// Obliga a redibujar entero en la próxima llamada a [`Screen::draw`].
    pub fn request_redraw(&self) {
        self.window.request_redraw();
    }

    /// Avanza animaciones y temporizadores y redibuja lo que haya cambiado.
    /// Devuelve `true` si los píxeles son distintos.
    pub fn draw(&mut self) -> bool {
        slint::platform::update_timers_and_animations();
        let (pixels, stride) = (&mut self.pixels, self.width as usize);
        self.window.draw_if_needed(|renderer| {
            renderer.render(pixels, stride);
        })
    }

    /// La imagen en RGBA, fila a fila. Es opaca porque el fondo lo es.
    pub fn rgba(&self) -> &[u8] {
        bytemuck::cast_slice(&self.pixels)
    }

    /// Cuánto se puede esperar antes de volver a dibujar. `None` es hasta que
    /// llegue algo de fuera.
    pub fn idle_time(&self) -> Option<Duration> {
        if self.window.has_active_animations() {
            Some(Duration::ZERO)
        } else {
            slint::platform::duration_until_next_timer_update()
        }
    }
}
