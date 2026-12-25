//! `GUObjectArray.ObjObjects`, la tabla con todos los objetos vivos.
//!
//! Es una lista de trozos de 65536 elementos. Cada elemento ocupa 24 bytes y
//! empieza por el puntero al objeto. La tabla se describe con: lista de trozos,
//! reserva previa, máximo de elementos, elementos, máximo de trozos y trozos.

use crate::image::Image;
use crate::memory;
use crate::names::Name;

const PER_CHUNK: usize = 0x1_0000;
const ITEM_BYTES: usize = 24;
/// Marca de un objeto ya destruido que la limpieza de memoria aún no ha quitado.
const PENDING_KILL: u32 = 1 << 29;

/// Dirección de un `UObject` del juego.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Object(pub usize);

/// La parte común de todos los objetos.
#[derive(Debug, Clone, Copy)]
pub struct Header {
    /// Su posición en la tabla.
    pub index: u32,
    pub class: Object,
    pub name: Name,
    /// El objeto que lo contiene; no lo tienen los paquetes.
    pub outer: Option<Object>,
}

impl Object {
    pub fn header(self) -> Option<Header> {
        // Tabla virtual, marcas, índice, clase, nombre y exterior.
        let bytes = memory::read::<0x28>(self.0)?;
        let class = memory::u64_at(&bytes, 0x10) as usize;
        let outer = memory::u64_at(&bytes, 0x20) as usize;
        memory::plausible(class).then(|| Header {
            index: memory::u32_at(&bytes, 0x0C),
            class: Object(class),
            name: Name {
                id: memory::u32_at(&bytes, 0x18),
                number: memory::u32_at(&bytes, 0x1C),
            },
            outer: memory::plausible(outer).then_some(Object(outer)),
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ObjectArray {
    pub address: usize,
}

impl ObjectArray {
    /// Busca unos contadores coherentes cuyos primeros objetos digan estar en
    /// la posición que ocupan.
    pub fn find(image: &Image) -> Option<Self> {
        image.scan(|address, window| {
            let chunks = memory::u64_at(window, 0) as usize;
            let preallocated = memory::u64_at(window, 8) as usize;
            let max_elements = memory::u32_at(window, 16) as usize;
            let elements = memory::u32_at(window, 20) as usize;
            let max_chunks = memory::u32_at(window, 24) as usize;
            let used_chunks = memory::u32_at(window, 28) as usize;

            let coherent = memory::plausible(chunks)
                && (preallocated == 0 || memory::plausible(preallocated))
                && (1..=4096).contains(&max_chunks)
                && (1..=max_chunks).contains(&used_chunks)
                && (1000..=max_elements).contains(&elements)
                && max_elements <= max_chunks * PER_CHUNK
                && elements <= used_chunks * PER_CHUNK;
            (coherent && indices_match(chunks)).then_some(Self { address })
        })
    }

    /// Cuántos elementos usa la tabla y cuántos caben.
    pub fn size(&self) -> Option<(usize, usize)> {
        let bytes = memory::read::<8>(self.address + 0x10)?;
        let max = memory::u32_at(&bytes, 0) as usize;
        let used = memory::u32_at(&bytes, 4) as usize;
        (used <= max).then_some((used, max))
    }

    /// El objeto que ocupa ahora esa posición de la tabla.
    pub fn get(&self, index: u32) -> Option<Object> {
        let index = index as usize;
        let (used, _) = self.size()?;
        if index >= used {
            return None;
        }
        let chunks = memory::pointer(self.address)?;
        let chunk = memory::pointer(chunks + index / PER_CHUNK * 8)?;
        memory::pointer(chunk + index % PER_CHUNK * ITEM_BYTES).map(Object)
    }

    /// A qué apunta la referencia débil (posición y número de serie) que hay en
    /// esa dirección, si el objeto sigue siendo el mismo.
    pub fn weak(&self, address: usize) -> Option<Object> {
        let bytes = memory::read::<8>(address)?;
        let (index, serial) = (memory::u32_at(&bytes, 0), memory::u32_at(&bytes, 4));
        let same = serial != 0 && self.serial(index) == Some(serial as i32);
        same.then(|| self.get(index)).flatten()
    }

    /// El número de serie de esa posición, con el que las referencias débiles
    /// distinguen a un objeto del que ocupó antes su sitio. Vale cero si nadie
    /// ha hecho ninguna todavía.
    pub fn serial(&self, index: u32) -> Option<i32> {
        let index = index as usize;
        let chunks = memory::pointer(self.address)?;
        let chunk = memory::pointer(chunks + index / PER_CHUNK * 8)?;
        // Detrás del puntero: las marcas y la raíz de su grupo.
        memory::read(chunk + index % PER_CHUNK * ITEM_BYTES + 16).map(i32::from_le_bytes)
    }

    /// Si el objeto de esa posición ya está destruido. Sigue en la tabla, con
    /// sus datos, hasta la siguiente limpieza de memoria (cerca de un minuto).
    pub fn destroyed(&self, index: u32) -> bool {
        let index = index as usize;
        let item = memory::pointer(self.address)
            .and_then(|chunks| memory::pointer(chunks + index / PER_CHUNK * 8))
            .map(|chunk| chunk + index % PER_CHUNK * ITEM_BYTES);
        // Las marcas van detrás del puntero.
        let flags = item.and_then(|item| memory::read(item + 8).map(u32::from_le_bytes));
        flags.is_some_and(|flags| flags & PENDING_KILL != 0)
    }

    /// Los objetos que hay ahora mismo.
    pub fn snapshot(&self) -> Vec<Object> {
        let Some((used, _)) = self.size() else {
            return Vec::new();
        };
        let Some(chunks) = memory::pointer(self.address) else {
            return Vec::new();
        };
        let mut objects = Vec::with_capacity(used);
        let mut items = vec![0; PER_CHUNK * ITEM_BYTES];
        for chunk in 0..used.div_ceil(PER_CHUNK) {
            let count = (used - chunk * PER_CHUNK).min(PER_CHUNK);
            let bytes = &mut items[..count * ITEM_BYTES];
            let Some(start) = memory::pointer(chunks + chunk * 8) else {
                continue;
            };
            if !memory::read_into(start, bytes) {
                continue;
            }
            objects.extend(
                bytes
                    .as_chunks::<ITEM_BYTES>()
                    .0
                    .iter()
                    .map(|item| memory::u64_at(item, 0) as usize)
                    .filter(|&object| memory::plausible(object))
                    .map(Object),
            );
        }
        objects
    }
}

/// Mira los primeros elementos: al menos 16 objetos y ninguno fuera de sitio.
fn indices_match(chunks: usize) -> bool {
    let Some(items) = memory::pointer(chunks).and_then(memory::read::<{ 64 * ITEM_BYTES }>) else {
        return false;
    };
    let mut found = 0;
    for (index, item) in items.as_chunks::<ITEM_BYTES>().0.iter().enumerate() {
        let object = memory::u64_at(item, 0) as usize;
        if object == 0 {
            continue;
        }
        match Object(object).header() {
            Some(header) if header.index as usize == index => found += 1,
            _ => return false,
        }
    }
    found >= 16
}
