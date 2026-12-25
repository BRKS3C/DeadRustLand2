//! DLL que se carga dentro del juego: log y menú sobre DirectX 12.

mod logging;
mod menu;

hudhook::hudhook!(hudhook::hooks::dx12::ImguiDx12Hooks, {
    logging::init();
    menu::Menu::default()
});
