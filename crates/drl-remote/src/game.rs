//! Las ventanas que se manejan (la del juego y las de Steam) y cargar o quitar
//! el mod.

use std::path::Path;
use std::process::{self as os_process, Stdio};
use std::thread;
use std::time::Duration;
use std::{env, fs};

use drl_launcher::process;
use drl_protocol::{AGENT_DLL, Command, GAME_PROCESS};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetClientRect, GetForegroundWindow, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW, SW_RESTORE,
    SetForegroundWindow, ShowWindow, WM_CLOSE,
};
use windows::core::{BOOL, Owned, PWSTR};

use crate::{input, screen};

/// Los programas de Steam. Sus avisos detienen las pruebas si nadie los acepta,
/// así que sus ventanas también se pueden manejar.
const STEAM: [&str; 2] = ["steam.exe", "steamwebhelper.exe"];
/// Las ventanas más pequeñas que esto de lado no son de ningún aviso.
const SMALLEST: i32 = 100;

/// Sin esto Windows escala las posiciones en pantallas con zoom.
pub fn use_real_pixels() {
    // SAFETY: solo cambia cómo ve este proceso las coordenadas.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// Con la pantalla bloqueada no se puede capturar ni enviar entrada.
pub fn locked() -> bool {
    process::find("LogonUI.exe").is_some()
}

/// A quién van las capturas y la entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Game,
    Steam,
}

#[derive(Clone, Copy)]
pub struct Window {
    pub handle: HWND,
}

impl Window {
    fn find(target: Target) -> Result<Self, String> {
        match target {
            Target::Game => {
                let pid = process::find(GAME_PROCESS).ok_or("el juego no está abierto")?;
                let handle = process::main_window(pid).ok_or("el juego aún no tiene ventana")?;
                Ok(Self { handle })
            }
            // La que está por encima de las demás de Steam: un aviso recién
            // abierto.
            Target::Steam => steam_windows()
                .first()
                .copied()
                .ok_or_else(|| "Steam no tiene ninguna ventana a la vista".into()),
        }
    }

    /// La ventana pedida, ya en primer plano. Falla antes que mandar nada a otro
    /// programa.
    pub fn in_front(target: Target) -> Result<Self, String> {
        if locked() {
            return Err("la pantalla está bloqueada".into());
        }
        let window = Self::find(target)?;
        if !window.is_in_front() {
            window.bring_to_front();
            thread::sleep(Duration::from_millis(800));
        }
        if !window.is_in_front() {
            return Err("Windows no dejó poner la ventana delante".into());
        }
        Ok(window)
    }

    pub fn is_in_front(self) -> bool {
        // SAFETY: solo consulta.
        unsafe { GetForegroundWindow() == self.handle }
    }

    fn title(self) -> String {
        let mut text = [0; 200];
        // SAFETY: escribe como mucho lo que cabe en `text`.
        let length = unsafe { GetWindowTextW(self.handle, &mut text) };
        String::from_utf16_lossy(&text[..length.max(0) as usize])
    }

    fn bring_to_front(self) {
        // SAFETY: las ventanas pueden desaparecer, y entonces no hacen nada.
        unsafe {
            if IsIconic(self.handle).as_bool() {
                let _ = ShowWindow(self.handle, SW_RESTORE);
            }
            // Windows solo deja cambiar la ventana activa a quien comparte la
            // entrada con la actual.
            let front = GetWindowThreadProcessId(GetForegroundWindow(), None);
            let own = GetCurrentThreadId();
            let _ = AttachThreadInput(own, front, true);
            input::tap_alt();
            let _ = SetForegroundWindow(self.handle);
            let _ = BringWindowToTop(self.handle);
            let _ = AttachThreadInput(own, front, false);
        }
    }

    /// Posición y tamaño del interior de la ventana, en píxeles de pantalla.
    pub fn area(self) -> Result<RECT, String> {
        let mut size = RECT::default();
        let mut origin = POINT::default();
        // SAFETY: las dos funciones solo escriben en lo que se les pasa.
        unsafe {
            GetClientRect(self.handle, &mut size).map_err(|e| e.to_string())?;
            if !ClientToScreen(self.handle, &mut origin).as_bool() {
                return Err("no pude situar la ventana".into());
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

/// Nombre del ejecutable de un proceso.
fn executable(pid: u32) -> Option<String> {
    let mut path = [0; 1024];
    let mut length = path.len() as u32;
    // SAFETY: el identificador se cierra al salir y `length` dice lo que cabe.
    unsafe {
        let process = Owned::new(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        QueryFullProcessImageNameW(
            *process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
        .ok()?;
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    Some(Path::new(&path).file_name()?.to_string_lossy().into_owned())
}

/// Las ventanas de Steam a la vista, de delante hacia atrás.
fn steam_windows() -> Vec<Window> {
    unsafe extern "system" fn visit(handle: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` apunta al vector que vive mientras dura `EnumWindows`.
        let found = unsafe { &mut *(found.0 as *mut Vec<Window>) };
        let mut pid = 0;
        // SAFETY: solo consultas.
        let visible = unsafe {
            GetWindowThreadProcessId(handle, Some(&mut pid));
            IsWindowVisible(handle).as_bool()
        };
        let window = Window { handle };
        let large = window.area().is_ok_and(|area| {
            area.right - area.left >= SMALLEST && area.bottom - area.top >= SMALLEST
        });
        let steam = executable(pid)
            .is_some_and(|name| STEAM.iter().any(|steam| name.eq_ignore_ascii_case(steam)));
        if visible && large && steam {
            found.push(window);
        }
        true.into()
    }

    let mut found: Vec<Window> = Vec::new();
    // SAFETY: el puntero a `found` es válido durante toda la llamada.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&raw mut found as isize)) };
    found
}

/// Pide a la ventana del juego que se cierre, como con Alt+F4.
pub fn close() -> Result<(), String> {
    let window = Window::find(Target::Game)?;
    // SAFETY: solo deja un mensaje en la cola de la ventana.
    unsafe { PostMessageW(Some(window.handle), WM_CLOSE, WPARAM(0), LPARAM(0)) }
        .map_err(|e| format!("no pude pedir que se cierre: {e}"))
}

pub fn mod_loaded() -> bool {
    process::find(GAME_PROCESS)
        .is_some_and(|pid| process::has_module(pid, AGENT_DLL).unwrap_or(false))
}

pub fn print_state() {
    println!("pantalla bloqueada: {}", locked());
    // Una ventana de administrador no admite entrada de un programa normal.
    let admin = process::find("consent.exe").is_some();
    println!("pidiendo permiso de administrador: {admin}");
    for window in steam_windows() {
        let size = window
            .area()
            .map_or((0, 0), |a| (a.right - a.left, a.bottom - a.top));
        println!(
            "ventana de Steam: {:?}, {}x{}",
            window.title(),
            size.0,
            size.1
        );
    }
    match Window::find(Target::Game) {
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
