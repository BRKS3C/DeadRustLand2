//! Lo del launcher que también usa la herramienta de pruebas.

pub mod process;

/// Dirección con la que Steam arranca el juego.
const STEAM_URL: &str = "steam://rungameid/934700";

/// Pide a Steam que abra el juego, sin esperar a que aparezca.
pub fn launch_game() -> Result<(), String> {
    std::process::Command::new("cmd")
        .args(["/C", "start", "", STEAM_URL])
        .status()
        .map_err(|e| format!("No pude avisar a Steam: {e}"))?;
    Ok(())
}
