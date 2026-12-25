//! Menú de prueba dentro del juego.

use std::sync::atomic::{AtomicBool, Ordering};

use drl_protocol::{Command, MENU_KEY};
use hudhook::imgui::{Condition, Context, Io, Ui};
use hudhook::windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use hudhook::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MAPVK_VK_TO_CHAR, MapVirtualKeyExW,
};
use hudhook::windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, WM_KEYDOWN};
use hudhook::{BeforeWndProc, ImguiRenderLoop, MessageFilter, RenderContext};
use tracing::info;

#[derive(Default)]
pub struct Menu {
    visible: bool,
    /// La tecla del menú se ha pulsado y aún no se ha atendido.
    toggle_pressed: AtomicBool,
}

impl Menu {
    fn run(&mut self, command: Command) {
        info!("orden: {command:?}");
        match command {
            Command::ToggleMenu => self.visible = !self.visible,
            Command::Unload => {
                self.visible = false;
                hudhook::eject();
            }
        }
    }

    /// Traduce la entrada del jugador a órdenes. El mando se añadirá aquí.
    fn pressed(&self) -> Option<Command> {
        self.toggle_pressed
            .swap(false, Ordering::Relaxed)
            .then_some(Command::ToggleMenu)
    }
}

/// Carácter que escribe una tecla, sin modificadores, en la distribución que
/// tenga activa la ventana del juego.
fn key_char(window: HWND, virtual_key: u32) -> Option<char> {
    // SAFETY: las tres funciones solo consultan el estado del teclado.
    let code = unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(window, None));
        MapVirtualKeyExW(virtual_key, MAPVK_VK_TO_CHAR, Some(layout))
    };
    // El bit alto marca las teclas muertas (por ejemplo, en US internacional).
    char::from_u32(code & 0x7FFF_FFFF)
}

impl ImguiRenderLoop for Menu {
    fn initialize<'a>(&'a mut self, ctx: &mut Context, _: &'a mut dyn RenderContext) {
        // Sin esto imgui escribe `imgui.ini` en la carpeta del juego.
        ctx.set_ini_filename(None);
        info!("overlay DirectX 12 listo");
    }

    fn before_render<'a>(&'a mut self, ctx: &mut Context, _: &'a mut dyn RenderContext) {
        ctx.io_mut().mouse_draw_cursor = self.visible;
    }

    fn before_wnd_proc(
        &self,
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> BeforeWndProc {
        // El bit 30 indica que la tecla ya estaba pulsada (autorrepetición).
        let first_press = message == WM_KEYDOWN && lparam.0 & (1 << 30) == 0;
        if first_press && key_char(window, wparam.0 as u32) == Some(MENU_KEY) {
            self.toggle_pressed.store(true, Ordering::Relaxed);
        }
        BeforeWndProc::Continue
    }

    fn render(&mut self, ui: &mut Ui) {
        let mut command = self.pressed();

        if self.visible {
            ui.window("DeadRustLand2")
                .size([360.0, 0.0], Condition::FirstUseEver)
                .position([40.0, 40.0], Condition::FirstUseEver)
                .build(|| {
                    ui.text(format!("Versión {}", drl_protocol::VERSION));
                    ui.text(format!("Tecla {MENU_KEY} : abrir y cerrar el menú"));
                    ui.separator();
                    if ui.button("Quitar el mod") {
                        command = Some(Command::Unload);
                    }
                });
        }

        if let Some(command) = command {
            self.run(command);
        }
    }

    fn message_filter(&self, _: &Io) -> MessageFilter {
        // Con el menú abierto, el juego no recibe teclado ni ratón.
        if self.visible {
            MessageFilter::InputAll
        } else {
            MessageFilter::empty()
        }
    }
}
