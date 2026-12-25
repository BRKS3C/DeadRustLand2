//! Lo que comparten el agente, el launcher y (más adelante) la red.

use std::path::PathBuf;

/// Versión del mod que se muestra en el menú y en el log.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Proceso del juego en el que se carga el agente.
pub const GAME_PROCESS: &str = "DeadIsland-Win64-Shipping.exe";

/// Nombre de la DLL del agente.
pub const AGENT_DLL: &str = "drl_agent.dll";

/// Abre y cierra el menú la tecla que escriba este carácter en la distribución
/// de teclado activa (no todas las distribuciones lo tienen en el mismo sitio).
pub const MENU_KEY: char = '\'';

/// Orden para el mod. El menú, el mando, el panel externo y la red crean las
/// mismas órdenes, así que ninguna acción queda atada a una tecla.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Abrir o cerrar el menú del juego.
    ToggleMenu,
    /// Anotar en el log lo que hay ahora en el motor.
    Inspect,
    /// Volcar las clases y los jugadores a `dumps/`, para investigar.
    Dump,
    /// Anotar en el log la vida de los jugadores, preguntándosela al juego.
    Health,
    /// Quitar el mod del juego y dejarlo como estaba.
    Unload,
}

impl Command {
    /// Nombre con el que se pide desde fuera del juego.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "menu" => Some(Self::ToggleMenu),
            "inspect" => Some(Self::Inspect),
            "dump" => Some(Self::Dump),
            "health" => Some(Self::Health),
            "unload" => Some(Self::Unload),
            _ => None,
        }
    }
}

/// Archivo por el que se dan órdenes al mod desde fuera del juego. El mod lo
/// lee y lo borra.
pub fn control_file() -> PathBuf {
    data_dir().join("control.txt")
}

/// Carpeta propia del mod en el equipo (`%LOCALAPPDATA%\DeadRustLand2`).
pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("DeadRustLand2")
}

/// Archivo de log del agente.
pub fn agent_log() -> PathBuf {
    data_dir().join("drl-agent.log")
}

/// Donde se guarda la posición de las ventanas del menú del juego.
pub fn menu_layout() -> PathBuf {
    data_dir().join("menu.ini")
}
