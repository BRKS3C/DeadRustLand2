//! `FNamePool`, la tabla con todos los nombres del motor.
//!
//! Empieza con un cerrojo (8 bytes), el bloque en uso (`u32`), cuánto se ha
//! gastado de él (`u32`) y la lista de bloques. Cada entrada es una cabecera de
//! 16 bits (ancho y longitud) seguida del texto, alineada a 2 bytes. Un
//! identificador es `bloque << 16 | posición / 2`.

use crate::image::Image;
use crate::memory;

const STRIDE: usize = 2;
const BLOCK_BYTES: u32 = 0x2_0000;
const MAX_BLOCKS: u32 = 8192;
const BLOCKS_OFFSET: usize = 0x10;

/// Un nombre tal como lo guardan los objetos.
#[derive(Debug, Clone, Copy)]
pub struct Name {
    pub id: u32,
    /// 0 si no lleva sufijo; si no, el sufijo más uno.
    pub number: u32,
}

impl Name {
    /// Los ocho bytes de un `FName`.
    pub fn from_bytes(bytes: [u8; 8]) -> Self {
        Self {
            id: memory::u32_at(&bytes, 0),
            number: memory::u32_at(&bytes, 4),
        }
    }
}

pub struct NamePool {
    pub address: usize,
}

impl NamePool {
    /// Busca la lista de bloques cuyo primer bloque empieza por los dos
    /// primeros nombres del motor.
    pub fn find(image: &Image) -> Option<Self> {
        image.scan(|address, window| {
            // `address` sería el contador de bloques y justo detrás la lista.
            let current = memory::u32_at(window, 0);
            let cursor = memory::u32_at(window, 4);
            let first = memory::u64_at(window, 8) as usize;
            let fits = current < MAX_BLOCKS && cursor != 0 && cursor <= BLOCK_BYTES;
            (fits && first.is_multiple_of(8) && starts_like_names(first)).then(|| Self {
                address: address + 8 - BLOCKS_OFFSET,
            })
        })
    }

    pub fn block_count(&self) -> Option<u32> {
        let current = memory::u32_at(&memory::read::<4>(self.address + 8)?, 0);
        (current < MAX_BLOCKS).then_some(current + 1)
    }

    /// El texto de un identificador, sin sufijo.
    pub fn text(&self, id: u32) -> Option<String> {
        let block = id >> 16;
        if block >= self.block_count()? {
            return None;
        }
        let start = memory::pointer(self.address + BLOCKS_OFFSET + block as usize * 8)?;
        let entry = start + (id & 0xFFFF) as usize * STRIDE;
        let header = u16::from_le_bytes(memory::read(entry)?);
        let length = usize::from(header >> 6);
        if length == 0 {
            return None;
        }
        let wide = header & 1 != 0;
        let mut bytes = vec![0; if wide { length * 2 } else { length }];
        if !memory::read_into(entry + 2, &mut bytes) {
            return None;
        }
        Some(decode(&bytes, wide))
    }

    /// Los nombres que cumplan `wanted`, con su identificador. Recorre la tabla
    /// entera: es rápido, pero no para cada fotograma.
    pub fn search(&self, wanted: impl Fn(&str) -> bool) -> Vec<(u32, String)> {
        let mut found = Vec::new();
        let cursor = memory::read(self.address + 0xC).map(u32::from_le_bytes);
        let (Some(blocks), Some(cursor)) = (self.block_count(), cursor) else {
            return found;
        };
        let mut bytes = vec![0; BLOCK_BYTES as usize];
        for block in 0..blocks {
            // El último bloque está a medio llenar.
            let used = if block + 1 == blocks {
                cursor.min(BLOCK_BYTES)
            } else {
                BLOCK_BYTES
            } as usize;
            let start = memory::pointer(self.address + BLOCKS_OFFSET + block as usize * 8);
            let Some(start) = start else {
                continue;
            };
            if !memory::read_into(start, &mut bytes[..used]) {
                continue;
            }
            let mut at = 0;
            while at + 2 <= used {
                let header = memory::u16_at(&bytes, at);
                let length = usize::from(header >> 6);
                let wide = header & 1 != 0;
                let end = at + 2 + if wide { length * 2 } else { length };
                // Un hueco a cero es el final del bloque.
                if length == 0 || end > used {
                    break;
                }
                let text = decode(&bytes[at + 2..end], wide);
                if wanted(&text) {
                    found.push((block << 16 | (at / STRIDE) as u32, text));
                }
                at = end.next_multiple_of(STRIDE);
            }
        }
        found
    }

    /// El nombre completo, con su sufijo si lo tiene.
    pub fn resolve(&self, name: Name) -> Option<String> {
        let text = self.text(name.id)?;
        Some(match name.number {
            0 => text,
            number => format!("{text}_{}", number - 1),
        })
    }
}

/// El texto de una entrada: los nombres anchos van en UTF-16 y los estrechos, en
/// Latin-1.
fn decode(bytes: &[u8], wide: bool) -> String {
    if wide {
        let units: Vec<u16> = bytes
            .as_chunks()
            .0
            .iter()
            .map(|&unit| u16::from_le_bytes(unit))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        bytes.iter().copied().map(char::from).collect()
    }
}

/// `None` y `ByteProperty` son siempre las dos primeras entradas.
fn starts_like_names(block: usize) -> bool {
    memory::read::<20>(block).is_some_and(|b| {
        memory::u16_at(&b, 0) >> 6 == 4
            && &b[2..6] == b"None"
            && memory::u16_at(&b, 6) >> 6 == 12
            && &b[8..20] == b"ByteProperty"
    })
}
