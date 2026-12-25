//! Ir del menú principal a la partida (la mía o la de otro), volver, cambiar de
//! matazombis y cerrar el juego. Solo con el teclado, así que no depende de la
//! resolución, y mirando en qué pantalla se está antes y después de cada paso.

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

/// Desde el menú principal, "Continuar partida" hasta tener personaje: en tipo
/// "Individual" o, con `public`, abriendo una sala pública.
pub fn play(public: bool) -> Result<(), String> {
    let ui = Ui::open()?;
    let screen = ui.look();
    if !screen.in_game() {
        let wanted = if public { "HostPublic" } else { "Local" };
        continue_screen(&ui, &screen)?;
        choose_game_type(&ui, wanted)?;
        // Nunca se entra sin comprobarlo: otro tipo cambia quién puede entrar.
        let kind = ui.game_type()?;
        if kind != wanted {
            return Err(format!("el tipo de partida sigue en {kind:?}"));
        }
        press("enter")?;
    }
    join(&ui)
}

/// Desde el menú principal, "Unirse a la partida" y "Partida rápida": entra en
/// la sala pública de otro.
pub fn quick_match() -> Result<(), String> {
    let ui = Ui::open()?;
    let screen = ui.look();
    if !screen.is_main_menu() {
        return Err(format!("no estoy en el menú principal: {screen}"));
    }
    // Es la segunda de la lista.
    press_times("up", TO_END)?;
    press("down")?;
    press("enter")?;
    wait_for(&ui, "\"Unirse a la partida\"", MENU, |s| {
        s.has(FRONT_END, "JoinGame")
    })?;
    // "Partida rápida" está arriba; debajo, los amigos.
    press_times("up", TO_END)?;
    press("enter")?;
    let begin = Instant::now();
    loop {
        thread::sleep(PAUSE);
        let screen = ui.look();
        if screen.in_game() {
            return join(&ui);
        }
        let refused = screen.dialogs.iter().find(|d| !d.contains("Spinner"));
        if let Some(dialog) = refused {
            press("esc")?;
            return Err(format!("no pude entrar en ninguna sala ({dialog})"));
        }
        if process::find(GAME_PROCESS).is_none() {
            return Err("el juego se ha cerrado".into());
        }
        if begin.elapsed() > LOADING {
            press("esc")?;
            return Err(format!("no apareció ninguna sala: {screen}"));
        }
    }
}

/// Desde el menú principal, elegir el primer o el segundo matazombis.
pub fn slayer(number: usize) -> Result<(), String> {
    // Los huecos siguientes crean uno nuevo.
    if !(1..=2).contains(&number) {
        return Err("solo se elige entre el matazombis 1 y el 2".into());
    }
    let ui = Ui::open()?;
    let screen = ui.look();
    if !screen.is_main_menu() {
        return Err(format!("no estoy en el menú principal: {screen}"));
    }
    // "Matazombis" es la cuarta de la lista.
    press_times("up", TO_END)?;
    press_times("down", 3)?;
    press("enter")?;
    wait_for(&ui, "\"Matazombis\"", MENU, |s| {
        s.has(FRONT_END, "CharacterProfiles")
    })?;
    press_times("up", TO_END)?;
    press_times("down", number - 1)?;
    press("enter")?;
    thread::sleep(Duration::from_secs(2));
    if ui.look().has(FRONT_END, "CharacterProfiles") {
        press("esc")?;
    }
    wait_for(&ui, "el menú principal", MENU, Screen::is_main_menu)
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

/// Con "Jugar" seleccionado, pone ese tipo de partida y vuelve.
fn choose_game_type(ui: &Ui, wanted: &str) -> Result<(), String> {
    let before = ui.game_type()?;
    if before == wanted {
        return Ok(());
    }
    // El juego lo recuerda: al acabar de probar hay que devolverlo.
    println!("tipo de partida: estaba en {before}, queda en {wanted}");
    // La fila de debajo es "Tipo de partida". La lista no da la vuelta.
    press("down")?;
    for key in ["left", "right"] {
        for _ in 0..4 {
            press(key)?;
            if ui.game_type()? == wanted {
                return press("up");
            }
        }
    }
    Err(format!("no pude poner el tipo de partida en {wanted}"))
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
