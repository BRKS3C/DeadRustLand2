//! Acceso al motor del juego (un Unreal 4.25 modificado), desde su proceso o
//! leyéndolo desde otro.
//!
//! Los globales del motor se localizan por la forma de sus datos, sin
//! direcciones fijas, y toda lectura valida el puntero.

mod call;
mod describe;
mod image;
mod memory;
mod names;
mod objects;
mod reflection;

pub use call::{Caller, Function, ProcessEventFn, Reply, Value};
pub use memory::{array, attach, fstring, pointer, read, read_into, write};
pub use names::{Name, NamePool};
pub use objects::{Header, Object, ObjectArray};
pub use reflection::{Kind, Property, Reflection, function_flags, property_flags};

use image::Image;

/// Cuántos objetos del principio de la tabla se miran para dar con uno conocido.
const KNOWN_SEARCH: usize = 4096;
/// Límite de contenedores anidados, por si un puntero malo forma un ciclo.
const MAX_DEPTH: usize = 32;

pub struct Engine {
    /// Dirección del ejecutable del juego.
    pub base: usize,
    pub names: NamePool,
    pub objects: ObjectArray,
}

impl Engine {
    /// El motor del propio proceso (el mod, que está dentro del juego).
    pub fn find() -> Result<Self, String> {
        Self::find_in(Image::own_base().ok_or("no sé dónde está el ejecutable")?)
    }

    /// El motor del proceso que se esté leyendo (ver `attach`), cuyo ejecutable
    /// empieza en `base`.
    pub fn find_in(base: usize) -> Result<Self, String> {
        let image = Image::at(base).ok_or("no pude leer la cabecera del ejecutable")?;
        let names = NamePool::find(&image).ok_or("no encuentro la tabla de nombres (FNamePool)")?;
        let objects =
            ObjectArray::find(&image).ok_or("no encuentro la tabla de objetos (GUObjectArray)")?;
        let engine = Self {
            base: image.base,
            names,
            objects,
        };
        engine.check_layout()?;
        Ok(engine)
    }

    /// El motor está modificado: antes de fiarse de la disposición de los
    /// objetos se comprueba contra uno conocido, la clase `Object`.
    fn check_layout(&self) -> Result<(), String> {
        let known = self.objects.snapshot().into_iter().take(KNOWN_SEARCH);
        for object in known {
            if self.path(object).as_deref() != Some("/Script/CoreUObject.Object") {
                continue;
            }
            let class = object.header().map(|header| header.class);
            // La clase de una clase es `Class`, que es su propia clase.
            let is_class = class.is_some_and(|class| {
                self.name(class).as_deref() == Some("Class")
                    && class.header().is_some_and(|header| header.class == class)
            });
            if is_class {
                return Ok(());
            }
        }
        Err("los objetos no tienen la forma esperada".into())
    }

    pub fn name(&self, object: Object) -> Option<String> {
        self.names.resolve(object.header()?.name)
    }

    /// Nombre con sus contenedores: `/Game/Paquete.Objeto.Parte`.
    pub fn path(&self, object: Object) -> Option<String> {
        let mut parts = Vec::new();
        let mut next = Some(object);
        while let Some(object) = next {
            if parts.len() == MAX_DEPTH {
                return None;
            }
            let header = object.header()?;
            parts.push(self.names.resolve(header.name)?);
            next = header.outer;
        }
        parts.reverse();
        Some(parts.join("."))
    }
}
