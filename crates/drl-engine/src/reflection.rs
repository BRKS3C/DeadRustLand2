//! Reflexión de Unreal: clases, estructuras, propiedades y funciones.
//!
//! El motor está modificado, así que ningún offset se da por bueno: cada uno se
//! deduce buscando, en objetos de `CoreUObject` y `Engine` cuya forma se conoce,
//! el sitio donde está el dato esperado.
//!
//! Una `UClass` o `UScriptStruct` tiene una clase madre, una lista de funciones
//! (`UField`, que son objetos) y otra de propiedades (`FField`, que no lo son).

use std::ops::Range;

use crate::memory;
use crate::names::Name;
use crate::{Engine, Object};

/// Límite de una lista, por si un puntero malo forma un ciclo.
const MAX_LIST: usize = 4096;

/// Marcas de `FProperty` que interesan.
pub mod property_flags {
    pub const EDIT: u64 = 0x1;
    pub const BLUEPRINT_VISIBLE: u64 = 0x4;
    pub const NET: u64 = 0x20;
    pub const PARM: u64 = 0x80;
    pub const OUT_PARM: u64 = 0x100;
    pub const RETURN_PARM: u64 = 0x400;
    pub const SAVE_GAME: u64 = 0x0100_0000;
}

/// Marcas de `UFunction` que interesan.
pub mod function_flags {
    pub const NET: u32 = 0x40;
    pub const NATIVE: u32 = 0x400;
    pub const STATIC: u32 = 0x2000;
    pub const NET_MULTICAST: u32 = 0x4000;
    pub const NET_SERVER: u32 = 0x20_0000;
    pub const HAS_OUT_PARAMS: u32 = 0x40_0000;
    pub const NET_CLIENT: u32 = 0x100_0000;
    pub const BLUEPRINT_CALLABLE: u32 = 0x0400_0000;
}

/// Dónde está cada dato dentro de los objetos de reflexión.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    pub super_struct: usize,
    pub children: usize,
    pub child_properties: usize,
    pub properties_size: usize,
    pub next_field: usize,
    pub field_class: usize,
    pub field_next: usize,
    pub field_name: usize,
    pub array_dim: usize,
    pub element_size: usize,
    pub property_flags: usize,
    pub property_offset: usize,
    /// Donde acaba `FProperty` y empiezan los datos de cada tipo.
    pub property_data: usize,
    /// Puntero al tipo de los elementos de un `ArrayProperty`.
    pub array_inner: usize,
    pub function_flags: usize,
}

/// Una propiedad de una clase, una estructura o una función.
#[derive(Debug, Clone)]
pub struct Property {
    /// Dirección de su `FProperty`.
    pub address: usize,
    pub name: String,
    /// Clase del campo: `FloatProperty`, `ObjectProperty`...
    pub kind: String,
    /// Posición del valor dentro del objeto.
    pub offset: usize,
    /// Bytes de un elemento.
    pub size: usize,
    /// Más de 1 en los arrays fijos.
    pub count: usize,
    pub flags: u64,
}

/// Cómo se guarda un `bool`, que puede compartir byte con otros.
#[derive(Debug, Clone, Copy)]
pub struct BoolLayout {
    pub byte: usize,
    pub mask: u8,
}

/// Los datos propios de cada tipo de propiedad.
pub enum Kind {
    Bool(BoolLayout),
    /// Referencia a un objeto de esta clase (normal, débil, blanda...).
    Object(Option<Object>),
    /// Referencia a una clase que hereda de esta.
    Class(Option<Object>),
    Struct(Object),
    Enum(Option<Object>),
    Array(Box<Property>),
    Set(Box<Property>),
    Map(Box<Property>, Box<Property>),
    Other,
}

impl Engine {
    /// Busca objetos por su ruta. Para en cuanto los tiene todos.
    pub fn find_objects<const N: usize>(&self, paths: [&str; N]) -> Result<[Object; N], String> {
        let names = paths.map(|path| path.rsplit('.').next().unwrap_or(path));
        let mut found = [None; N];
        let mut missing = N;
        for object in self.objects.snapshot() {
            let Some(name) = self.name(object) else {
                continue;
            };
            for index in 0..N {
                if found[index].is_none()
                    && names[index] == name
                    && self.path(object).as_deref() == Some(paths[index])
                {
                    found[index] = Some(object);
                    missing -= 1;
                }
            }
            if missing == 0 {
                break;
            }
        }
        if let Some(index) = found.iter().position(Option::is_none) {
            return Err(format!("no encuentro {}", paths[index]));
        }
        Ok(found.map(|object| object.unwrap_or(Object(0))))
    }
}

