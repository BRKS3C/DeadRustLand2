//! Maneja el juego desde la terminal, para probar el mod sin estar delante.
//! Es una herramienta de desarrollo: no forma parte del mod.
//!
//! `drl-remote acción [acción...]`, en orden y parando en la primera que falle:
//!
//! - `state`: qué hay abierto ahora mismo.
//! - `load` / `unload`: cargar o quitar el mod.
//! - `cmd:NOMBRE`: dar una orden al mod cargado (por ejemplo, `cmd:inspect`).
//! - `key:NOMBRE`: `menu`, `esc`, `enter`, `tab`, `space`, `up`, `down`,
//!   `left`, `right` o un solo carácter.
//! - `text:HOLA`: escribir.
//! - `move:x,y`, `click:x,y`, `drag:x1,y1,x2,y2`, `wheel:x,y,muescas`.
//! - `rel:dx,dy`: mover el ratón en relativo (cuando el juego lo tiene atrapado).
//! - `wait:ms`.
//! - `shot:archivo.png`: captura a mitad de tamaño.
//!   `shot:archivo.png@x,y,ancho,alto`: un recorte a tamaño real.
//!
//! Las posiciones son píxeles reales de la ventana del juego. La entrada y las
//! capturas solo se hacen con el juego delante.

mod game;
mod input;
mod screen;

use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use game::Game;

fn main() -> ExitCode {
    game::use_real_pixels();
    for action in std::env::args().skip(1) {
        if let Err(message) = run(&action) {
            eprintln!("{action}: {message}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

fn run(action: &str) -> Result<(), String> {
    let (name, argument) = action.split_once(':').unwrap_or((action, ""));
    match name {
        "state" => game::print_state(),
        "load" => game::load()?,
        "unload" => game::unload()?,
        "cmd" => game::send(argument)?,
        "wait" => {
            let millis = argument.parse().map_err(|_| "se esperaba wait:ms")?;
            thread::sleep(Duration::from_millis(millis));
        }
        "key" => input::key(&Game::in_front()?, argument)?,
        "text" => {
            Game::in_front()?;
            input::text(argument)?;
        }
        "move" => {
            let [x, y] = numbers(argument)?;
            input::move_to(&Game::in_front()?, x, y)?;
        }
        "rel" => {
            let [dx, dy] = numbers(argument)?;
            Game::in_front()?;
            input::move_by(dx, dy)?;
        }
        "click" => {
            let [x, y] = numbers(argument)?;
            input::click(&Game::in_front()?, x, y)?;
        }
        "drag" => {
            let [x1, y1, x2, y2] = numbers(argument)?;
            input::drag(&Game::in_front()?, (x1, y1), (x2, y2))?;
        }
        "wheel" => {
            let [x, y, notches] = numbers(argument)?;
            input::wheel(&Game::in_front()?, x, y, notches)?;
        }
        "shot" => {
            let (path, region) = match argument.split_once('@') {
                Some((path, region)) => (path, Some(numbers(region)?)),
                None => (argument, None),
            };
            screen::shot(&Game::in_front()?, path, region)?;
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
