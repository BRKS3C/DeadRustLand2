//! Dibuja el panel sin el juego y lo guarda en un BMP, para revisar el aspecto y
//! que la entrada llega.
//!
//! `cargo run -p drl-ui --example preview -- salida.bmp [escala] [acciones...]`
//!
//! Acciones: `x,y` pulsa ahí (píxeles) y `text:hola` escribe en lo que tenga el foco.

use std::error::Error;
use std::io::Write;
use std::{fs, thread, time::Duration};

use drl_ui::{Input, MouseButton, Screen, panel_size};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("falta el archivo de salida")?;
    let scale: f32 = args.next().map_or(Ok(1.0), |s| s.parse())?;

    let mut screen = Screen::new(scale)?;
    screen
        .panel()
        .set_status("Vista previa fuera del juego".into());
    screen.draw();

    for action in args {
        if let Some(text) = action.strip_prefix("text:") {
            text.chars().for_each(|c| screen.input(Input::Text(c)));
        } else {
            let (x, y) = action.split_once(',').ok_or("acción desconocida")?;
            let (x, y) = (x.parse()?, y.parse()?);
            screen.input(Input::PointerMoved { x, y });
            for pressed in [true, false] {
                let button = MouseButton::Left;
                screen.input(Input::PointerButton {
                    x,
                    y,
                    button,
                    pressed,
                });
            }
        }
        screen.draw();
    }
    // Margen para que terminen las transiciones de los controles.
    thread::sleep(Duration::from_millis(400));
    screen.draw();

    let panel = screen.panel();
    println!(
        "pulsaciones={} texto={:?} animando={:?}",
        panel.get_clicks(),
        panel.get_typed(),
        screen.idle_time()
    );

    let (width, height) = panel_size(scale);
    let data_size = width * height * 4;
    let mut file = fs::File::create(path)?;
    file.write_all(b"BM")?;
    for value in [54 + data_size, 0, 54, 40, width, height.wrapping_neg()] {
        file.write_all(&value.to_le_bytes())?;
    }
    file.write_all(&[1, 0, 32, 0])?;
    for value in [0, data_size, 0, 0, 0, 0] {
        file.write_all(&value.to_le_bytes())?;
    }
    let bgra: Vec<u8> = screen
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|&[r, g, b, a]| [b, g, r, a])
        .collect();
    file.write_all(&bgra)?;
    Ok(())
}
