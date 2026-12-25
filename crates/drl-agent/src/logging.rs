//! Log del agente en `%LOCALAPPDATA%\DeadRustLand2\drl-agent.log`.

use std::fs::{self, File};
use std::sync::Mutex;

use tracing::{Level, error, info};

/// Abre el log (vacío en cada carga) y anota también los pánicos.
pub fn init() {
    let path = drl_protocol::agent_log();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let Ok(file) = File::create(&path) else {
        return; // sin log el mod puede seguir funcionando
    };

    let ready = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(Level::DEBUG)
        .with_writer(Mutex::new(file))
        .try_init()
        .is_ok();

    if ready {
        std::panic::set_hook(Box::new(|info| error!("pánico: {info}")));
        info!("DeadRustLand2 {} cargado", drl_protocol::VERSION);
    }
}
