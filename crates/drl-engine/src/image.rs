//! El ejecutable del juego tal como está cargado: dónde empieza, qué partes
//! puede escribir, que es donde viven los globales del motor, y cuáles son código.

use windows::Win32::System::LibraryLoader::GetModuleHandleW;

use crate::memory;

const PAGE: usize = 0x1000;
/// Bytes que se le enseñan a quien busca, a partir de cada posición.
pub const WINDOW: usize = 0x20;

pub struct Image {
    pub base: usize,
    /// Inicio y tamaño de cada sección escribible.
    writable: Vec<(usize, usize)>,
    /// Inicio y fin de cada sección ejecutable.
    code: Vec<(usize, usize)>,
}

impl Image {
    /// Dónde empieza el ejecutable del propio proceso.
    pub fn own_base() -> Option<usize> {
        // SAFETY: sin nombre devuelve el módulo del ejecutable, que no se descarga.
        let module = unsafe { GetModuleHandleW(None) }.ok()?;
        Some(module.0 as usize)
    }

    /// El ejecutable cargado en `base`, en el proceso que se esté leyendo.
    pub fn at(base: usize) -> Option<Self> {
        let pe = base + memory::u32_at(&memory::read::<4>(base + 0x3C)?, 0) as usize;
        let header = memory::read::<24>(pe)?;
        if &header[..4] != b"PE\0\0" {
            return None;
        }
        let count = memory::u16_at(&header, 6) as usize;
        let sections = pe + 24 + memory::u16_at(&header, 20) as usize;

        let mut writable = Vec::new();
        let mut code = Vec::new();
        for index in 0..count {
            let section = memory::read::<40>(sections + index * 40)?;
            let size = memory::u32_at(&section, 8) as usize;
            let start = base + memory::u32_at(&section, 12) as usize;
            let characteristics = memory::u32_at(&section, 36);
            if characteristics & 0x8000_0000 != 0 {
                writable.push((start, size));
            }
            if characteristics & 0x2000_0000 != 0 {
                code.push((start, start + size));
            }
        }
        Some(Self {
            base,
            writable,
            code,
        })
    }

    /// Inicio y fin de la sección de código que contiene `address`.
    pub fn code_section(&self, address: usize) -> Option<(usize, usize)> {
        let holds = |&&(start, end): &&(usize, usize)| (start..end).contains(&address);
        self.code.iter().find(holds).copied()
    }

    /// Recorre las partes escribibles de 8 en 8 bytes hasta que `accept`
    /// reconozca algo. Recibe la dirección y los `WINDOW` bytes que hay en ella.
    pub fn scan<T>(&self, mut accept: impl FnMut(usize, &[u8]) -> Option<T>) -> Option<T> {
        self.writable.iter().find_map(|&(start, size)| {
            let bytes = snapshot(start, size);
            (0..bytes.len().saturating_sub(WINDOW - 1))
                .step_by(8)
                .find_map(|offset| accept(start + offset, &bytes[offset..offset + WINDOW]))
        })
    }
}

/// Copia de una sección. Las páginas que no se puedan leer quedan a cero.
fn snapshot(start: usize, size: usize) -> Vec<u8> {
    let mut bytes = vec![0; size];
    for (index, page) in bytes.chunks_mut(PAGE).enumerate() {
        if !memory::read_into(start + index * PAGE, page) {
            page.fill(0);
        }
    }
    bytes
}
