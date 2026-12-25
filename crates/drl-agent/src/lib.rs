//! DLL que se carga dentro del juego: log, menú sobre DirectX 12 y motor.

mod dump;
mod engine_thread;
mod game_thread;
mod logging;
mod menu;
mod mods;
mod players;
mod slint_panel;
mod stats;

use std::ffi::c_void;
use std::thread;

use hudhook::Hudhook;
use hudhook::hooks::dx12::ImguiDx12Hooks;
use hudhook::windows::Win32::Foundation::HINSTANCE;
use hudhook::windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use hudhook::windows::core::BOOL;
use tracing::error;

/// Punto de entrada. Es nuestro y no el de la macro `hudhook!` porque el suyo no
/// devuelve nada: Windows lee como respuesta el byte que quede en el registro, y
/// cuando era cero (1 de cada 16 cargas) descargaba la DLL con el hilo de
/// arranque ya creado, que cerraba el juego al ejecutarse.
///
/// # Safety
///
/// Solo la llama Windows al cargar y descargar la DLL.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(module: HINSTANCE, reason: u32, _: *mut c_void) -> BOOL {
    if reason != DLL_PROCESS_ATTACH {
        return true.into();
    }
    let module = module.0 as usize;
    // Dentro de `DllMain` no se puede enganchar: se hace desde otro hilo.
    let started = thread::Builder::new().spawn(move || {
        logging::init();
        let hooks = Hudhook::builder()
            .with::<ImguiDx12Hooks>(menu::Menu::default())
            .with_hmodule(HINSTANCE(module as *mut c_void))
            .build();
        if let Err(e) = hooks.apply() {
            error!("no pude enganchar el juego: {e:?}");
            hudhook::eject();
        }
    });
    started.is_ok().into()
}
