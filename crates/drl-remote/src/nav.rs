//! Ir del menú principal a la partida, volver y cerrar el juego. Solo con el
//! teclado, así que no depende de la resolución, y mirando en qué pantalla se
//! está antes y después de cada paso.

use std::thread;
use std::time::{Duration, Instant};

use drl_launcher::process;
use drl_protocol::GAME_PROCESS;

use crate::game::{self, Target, Window};
use crate::input;
use crate::ui::{FRONT_END, PAUSE_MENU, Screen, Ui};

/// Entre mirada y mirada, y lo que tarda un menú en atender una tecla.
const PAUSE: Duration = Duration::from_millis(250);
/// Espera máxima para un cambio de menú.
const MENU: Duration = Duration::from_secs(5);
/// Espera máxima para una carga de mapa.
const LOADING: Duration = Duration::from_secs(120);
/// Flechas que llevan al extremo de cualquiera de estas listas, que no dan la
/// vuelta.
const TO_END: usize = 8;

/// Desde el menú principal, "Continuar partida" en tipo "Individual", hasta
/// tener personaje.
pub fn play() -> Result<(), String> {
    let ui = Ui::open()?;
    let screen = ui.look();
    if !screen.in_game() {
        continue_screen(&ui, &screen)?;
        choose_single_player(&ui)?;
        // Nunca se entra sin comprobarlo: otro tipo abre la partida a otros.
        let kind = ui.game_type()?;
        if kind != "Local" {
            return Err(format!("el tipo de partida sigue en {kind:?}"));
        }
        press("enter")?;
    }
    join(&ui)
}

/// Deja "Continuar partida" abierta con "Jugar" seleccionado.
fn continue_screen(ui: &Ui, screen: &Screen) -> Result<(), String> {
    if !screen.has(FRONT_END, "ContinueGame") {
        if !screen.is_main_menu() {
            return Err(format!("no estoy en el menú principal: {screen}"));
        }
        // "Continuar partida" es la primera de la lista.
        press_times("up", TO_END)?;
        press("enter")?;
        wait_for(ui, "\"Continuar partida\"", MENU, |s| {
            s.has(FRONT_END, "ContinueGame")
        })?;
    }
    press_times("up", 3)
}

/// Con "Jugar" seleccionado, pone el tipo de partida en "Individual" y vuelve.
fn choose_single_player(ui: &Ui) -> Result<(), String> {
    let before = ui.game_type()?;
    if before == "Local" {
        return Ok(());
    }
    // El juego lo recuerda: al acabar de probar hay que devolverlo.
    println!("tipo de partida: estaba en {before}, queda en Local (Individual)");
    // La fila de debajo es "Tipo de partida".
    press("down")?;
    for _ in 0..4 {
        press("left")?;
        if ui.game_type()? == "Local" {
            return press("up");
        }
    }
    Err("no pude poner el tipo de partida en Individual".into())
}

/// Espera a que cargue y pulsa `F` hasta tener personaje: la cinemática de
/// "Entrar en la partida" se queda ahí mientras no se pulse.
fn join(ui: &Ui) -> Result<(), String> {
    let begin = Instant::now();
    loop {
        let screen = ui.look();
        if screen.in_game() {
            if screen.has_pawn {
                println!("en partida en {:.1} s", begin.elapsed().as_secs_f32());
                return Ok(());
            }
            press("f")?;
        }
        if process::find(GAME_PROCESS).is_none() {
            return Err("el juego se ha cerrado".into());
        }
        if begin.elapsed() > LOADING {
            return Err(format!("no llegué a entrar en partida: {screen}"));
        }
        thread::sleep(PAUSE);
    }
}

/// Vuelve al menú principal desde donde se esté.
pub fn home() -> Result<(), String> {
    let ui = Ui::open()?;
    let screen = ui.look();
    if !screen.in_game() {
        // En otra pantalla del menú principal, Esc vuelve atrás.
        for _ in 0..4 {
            if ui.look().is_main_menu() {
                return Ok(());
            }
            press("esc")?;
            thread::sleep(Duration::from_millis(700));
        }
        return Err(format!("no llego al menú principal: {}", ui.look()));
    }
    if !screen.has_pawn {
        join(&ui)?;
    }
    open_pause(&ui)?;
    // "Volver al menú principal" es la última de la lista.
    press_times("down", TO_END)?;
    press("enter")?;
    wait_for(&ui, "la confirmación", MENU, |s| {
        s.dialogs.iter().any(|d| d.contains("ReturnToMenu"))
    })?;
    press("enter")?;
    let begin = Instant::now();
    wait_for(&ui, "el menú principal", LOADING, Screen::is_main_menu)?;
    println!(
        "en el menú principal en {:.1} s",
        begin.elapsed().as_secs_f32()
    );
    Ok(())
}

/// Abre el menú de pausa. Con otro menú del juego abierto, el primer Esc solo lo
/// cierra, y en la pantalla de muerte antes hay que reaparecer.
fn open_pause(ui: &Ui) -> Result<(), String> {
    for _ in 0..15 {
        let screen = ui.look();
        if screen.has(PAUSE_MENU, "PauseMain") {
            return Ok(());
        }
        press(if screen.dead { "enter" } else { "esc" })?;
        thread::sleep(Duration::from_millis(700));
    }
    Err(format!("no pude abrir la pausa: {}", ui.look()))
}

/// Cierra el juego. Si hay una partida, sale antes al menú principal, y quita el
/// mod si está cargado.
pub fn quit() -> Result<(), String> {
    if process::find(GAME_PROCESS).is_none() {
        println!("el juego ya estaba cerrado");
        return Ok(());
    }
    // Mientras arranca no se puede leer, y tampoco hay partida.
    if Ui::open().is_ok_and(|ui| ui.look().in_game()) {
        home()?;
    }
    if game::mod_loaded() {
        game::unload()?;
    }
    game::close()?;
    let begin = Instant::now();
    while process::find(GAME_PROCESS).is_some() {
        if begin.elapsed() > Duration::from_secs(60) {
            return Err("el juego no se ha cerrado en 60 segundos".into());
        }
        thread::sleep(PAUSE);
    }
    println!("juego cerrado en {:.1} s", begin.elapsed().as_secs_f32());
    Ok(())
}

/// Pulsa una tecla en el juego y deja que la atienda.
fn press(name: &str) -> Result<(), String> {
    input::key(&Window::in_front(Target::Game)?, name)?;
    thread::sleep(PAUSE);
    Ok(())
}

/// Flechas seguidas: el juego las atiende sin esperar entre una y otra.
fn press_times(name: &str, times: usize) -> Result<(), String> {
    for _ in 0..times {
        input::key(&Window::in_front(Target::Game)?, name)?;
    }
    thread::sleep(PAUSE);
    Ok(())
}

fn wait_for(
    ui: &Ui,
    what: &str,
    timeout: Duration,
    ready: impl Fn(&Screen) -> bool,
) -> Result<(), String> {
    let begin = Instant::now();
    loop {
        let screen = ui.look();
        if ready(&screen) {
            return Ok(());
        }
        if process::find(GAME_PROCESS).is_none() {
            return Err("el juego se ha cerrado".into());
        }
        if begin.elapsed() > timeout {
            return Err(format!("no llegó {what}: {screen}"));
        }
        thread::sleep(PAUSE);
    }
}
