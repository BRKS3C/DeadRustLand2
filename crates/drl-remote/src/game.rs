//! La ventana del juego: encontrarla, ponerla delante y cargar o quitar el mod.

use std::process::{self as os_process, Stdio};
use std::thread;
use std::time::Duration;
use std::{env, fs};

use drl_launcher::process;
use drl_protocol::{AGENT_DLL, Command, GAME_PROCESS};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetClientRect, GetForegroundWindow, GetWindowThreadProcessId, IsIconic,
    SW_RESTORE, SetForegroundWindow, ShowWindow,
};

use crate::{input, screen};

/// Sin esto Windows escala las posiciones en pantallas con zoom.
pub fn use_real_pixels() {
    // SAFETY: solo cambia cómo ve este proceso las coordenadas.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Con la pantalla bloqueada no se puede capturar ni enviar entrada.
fn locked() -> bool {
    process::find("LogonUI.exe").is_some()
}

#[derive(Clone, Copy)]
pub struct Game {
    pub window: HWND,
}

impl Game {
    fn find() -> Result<Self, String> {
        let pid = process::find(GAME_PROCESS).ok_or("el juego no está abierto")?;
        let window = process::main_window(pid).ok_or("el juego aún no tiene ventana")?;
        Ok(Self { window })
    }

    /// El juego, ya en primer plano. Falla antes que mandar nada a otro programa.
    pub fn in_front() -> Result<Self, String> {
        if locked() {
            return Err("la pantalla está bloqueada".into());
        }
        let game = Self::find()?;
        if !game.is_in_front() {
            game.bring_to_front();
            thread::sleep(Duration::from_millis(800));
        }
        if !game.is_in_front() {
            return Err("Windows no dejó poner el juego delante".into());
        }
        Ok(game)
    }

    pub fn is_in_front(self) -> bool {
        // SAFETY: solo consulta.
        unsafe { GetForegroundWindow() == self.window }
    }

    fn bring_to_front(self) {
        // SAFETY: las ventanas pueden desaparecer, y entonces no hacen nada.
        unsafe {
            if IsIconic(self.window).as_bool() {
                let _ = ShowWindow(self.window, SW_RESTORE);
            }
            // Windows solo deja cambiar la ventana activa a quien comparte la
            // entrada con la actual.
            let front = GetWindowThreadProcessId(GetForegroundWindow(), None);
            let own = GetCurrentThreadId();
            let _ = AttachThreadInput(own, front, true);
            input::tap_alt();
            let _ = SetForegroundWindow(self.window);
            let _ = BringWindowToTop(self.window);
            let _ = AttachThreadInput(own, front, false);
        }
    }

    /// Posición y tamaño del interior de la ventana, en píxeles de pantalla.
    pub fn area(self) -> Result<RECT, String> {
        let mut size = RECT::default();
        let mut origin = POINT::default();
        // SAFETY: las dos funciones solo escriben en lo que se les pasa.
        unsafe {
            GetClientRect(self.window, &mut size).map_err(|e| e.to_string())?;
            if !ClientToScreen(self.window, &mut origin).as_bool() {
                return Err("no pude situar la ventana del juego".into());
            }
        }
        Ok(RECT {
            left: origin.x,
            top: origin.y,
            right: origin.x + size.right,
            bottom: origin.y + size.bottom,
        })
    }
}

fn mod_loaded() -> bool {
    process::find(GAME_PROCESS)
        .is_some_and(|pid| process::has_module(pid, AGENT_DLL).unwrap_or(false))
}

pub fn print_state() {
    println!("pantalla bloqueada: {}", locked());
    match Game::find() {
        Ok(game) => {
            let size = game
                .area()
                .map_or((0, 0), |a| (a.right - a.left, a.bottom - a.top));
            println!("juego: abierto, {}x{}", size.0, size.1);
            println!("juego delante: {}", game.is_in_front());
        }
        Err(e) => println!("juego: {e}"),
    }
    println!("mod cargado: {}", mod_loaded());
    println!("puntero de Windows: {}", screen::describe_cursor());
}

/// Ejecuta el launcher que está junto a esta herramienta.
pub fn load() -> Result<(), String> {
    let launcher = env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("drl-launcher.exe");
    let status = os_process::Command::new(&launcher)
        .stdin(Stdio::null())
        .status()
        .map_err(|e| format!("no pude ejecutar el launcher: {e}"))?;
    if !status.success() || !mod_loaded() {
        return Err("el mod no se cargó".into());
    }
    Ok(())
}

/// Deja una orden en el archivo de control.
fn write_order(name: &str) -> Result<(), String> {
    // Se escribe aparte y se renombra para que el mod no lo lea a medias.
    let path = drl_protocol::control_file();
    let draft = path.with_extension("tmp");
    fs::write(&draft, name)
        .and_then(|()| fs::rename(&draft, &path))
        .map_err(|e| format!("no pude dar la orden: {e}"))
}

/// Da una orden al mod y espera a que la recoja.
pub fn send(name: &str) -> Result<(), String> {
    if Command::from_name(name).is_none() {
        return Err("orden desconocida".into());
    }
    if !mod_loaded() {
        return Err("el mod no está cargado".into());
    }
    write_order(name)?;
    for _ in 0..30 {
        thread::sleep(Duration::from_millis(100));
        if !drl_protocol::control_file().exists() {
            return Ok(());
        }
    }
    Err("el mod no ha recogido la orden en 3 segundos".into())
}

/// Pide al mod que se quite y espera a que la DLL salga del juego.
pub fn unload() -> Result<(), String> {
    if !mod_loaded() {
        println!("el mod no estaba cargado");
        return Ok(());
    }
    write_order("unload")?;
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(100));
        if process::find(GAME_PROCESS).is_none() {
            return Err("el juego se ha cerrado al quitar el mod".into());
        }
        if !mod_loaded() {
            println!("mod quitado");
            return Ok(());
        }
    }
    Err("el mod no se ha quitado en 10 segundos".into())
}