pub struct Reflection<'a> {
    pub engine: &'a Engine,
    pub layout: Layout,
}

impl<'a> Reflection<'a> {
    pub fn new(engine: &'a Engine) -> Result<Self, String> {
        let layout = Layout::find(engine)?;
        Ok(Self { engine, layout })
    }

    /// La clase o estructura de la que hereda.
    pub fn parent(&self, structure: Object) -> Option<Object> {
        object_at(structure.0 + self.layout.super_struct)
    }

    /// La propia estructura y todas de las que hereda.
    pub fn chain(&self, structure: Object) -> impl Iterator<Item = Object> {
        std::iter::successors(Some(structure), |&current| self.parent(current)).take(64)
    }

    /// Si el objeto es de esa clase o de una que hereda de ella.
    pub fn is_a(&self, object: Object, class: Object) -> bool {
        object
            .header()
            .is_some_and(|header| self.chain(header.class).any(|c| c == class))
    }

    /// Cuántos bytes ocupa una instancia.
    pub fn size_of(&self, structure: Object) -> Option<usize> {
        let size = read_u32(structure.0 + self.layout.properties_size)?;
        Some(size as usize)
    }

    /// Las propiedades declaradas aquí, sin las heredadas. En una función son
    /// sus parámetros y variables.
    pub fn properties(&self, structure: Object) -> Vec<Property> {
        let first = memory::pointer(structure.0 + self.layout.child_properties);
        std::iter::successors(first, |&field| {
            memory::pointer(field + self.layout.field_next)
        })
        .take(MAX_LIST)
        .map_while(|field| self.property(field))
        .collect()
    }

    /// Las funciones declaradas en una clase, sin las heredadas.
    pub fn functions(&self, class: Object) -> Vec<Object> {
        let first = object_at(class.0 + self.layout.children);
        std::iter::successors(first, |field| object_at(field.0 + self.layout.next_field))
            .take(MAX_LIST)
            .filter(|field| {
                let class = field.header().map(|header| header.class);
                class.is_some_and(|class| {
                    self.chain(class)
                        .any(|c| self.engine.name(c).as_deref() == Some("Function"))
                })
            })
            .collect()
    }

    /// Una propiedad por nombre, aquí o en las madres.
    pub fn find_property(&self, structure: Object, name: &str) -> Option<Property> {
        self.chain(structure).find_map(|structure| {
            self.properties(structure)
                .into_iter()
                .find(|property| property.name == name)
        })
    }

    pub fn function_flags(&self, function: Object) -> u32 {
        read_u32(function.0 + self.layout.function_flags).unwrap_or_default()
    }

    pub fn kind(&self, property: &Property) -> Kind {
        let data = property.address + self.layout.property_data;
        let inner = |address| {
            memory::pointer(address)
                .and_then(|field| self.property(field))
                .map(Box::new)
        };
        match property.kind.as_str() {
            "BoolProperty" => match memory::read::<4>(data) {
                // Tamaño, byte, máscara de escritura y máscara de lectura.
                Some([_, byte, _, mask]) => Kind::Bool(BoolLayout {
                    byte: usize::from(byte),
                    mask,
                }),
                None => Kind::Other,
            },
            "ObjectProperty" | "WeakObjectProperty" | "LazyObjectProperty"
            | "SoftObjectProperty" | "InterfaceProperty" => Kind::Object(object_at(data)),
            "ClassProperty" | "SoftClassProperty" => Kind::Class(object_at(data + 8)),
            "StructProperty" => object_at(data).map_or(Kind::Other, Kind::Struct),
            "ByteProperty" => Kind::Enum(object_at(data)),
            "EnumProperty" => Kind::Enum(object_at(data + 8)),
            "ArrayProperty" => {
                inner(property.address + self.layout.array_inner).map_or(Kind::Other, Kind::Array)
            }
            "SetProperty" => inner(data).map_or(Kind::Other, Kind::Set),
            "MapProperty" => match (inner(data), inner(data + 8)) {
                (Some(key), Some(value)) => Kind::Map(key, value),
                _ => Kind::Other,
            },
            _ => Kind::Other,
        }
    }

