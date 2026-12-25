//! Abre el juego y lo deja en el menú principal, saltando vídeos, título y
//! avisos con Intro. Mira en qué pantalla está antes de cada pulsación: en el
//! menú principal, Intro continuaría la partida.

use std::thread;
use std::time::{Duration, Instant};

use drl_launcher::{launch_game, process};
use drl_protocol::GAME_PROCESS;

use crate::game::{self, Target, Window};
use crate::input;
use crate::ui::{Screen, Ui};

/// Cuánto se espera como mucho.
const TIMEOUT: Duration = Duration::from_secs(180);
/// Entre mirada y mirada.
const PAUSE: Duration = Duration::from_millis(400);
/// Mientras no se puede leer el juego, solo se pulsa Intro durante este rato
/// desde que aparece la ventana: es cuando pasan los vídeos, y el menú
/// principal todavía no puede haber salido.
const BLIND: Duration = Duration::from_secs(10);
/// Miradas seguidas en el menú principal para darlo por bueno: un aviso puede
/// tardar un instante en ponerse encima.
const SETTLED: u32 = 3;

pub fn run() -> Result<(), String> {
    let begin = Instant::now();
    if process::find(GAME_PROCESS).is_none() {
        launch_game()?;
    }

    let mut ui = None;
    let mut shown_at = None;
    let mut last = Screen::default();
    let mut settled = 0;
    while begin.elapsed() < TIMEOUT {
        thread::sleep(PAUSE);
        if process::find(GAME_PROCESS).is_none() {
            // Antes de que aparezca es normal; después, se ha cerrado.
            if shown_at.is_some() {
                return Err("el juego se ha cerrado".into());
            }
            continue;
        }
        if game::locked() {
            return Err("la pantalla está bloqueada".into());
        }
        // Sin ventana todavía, o algo por delante: se vuelve a intentar.
        let Ok(window) = Window::in_front(Target::Game) else {
            continue;
        };
        let shown_at = *shown_at.get_or_insert_with(Instant::now);
        if ui.is_none() {
            ui = Ui::open().ok();
        }

        let press = match &ui {
            Some(ui) => {
                let screen = ui.look();
                if screen != last {
                    println!("{:5.1} s  {screen}", begin.elapsed().as_secs_f32());
                    last = screen;
                }
                if last.is_main_menu() {
                    settled += 1;
                    if settled == SETTLED {
                        println!("menú principal en {:.1} s", begin.elapsed().as_secs_f32());
                        return Ok(());
                    }
                    false
                } else {
                    settled = 0;
                    // Cargando, sin nombre o `Untitled`; en el menú, `EntryMap`.
                    // Cualquier otro mundo es una partida: ahí no se pulsa nada.
                    if !matches!(last.world.as_str(), "" | "Untitled" | "EntryMap") {
                        return Err(format!("el juego está en partida ({})", last.world));
                    }
                    true
                }
            }
            None => shown_at.elapsed() < BLIND,
        };
        if press {
            input::key(&window, "enter")?;
        }
    }
    game::print_state();
    Err("no llegué al menú principal a tiempo".into())
}
