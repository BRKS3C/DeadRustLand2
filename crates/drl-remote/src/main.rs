//! Maneja el juego (y los avisos de Steam) desde la terminal, para probar el mod
//! sin estar delante.
//! Es una herramienta de desarrollo: no forma parte del mod.
//!
//! `drl-remote acción [acción...]`, en orden y parando en la primera que falle:
//!
//! - `state`: qué hay abierto ahora mismo, incluidos los avisos que esperan.
//! - `start`: abrir el juego y dejarlo en el menú principal, saltando vídeos,
//!   título y avisos.
//! - `screen`: mundo, menús y avisos del juego, leídos de su memoria (no hace
//!   falta el mod).
//! - `play`: desde el menú principal, entrar en mi partida hasta tener
//!   personaje, en tipo "Individual"; `play:public`, abriendo una sala pública.
//! - `join`: desde el menú principal, entrar en la sala pública de otro
//!   ("Partida rápida").
//! - `slayer:1` / `slayer:2`: desde el menú principal, cambiar de matazombis.
//! - `players`: vida, stamina y posición de cada jugador, leídas desde fuera.
//! - `monitor` / `report`: medir mi stamina mientras se hacen las acciones que
//!   van en medio y decir el mínimo y el máximo.
//! - `enemies`: cuántos enemigos vivos hay y los más cercanos.
//! - `approach`: ir hasta el zombi vivo más cercano, para que pegue.
//! - `names:TEXTO`: los nombres del motor que lo contienen (clases, rutas...),
//!   para investigar.
//! - `show:Clase`: los valores de ahora de cada objeto de esa clase o de una
//!   hija, leídos desde fuera (`show:MeleeWeaponItemActor`).
//! - `home`: volver al menú principal.
//! - `quit`: cerrar el juego, pasando antes por el menú principal.
//! - `win:steam` / `win:game`: a qué ventana van las capturas y la entrada de
//!   las acciones siguientes (al empezar, la del juego).
//! - `load` / `unload`: cargar o quitar el mod.
//! - `cmd:NOMBRE`: dar una orden al mod cargado (`cmd:inspect`,
//!   `cmd:godmode:on`, `cmd:bring@258:on`; ver `Order::parse`).
//! - `key:NOMBRE`: `menu`, `esc`, `enter`, `tab`, `space`, `shift`, `ctrl`,
//!   `up`, `down`, `left`, `right` o un solo carácter.
//! - `hold:NOMBRE,ms`: mantenerla pulsada; varias a la vez con `+`
//!   (`hold:shift+w,2000`).
//! - `text:HOLA`: escribir.
//! - `move:x,y`, `click:x,y`, `drag:x1,y1,x2,y2`, `wheel:x,y,muescas`.
//! - `rel:dx,dy`: mover el ratón en relativo (cuando el juego lo tiene atrapado).
//! - `wait:ms`.
//! - `shot:archivo.png`: captura a mitad de tamaño.
//!   `shot:archivo.png@x,y,ancho,alto`: un recorte a tamaño real.
//!
//! Las posiciones son píxeles reales de la ventana elegida. La entrada y las
//! capturas solo se hacen con ella delante.

mod game;
mod input;
mod nav;
mod players;
mod screen;
mod start;
mod ui;

use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use game::{Target, Window};

fn main() -> ExitCode {
    game::use_real_pixels();
    let mut target = Target::Game;
    let mut monitor = None;
    for action in std::env::args().skip(1) {
        let done = match action.as_str() {
            "monitor" => players::Monitor::start().map(|started| monitor = Some(started)),
            "report" => monitor.take().map_or(Ok(()), players::Monitor::report),
            _ => run(&action, &mut target),
        };
        if let Err(message) = done {
            eprintln!("{action}: {message}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn run(action: &str, target: &mut Target) -> Result<(), String> {
    let (name, argument) = action.split_once(':').unwrap_or((action, ""));
    match name {
        "state" => game::print_state(),
        "screen" => println!("{}", ui::Ui::open()?.look()),
        "start" => start::run()?,
        "play" => match argument {
            "" => nav::play(false)?,
            "public" => nav::play(true)?,
            _ => return Err("se esperaba play o play:public".into()),
        },
        "join" => nav::quick_match()?,
        "slayer" => nav::slayer(argument.parse().map_err(|_| "se esperaba slayer:N")?)?,
        "players" => players::print()?,
        "approach" => players::approach()?,
        "enemies" => players::enemies()?,
        "show" => players::show(argument)?,
        "names" => {
            let ui = ui::Ui::open()?;
            for (_, name) in ui.engine().names.search(|name| name.contains(argument)) {
                println!("{name}");
            }
        }
        "home" => nav::home()?,
        "quit" => nav::quit()?,
        "win" => {
            *target = match argument {
                "game" => Target::Game,
                "steam" => Target::Steam,
                _ => return Err("se esperaba win:game o win:steam".into()),
            };
        }
        "load" => game::load()?,
        "unload" => game::unload()?,
        "cmd" => game::send(argument)?,
        "wait" => {
            let millis = argument.parse().map_err(|_| "se esperaba wait:ms")?;
            thread::sleep(Duration::from_millis(millis));
        }
        "key" => input::key(&Window::in_front(*target)?, argument)?,
        "hold" => {
            let (keys, millis) = argument
                .rsplit_once(',')
                .ok_or("se esperaba hold:tecla,ms")?;
            let millis = millis.parse().map_err(|_| "se esperaba hold:tecla,ms")?;
            let time = Duration::from_millis(millis);
            input::hold(&Window::in_front(*target)?, keys, time)?;
        }
        "text" => {
            Window::in_front(*target)?;
            input::text(argument)?;
        }
        "move" => {
            let [x, y] = numbers(argument)?;
            input::move_to(&Window::in_front(*target)?, x, y)?;
        }
        "rel" => {
            let [dx, dy] = numbers(argument)?;
            Window::in_front(*target)?;
            input::move_by(dx, dy)?;
        }
        "click" => {
            let [x, y] = numbers(argument)?;
            input::click(&Window::in_front(*target)?, x, y)?;
        }
        "drag" => {
            let [x1, y1, x2, y2] = numbers(argument)?;
            input::drag(&Window::in_front(*target)?, (x1, y1), (x2, y2))?;
        }
        "wheel" => {
            let [x, y, notches] = numbers(argument)?;
            input::wheel(&Window::in_front(*target)?, x, y, notches)?;
        }
        "shot" => {
            let (path, region) = match argument.split_once('@') {
                Some((path, region)) => (path, Some(numbers(region)?)),
                None => (argument, None),
            };
            screen::shot(&Window::in_front(*target)?, path, region)?;
        }
        _ => return Err("acción desconocida".into()),
    }
    Ok(())
}

fn numbers<const N: usize>(text: &str) -> Result<[i32; N], String> {
    let values: Vec<i32> = text
        .split(',')
        .map(|part| part.trim().parse())
        .collect::<Result<_, _>>()
        .map_err(|_| format!("números no válidos: {text}"))?;
    values
        .try_into()
        .map_err(|_| format!("se esperaban {N} números: {text}"))
}
