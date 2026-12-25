//! Los valores de ahora de un objeto, en texto, para investigar: lo usan el
//! volcado del mod y `drl-remote show`.

use std::fmt::Write;

use crate::Object;
use crate::memory;
use crate::names::Name;
use crate::reflection::{Kind, Property, Reflection};

/// Hasta dónde se entra en estructuras y arrays.
const MAX_DEPTH: usize = 3;
/// Elementos de un array cuyos valores se anotan.
const MAX_ELEMENTS: usize = 16;

impl Reflection<'_> {
    /// Todas las propiedades de un objeto y sus valores, una por línea y con la
    /// clase que la declara delante.
    pub fn describe(&self, object: Object) -> String {
        let mut out = String::new();
        let Some(header) = object.header() else {
            return out;
        };
        for structure in self.chain(header.class) {
            let owner = self.engine.name(structure).unwrap_or_default();
            for property in self.properties(structure) {
                let label = format!("{owner}.{}", property.name);
                self.value(&mut out, &label, object.0, 0, &property, 0);
            }
        }
        out
    }

    /// El tipo de una propiedad, como `Object<Actor>` o `Array<Float>`.
    pub fn type_name(&self, property: &Property) -> String {
        let base = property.kind.trim_end_matches("Property");
        let of = |object: Option<Object>| {
            object
                .and_then(|o| self.engine.name(o))
                .unwrap_or_else(|| "?".into())
        };
        match self.kind(property) {
            Kind::Object(class) | Kind::Class(class) => format!("{base}<{}>", of(class)),
            Kind::Struct(structure) => format!("{base}<{}>", of(Some(structure))),
            Kind::Enum(Some(value)) => format!("{base}<{}>", of(Some(value))),
            Kind::Array(inner) | Kind::Set(inner) => format!("{base}<{}>", self.type_name(&inner)),
            Kind::Map(key, value) => {
                format!(
                    "{base}<{}, {}>",
                    self.type_name(&key),
                    self.type_name(&value)
                )
            }
            Kind::Bool(_) | Kind::Enum(None) | Kind::Other => base.to_string(),
        }
    }

    /// Anota el valor de una propiedad que está en `base`. `shift` es lo que ya
    /// se lleva avanzado dentro del objeto al entrar en sus estructuras.
    fn value(
        &self,
        out: &mut String,
        label: &str,
        base: usize,
        shift: usize,
        property: &Property,
        depth: usize,
    ) {
        let at = base + property.offset;
        let offset = shift + property.offset;
        let text = match self.kind(property) {
            Kind::Struct(structure) if depth < MAX_DEPTH => {
                for structure in self.chain(structure) {
                    for member in self.properties(structure) {
                        let label = format!("{label}.{}", member.name);
                        self.value(out, &label, at, offset, &member, depth + 1);
                    }
                }
                return;
            }
            Kind::Array(inner) => {
                let (data, length) = memory::array(at);
                if depth < MAX_DEPTH {
                    for index in 0..length.min(MAX_ELEMENTS) {
                        let label = format!("{label}[{index}]");
                        let element = data + index * inner.size;
                        self.value(out, &label, element, 0, &inner, depth + 1);
                    }
                }
                format!("[{length}]")
            }
            Kind::Bool(bits) => memory::read::<1>(at + bits.byte)
                .map_or("?".into(), |b| (b[0] & bits.mask != 0).to_string()),
            _ => self.scalar(property, at),
        };
        let kind = self.type_name(property);
        let _ = writeln!(out, "  {label} +{offset:#x} {kind} = {text}");
    }

    fn scalar(&self, property: &Property, at: usize) -> String {
        fn number<const N: usize, T: ToString>(at: usize, parse: fn([u8; N]) -> T) -> String {
            memory::read(at).map_or("?".into(), |bytes| parse(bytes).to_string())
        }
        let path = |object: Option<Object>| match object {
            Some(object) => self.engine.path(object).unwrap_or_else(|| "?".into()),
            None => "null".into(),
        };
        match property.kind.as_str() {
            "FloatProperty" => number(at, f32::from_le_bytes),
            "DoubleProperty" => number(at, f64::from_le_bytes),
            "IntProperty" => number(at, i32::from_le_bytes),
            "UInt32Property" => number(at, u32::from_le_bytes),
            "Int64Property" => number(at, i64::from_le_bytes),
            "UInt64Property" => number(at, u64::from_le_bytes),
            "Int16Property" => number(at, i16::from_le_bytes),
            "UInt16Property" => number(at, u16::from_le_bytes),
            "Int8Property" => number(at, i8::from_le_bytes),
            "ByteProperty" => number(at, u8::from_le_bytes),
            "EnumProperty" if property.size == 1 => number(at, u8::from_le_bytes),
            "EnumProperty" => number(at, i32::from_le_bytes),
            "NameProperty" => self.name_at(at).unwrap_or_else(|| "?".into()),
            "StrProperty" => string_at(at),
            "ObjectProperty" | "ClassProperty" | "InterfaceProperty" => {
                path(memory::pointer(at).map(Object))
            }
            "WeakObjectProperty" => path(self.engine.objects.weak(at)),
            _ => "?".into(),
        }
    }

    /// El nombre (`FName`) que hay en esa dirección.
    pub fn name_at(&self, at: usize) -> Option<String> {
        let bytes = memory::read::<8>(at)?;
        self.engine.names.resolve(Name::from_bytes(bytes))
    }
}

/// Un `FString`: un array de UTF-16 terminado en cero.
fn string_at(address: usize) -> String {
    let (data, length) = memory::array(address);
    let mut bytes = vec![0; length.min(256) * 2];
    if !bytes.is_empty() && !memory::read_into(data, &mut bytes) {
        return "?".into();
    }
    let units: Vec<u16> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .take_while(|&unit| unit != 0)
        .collect();
    format!("{:?}", String::from_utf16_lossy(&units))
}
