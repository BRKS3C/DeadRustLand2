//! DLL que se carga dentro del juego: log, menú sobre DirectX 12 y motor.

mod dump;
mod engine_thread;
mod logging;
mod menu;
mod slint_panel;
mod stats;

hudhook::hudhook!(hudhook::hooks::dx12::ImguiDx12Hooks, {
    logging::init();
    menu::Menu::default()
});
