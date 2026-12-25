//! Capturas de la ventana elegida.

use std::ffi::c_void;
use std::fs::File;
use std::io::BufWriter;
use std::ptr;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetDC, HDC, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, DI_NORMAL, DrawIconEx, GetCursorInfo, GetIconInfo, HICON, ICONINFO,
};

use crate::game::Window;

/// El puntero de Windows, si se está viendo.
fn cursor() -> Option<CURSORINFO> {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: solo escribe en `info`, que declara su tamaño.
    unsafe { GetCursorInfo(&mut info) }.ok()?;
    (info.flags.0 & CURSOR_SHOWING.0 != 0 && !info.hCursor.is_invalid()).then_some(info)
}

pub fn describe_cursor() -> String {
    cursor().map_or_else(
        || "oculto".into(),
        |c| format!("visible en {},{}", c.ptScreenPos.x, c.ptScreenPos.y),
    )
}

/// Las capturas de pantalla no incluyen el puntero: se pinta encima.
fn draw_cursor(target: HDC, area: RECT) {
    let Some(info) = cursor() else {
        return;
    };
    let icon = HICON(info.hCursor.0);
    let mut details = ICONINFO::default();
    // SAFETY: los dos mapas de bits que entrega `GetIconInfo` se borran aquí.
    unsafe {
        if GetIconInfo(icon, &mut details).is_err() {
            return;
        }
        let x = info.ptScreenPos.x - area.left - details.xHotspot as i32;
        let y = info.ptScreenPos.y - area.top - details.yHotspot as i32;
        let _ = DrawIconEx(target, x, y, icon, 0, 0, 0, None, DI_NORMAL);
        let _ = DeleteObject(details.hbmMask.into());
        let _ = DeleteObject(details.hbmColor.into());
    }
}

/// Los píxeles de una zona de la pantalla, en BGRA y fila a fila.
fn grab(area: RECT) -> Result<Vec<u8>, String> {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // de arriba abajo
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    // SAFETY: todo lo que se crea se libera, y el búfer se copia antes de
    // borrar el mapa de bits que lo contiene.
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let mut bits: *mut c_void = ptr::null_mut();
        let result = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|e| e.to_string())
            .and_then(|bitmap| {
                let previous = SelectObject(memory, bitmap.into());
                let copied = BitBlt(
                    memory,
                    0,
                    0,
                    width,
                    height,
                    Some(screen),
                    area.left,
                    area.top,
                    SRCCOPY | CAPTUREBLT,
                );
                let pixels = copied.map_err(|e| e.to_string()).map(|()| {
                    draw_cursor(memory, area);
                    let _ = GdiFlush();
                    let length = width as usize * height as usize * 4;
                    std::slice::from_raw_parts(bits.cast::<u8>(), length).to_vec()
                });
                SelectObject(memory, previous);
                let _ = DeleteObject(bitmap.into());
                pixels
            });
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        result
    }
}

/// Guarda la ventana entera a mitad de tamaño, o el recorte `[x, y, ancho, alto]`
/// a tamaño real.
pub fn shot(target: &Window, path: &str, region: Option<[i32; 4]>) -> Result<(), String> {
    let window = target.area()?;
    let (area, shrink) = match region {
        Some([x, y, width, height]) => {
            let left = window.left + x.clamp(0, window.right - window.left - 1);
            let top = window.top + y.clamp(0, window.bottom - window.top - 1);
            let area = RECT {
                left,
                top,
                right: (left + width.max(1)).min(window.right),
                bottom: (top + height.max(1)).min(window.bottom),
            };
            (area, 1)
        }
        None => (window, 2),
    };

    let bgra = grab(area)?;
    let width = (area.right - area.left) as usize;
    let height = (area.bottom - area.top) as usize;
    let (small_width, small_height) = (width / shrink, height / shrink);

    let mut rgb = Vec::with_capacity(small_width * small_height * 3);
    for row in 0..small_height {
        for column in 0..small_width {
            // Media del cuadrado que se reduce a un píxel; el orden pasa a RGB.
            for channel in [2, 1, 0] {
                let sum: u32 = (0..shrink * shrink)
                    .map(|i| {
                        let y = row * shrink + i / shrink;
                        let x = column * shrink + i % shrink;
                        u32::from(bgra[(y * width + x) * 4 + channel])
                    })
                    .sum();
                rgb.push((sum / (shrink * shrink) as u32) as u8);
            }
        }
    }

    let file = File::create(path).map_err(|e| format!("no pude crear {path}: {e}"))?;
    let mut encoder = png::Encoder::new(
        BufWriter::new(file),
        small_width as u32,
        small_height as u32,
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(&rgb))
        .map_err(|e| format!("no pude guardar la captura: {e}"))?;
    println!("captura {small_width}x{small_height} en {path}");
    Ok(())
}
