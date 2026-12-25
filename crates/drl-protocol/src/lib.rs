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

/// A quién se aplica un mod.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Al jugador de este PC.
    Me,
    /// Al del `PlayerState` con este `PlayerID`, esté donde esté en la lista.
    Player(i32),
}

/// Cuántas veces como mucho se hace algo en una sola orden.
pub const MAX_COUNT: u8 = 10;

/// Qué hacer con un mod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    On,
    Off,
    Toggle,
    /// Usar solo este método (contando desde 0), o volver a elegirlo solo.
    Force(Option<usize>),
    /// Hacerlo con una de las opciones del mod (un tipo de zombi), tantas veces.
    Pick {
        choice: String,
        count: u8,
    },
}

/// Orden sobre un mod. El mod se nombra por texto para que añadir uno no obligue
/// a tocar el protocolo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub feature: String,
    pub target: Target,
    pub action: Action,
}

impl Order {
    /// `mod[@jugador]:acción`, sin espacios. El jugador es su `PlayerID` (sin él,
    /// el de este PC) y la acción, `on`, `off`, `toggle`, `auto`, `method=N`
    /// (desde 1) o `pick=opción[,veces]`.
    pub fn parse(text: &str) -> Option<Self> {
        let (subject, action) = text.split_once(':')?;
        let (feature, target) = match subject.split_once('@') {
            Some((feature, id)) => (feature, Target::Player(id.parse().ok()?)),
            None => (subject, Target::Me),
        };
        let action = match action {
            "on" => Action::On,
            "off" => Action::Off,
            "toggle" => Action::Toggle,
            "auto" => Action::Force(None),
            other => match other.split_once('=')? {
                ("method", number) => {
                    let number: usize = number.parse().ok()?;
                    Action::Force(Some(number.checked_sub(1)?))
                }
                ("pick", picked) => {
                    let (choice, count) = match picked.split_once(',') {
                        Some((choice, count)) => (choice, count.parse().ok()?),
                        None => (picked, 1),
                    };
                    if choice.is_empty() || !(1..=MAX_COUNT).contains(&count) {
                        return None;
                    }
                    Action::Pick {
                        choice: choice.to_owned(),
                        count,
                    }
                }
                _ => return None,
            },
        };
        (!feature.is_empty()).then(|| Self {
            feature: feature.to_owned(),
            target,
            action,
        })
    }
}

/// Orden para el mod. El menú, el mando, el panel externo y la red crean las
/// mismas órdenes, así que ninguna acción queda atada a una tecla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Abrir o cerrar el menú del juego.
    ToggleMenu,
    /// Anotar en el log lo que hay ahora en el motor.
    Inspect,
    /// Volcar las clases y los jugadores a `dumps/`, para investigar.
    Dump,
    /// Quitar el mod del juego y dejarlo como estaba.
    Unload,
    /// Encender, apagar o cambiar un mod.
    Feature(Order),
}

impl Command {
    /// Nombre con el que se pide desde fuera del juego.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "menu" => Some(Self::ToggleMenu),
            "inspect" => Some(Self::Inspect),
            "dump" => Some(Self::Dump),
            "unload" => Some(Self::Unload),
            _ => Order::parse(name).map(Self::Feature),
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