    fn property(&self, field: usize) -> Option<Property> {
        let layout = &self.layout;
        let kind = field_kind(self.engine, field, layout.field_class)?;
        if !kind.ends_with("Property") {
            return None;
        }
        Some(Property {
            address: field,
            name: name_at(self.engine, field + layout.field_name)?,
            kind,
            offset: read_u32(field + layout.property_offset)? as usize,
            size: read_u32(field + layout.element_size)? as usize,
            count: read_u32(field + layout.array_dim)? as usize,
            flags: u64::from_le_bytes(memory::read(field + layout.property_flags)?),
        })
    }
}

impl Layout {
    fn find(engine: &Engine) -> Result<Self, String> {
        let [
            object,
            field,
            structure,
            class,
            vector,
            guid,
            quat,
            transform,
            game_state,
            add_int,
        ] = engine.find_objects([
            "/Script/CoreUObject.Object",
            "/Script/CoreUObject.Field",
            "/Script/CoreUObject.Struct",
            "/Script/CoreUObject.Class",
            "/Script/CoreUObject.Vector",
            "/Script/CoreUObject.Guid",
            "/Script/CoreUObject.Quat",
            "/Script/CoreUObject.Transform",
            "/Script/Engine.GameStateBase",
            "/Script/Engine.KismetMathLibrary.Add_IntInt",
        ])?;
        let library = add_int.header().and_then(|header| header.outer);
        let library = library.ok_or("Add_IntInt no tiene clase")?;

        // Cada clase de la cadena apunta a la siguiente.
        let super_struct = find_offset("SuperStruct", 0x28..0xB0, 8, |o| {
            object_at(class.0 + o) == Some(structure)
                && object_at(structure.0 + o) == Some(field)
                && object_at(field.0 + o) == Some(object)
        })?;
        let properties_size = find_offset("PropertiesSize", 0x30..0xB0, 4, |o| {
            read_u32(vector.0 + o) == Some(12) && read_u32(guid.0 + o) == Some(16)
        })?;

        // `Vector` declara X, Y y Z: una lista de tres campos con esos nombres.
        let named = |field: usize, name_offset: usize, name: &str| {
            name_at(engine, field + name_offset).as_deref() == Some(name)
        };
        let mut list = None;
        for child_properties in (0x30..0xB0).step_by(8) {
            let Some(x) = memory::pointer(vector.0 + child_properties) else {
                continue;
            };
            let Some(field_name) = (0x8..0x48).step_by(4).find(|&o| named(x, o, "X")) else {
                continue;
            };
            let next = (0x8..0x48).step_by(8).find_map(|field_next| {
                let y = memory::pointer(x + field_next)?;
                let z = memory::pointer(y + field_next)?;
                (named(y, field_name, "Y") && named(z, field_name, "Z"))
                    .then_some((field_next, y, z))
            });
            if let Some((field_next, y, z)) = next {
                list = Some((child_properties, field_name, field_next, [x, y, z]));
                break;
            }
        }
        let (child_properties, field_name, field_next, xyz) =
            list.ok_or("no encuentro la lista de propiedades")?;
        let [x, ..] = xyz;

        let field_class = find_offset("la clase de un campo", 0..0x28, 8, |o| {
            field_kind(engine, x, o).as_deref() == Some("FloatProperty")
        })?;
        let property_offset = find_offset("el offset de una propiedad", 0x30..0x90, 4, |o| {
            xyz.iter()
                .zip([0, 4, 8])
                .all(|(&field, expected)| read_u32(field + o) == Some(expected))
        })?;
        // Van seguidos: uno por propiedad y cuatro bytes cada una.
        let array_dim = find_offset("ArrayDim y ElementSize", 0x30..0x90, 4, |o| {
            xyz.iter()
                .all(|&field| read_u32(field + o) == Some(1) && read_u32(field + o + 4) == Some(4))
        })?;
        let element_size = array_dim + 4;
        // `Vector.X` se declara editable, visible en Blueprint y guardable.
        let expected =
            property_flags::EDIT | property_flags::BLUEPRINT_VISIBLE | property_flags::SAVE_GAME;
        let flags = find_offset("las marcas de una propiedad", 0x30..0x90, 8, |o| {
            memory::read(x + o).is_some_and(|b| u64::from_le_bytes(b) & expected == expected)
        })?;

        let mut layout = Self {
            super_struct,
            children: 0,
            child_properties,
            properties_size,
            next_field: 0,
            field_class,
            field_next,
            field_name,
            array_dim,
            element_size,
            property_flags: flags,
            property_offset,
            property_data: 0,
            array_inner: 0,
            function_flags: 0,
        };

        // `Transform` tiene una estructura `Quat` y dos `Vector`.
        let parts = Reflection { engine, layout }.properties(transform);
        let part = |name: &str| {
            let part = parts.iter().find(|p| p.name == name);
            part.map(|p| p.address)
                .ok_or(format!("Transform no tiene {name}"))
        };
        let (rotation, translation) = (part("Rotation")?, part("Translation")?);
        layout.property_data = find_offset("el tipo de una estructura", 0x50..0xC0, 8, |o| {
            object_at(rotation + o) == Some(quat) && object_at(translation + o) == Some(vector)
        })?;

        let players = Reflection { engine, layout }
            .properties(game_state)
            .into_iter()
            .find(|p| p.name == "PlayerArray")
            .ok_or("GameStateBase no tiene PlayerArray")?;
        layout.array_inner = find_offset(
            "el tipo de un array",
            layout.property_data..layout.property_data + 0x18,
            8,
            |o| {
                memory::pointer(players.address + o).is_some_and(|inner| {
                    field_kind(engine, inner, field_class).as_deref() == Some("ObjectProperty")
                })
            },
        )?;

        // `Add_IntInt` es estática y nativa, con dos enteros y el resultado.
        let native_static = function_flags::NATIVE | function_flags::STATIC;
        layout.function_flags = find_offset("las marcas de una función", 0x70..0x120, 4, |o| {
            let Some(b) = memory::read::<10>(add_int.0 + o) else {
                return false;
            };
            // Marcas, número de parámetros, su tamaño y dónde va el resultado.
            memory::u32_at(&b, 0) & native_static == native_static
                && b[4] == 3
                && memory::u16_at(&b, 6) == 12
                && memory::u16_at(&b, 8) == 8
        })?;

        // Las funciones de una clase son objetos enlazados que la tienen de exterior.
        let belongs = |function: Object| {
            function.header().is_some_and(|header| {
                header.outer == Some(library)
                    && engine.name(header.class).as_deref() == Some("Function")
            })
        };
        layout.children = find_offset("la lista de funciones", 0x30..0xB0, 8, |o| {
            object_at(library.0 + o).is_some_and(belongs)
        })?;
        let first = object_at(library.0 + layout.children).ok_or("lista de funciones vacía")?;
        layout.next_field = find_offset("la función siguiente", 0x28..0x48, 8, |o| {
            object_at(first.0 + o).is_some_and(belongs)
        })?;

        Ok(layout)
    }
}

/// El primer offset del rango que cumple la prueba.
fn find_offset(
    what: &str,
    range: Range<usize>,
    step: usize,
    accept: impl Fn(usize) -> bool,
) -> Result<usize, String> {
    range
        .step_by(step)
        .find(|&offset| accept(offset))
        .ok_or_else(|| format!("no encuentro {what}"))
}

fn object_at(address: usize) -> Option<Object> {
    memory::pointer(address).map(Object)
}

fn read_u32(address: usize) -> Option<u32> {
    memory::read(address).map(u32::from_le_bytes)
}

fn name_at(engine: &Engine, address: usize) -> Option<String> {
    let bytes = memory::read::<8>(address)?;
    engine.names.resolve(Name {
        id: memory::u32_at(&bytes, 0),
        number: memory::u32_at(&bytes, 4),
    })
}

/// El nombre de la clase de un `FField`: un `FFieldClass` empieza por su nombre.
fn field_kind(engine: &Engine, field: usize, field_class: usize) -> Option<String> {
    name_at(engine, memory::pointer(field + field_class)?)
}
