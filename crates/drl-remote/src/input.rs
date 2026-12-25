//! Teclado y ratón simulados, como si los moviera el jugador.

use std::thread;
use std::time::Duration;

use drl_protocol::MENU_KEY;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_CHAR, MAPVK_VK_TO_VSC,
    MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, MapVirtualKeyExW, SendInput, VIRTUAL_KEY, VK_DOWN, VK_ESCAPE,
    VK_LCONTROL, VK_LEFT, VK_LSHIFT, VK_MENU, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, SetCursorPos};

use crate::game::Window;

/// Margen para que la ventana atienda cada paso.
const STEP: Duration = Duration::from_millis(80);

fn send(input: INPUT) -> Result<(), String> {
    // SAFETY: se envía una sola estructura con su tamaño.
    let sent = unsafe { SendInput(&[input], size_of::<INPUT>() as i32) };
    if sent == 1 {
        Ok(())
    } else {
        Err("Windows rechazó la entrada".into())
    }
}

fn keyboard(key: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: scan,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn mouse(dx: i32, dy: i32, data: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as u32,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

/// Pulsación de Alt: hace que Windows deje cambiar de ventana.
pub fn tap_alt() {
    let _ = send(keyboard(VK_MENU, 0, KEYBD_EVENT_FLAGS(0)));
    let _ = send(keyboard(VK_MENU, 0, KEYEVENTF_KEYUP));
}

/// Pulsa las teclas a la vez (`shift+w`), las mantiene ese tiempo y las suelta.
pub fn hold(window: &Window, names: &str, time: Duration) -> Result<(), String> {
    let keys = names
        .split('+')
        .map(|name| find_key(window, name))
        .collect::<Result<Vec<_>, _>>()?;
    for &(key, scan, flags) in &keys {
        send(keyboard(key, scan, flags))?;
    }
    thread::sleep(time);
    for &(key, scan, flags) in keys.iter().rev() {
        send(keyboard(key, scan, flags | KEYEVENTF_KEYUP))?;
    }
    thread::sleep(STEP);
    Ok(())
}

/// Un toque corto.
pub fn key(window: &Window, name: &str) -> Result<(), String> {
    hold(window, name, STEP)
}

/// El código, el código de hardware y las marcas de una tecla por su nombre.
fn find_key(window: &Window, name: &str) -> Result<(VIRTUAL_KEY, u16, KEYBD_EVENT_FLAGS), String> {
    // SAFETY: solo consulta la distribución de teclado de la ventana.
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(window.handle, None)) };
    // La tecla que escribe el carácter, buscada igual que lo hace el mod.
    let writing = |wanted: char| {
        (1..=255u16).map(VIRTUAL_KEY).find(|key| {
            // SAFETY: solo consulta.
            let code =
                unsafe { MapVirtualKeyExW(u32::from(key.0), MAPVK_VK_TO_CHAR, Some(layout)) };
            char::from_u32(code & 0x7FFF_FFFF).is_some_and(|c| c.eq_ignore_ascii_case(&wanted))
        })
    };
    let (key, extended) = match name {
        "menu" => (writing(MENU_KEY), false),
        "esc" => (Some(VK_ESCAPE), false),
        "enter" => (Some(VK_RETURN), false),
        "tab" => (Some(VK_TAB), false),
        "space" => (Some(VK_SPACE), false),
        "shift" => (Some(VK_LSHIFT), false),
        "ctrl" => (Some(VK_LCONTROL), false),
        "up" => (Some(VK_UP), true),
        "down" => (Some(VK_DOWN), true),
        "left" => (Some(VK_LEFT), true),
        "right" => (Some(VK_RIGHT), true),
        other => {
            let mut characters = other.chars();
            match (characters.next(), characters.next()) {
                (Some(c), None) => (writing(c), false),
                _ => return Err(format!("tecla desconocida: {other}")),
            }
        }
    };
    let key = key.ok_or_else(|| format!("el teclado del juego no tiene la tecla {name}"))?;
    // SAFETY: solo consulta.
    let scan = unsafe { MapVirtualKeyExW(u32::from(key.0), MAPVK_VK_TO_VSC, Some(layout)) } as u16;
    let flags = if extended {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    Ok((key, scan, flags))
}

pub fn text(text: &str) -> Result<(), String> {
    for unit in text.encode_utf16() {
        send(keyboard(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE))?;
        send(keyboard(
            VIRTUAL_KEY(0),
            unit,
            KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
        ))?;
        thread::sleep(Duration::from_millis(20));
    }
    thread::sleep(STEP);
    Ok(())
}

pub fn move_to(window: &Window, x: i32, y: i32) -> Result<(), String> {
    let area = window.area()?;
    // Fuera de ella se pulsaría en otro programa.
    if !(0..area.right - area.left).contains(&x) || !(0..area.bottom - area.top).contains(&y) {
        return Err(format!("{x},{y} queda fuera de la ventana"));
    }
    // SAFETY: mueve el puntero; la ventana está delante.
    unsafe { SetCursorPos(area.left + x, area.top + y) }.map_err(|e| e.to_string())?;
    // Un movimiento nulo para que la ventana reciba el aviso.
    send(mouse(0, 0, 0, MOUSEEVENTF_MOVE))?;
    thread::sleep(STEP);
    Ok(())
}

pub fn move_by(dx: i32, dy: i32) -> Result<(), String> {
    send(mouse(dx, dy, 0, MOUSEEVENTF_MOVE))?;
    thread::sleep(STEP);
    Ok(())
}

fn button(flags: MOUSE_EVENT_FLAGS) -> Result<(), String> {
    send(mouse(0, 0, 0, flags))?;
    thread::sleep(STEP);
    Ok(())
}

pub fn click(window: &Window, x: i32, y: i32) -> Result<(), String> {
    move_to(window, x, y)?;
    button(MOUSEEVENTF_LEFTDOWN)?;
    button(MOUSEEVENTF_LEFTUP)
}

pub fn drag(window: &Window, from: (i32, i32), to: (i32, i32)) -> Result<(), String> {
    const STEPS: i32 = 8;
    move_to(window, from.0, from.1)?;
    button(MOUSEEVENTF_LEFTDOWN)?;
    for step in 1..=STEPS {
        let at = |a: i32, b: i32| a + (b - a) * step / STEPS;
        move_to(window, at(from.0, to.0), at(from.1, to.1))?;
    }
    button(MOUSEEVENTF_LEFTUP)
}

pub fn wheel(window: &Window, x: i32, y: i32, notches: i32) -> Result<(), String> {
    move_to(window, x, y)?;
    send(mouse(0, 0, notches * 120, MOUSEEVENTF_WHEEL))?;
    thread::sleep(STEP);
    Ok(())
}
