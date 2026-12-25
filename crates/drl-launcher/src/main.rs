//! Arranca o espera a Dead Island 2 y carga el mod dentro.

use std::io::BufRead;
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use drl_launcher::process;
use drl_protocol::{AGENT_DLL, GAME_PROCESS, MENU_KEY};

/// Dirección con la que Steam arranca el juego.
const STEAM_URL: &str = "steam://rungameid/934700";

fn main() -> ExitCode {
    match run() {
        Ok(()) => {
            // Con doble clic, da tiempo a leer el mensaje antes de que se cierre.
            thread::sleep(Duration::from_secs(4));
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("Error: {message}");
            // Con doble clic la ventana se cerraría antes de poder leerlo.
            eprintln!("Pulsa Intro para cerrar.");
            let _ = std::io::stdin().lock().read_line(&mut String::new());
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let dll = std::env::current_exe()
        .map_err(|e| format!("No sé dónde está el launcher: {e}"))?
        .with_file_name(AGENT_DLL);
    if !dll.is_file() {
        return Err(format!("Falta {AGENT_DLL} junto al launcher."));
    }

    let pid = wait_for_game()?;

    if process::has_module(pid, AGENT_DLL).unwrap_or(false) {
        println!("El mod ya está cargado. Pulsa la tecla {MENU_KEY} dentro del juego.");
        return Ok(());
    }

    process::inject(pid, &dll)?;

    // Que el hilo terminase no garantiza que la DLL esté dentro.
    match process::has_module(pid, AGENT_DLL) {
        Ok(true) => {}
        Ok(false) => return Err("El juego no cargó la DLL. ¿La ha bloqueado el antivirus?".into()),
        Err(e) => return Err(format!("No pude comprobar si la DLL se cargó: {e}")),
    }

    println!("Mod cargado. Pulsa la tecla {MENU_KEY} dentro del juego.");
    println!("Log: {}", drl_protocol::agent_log().display());
    Ok(())
}

/// Devuelve el proceso del juego; si no está abierto, pide a Steam que lo abra.
fn wait_for_game() -> Result<u32, String> {
    if let Some(pid) = process::find(GAME_PROCESS)
        && process::has_window(pid)
    {
        return Ok(pid);
    }

    if process::find(GAME_PROCESS).is_none() {
        println!("Abriendo Dead Island 2 desde Steam...");
        std::process::Command::new("cmd")
            .args(["/C", "start", "", STEAM_URL])
            .status()
            .map_err(|e| format!("No pude avisar a Steam: {e}"))?;
    }

    println!("Esperando a la ventana del juego...");
    for _ in 0..300 {
        if let Some(pid) = process::find(GAME_PROCESS)
            && process::has_window(pid)
        {
            // Un margen para que termine de crear la parte gráfica.
            thread::sleep(Duration::from_secs(10));
            return Ok(pid);
        }
        thread::sleep(Duration::from_secs(1));
    }
    Err("El juego no ha aparecido en 5 minutos.".into())
}
