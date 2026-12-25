//! Llamar funciones del juego.
//!
//! El motor ejecuta toda función reflejada con `UObject::ProcessEvent`, que es
//! virtual. Su posición en la tabla cambia de un juego a otro, así que se
//! reconoce por lo que hace: mira en las marcas de la función que recibe si es
//! nativa y si devuelve datos por parámetro. Además, `AActor` la redefine en la
//! misma posición y desde ahí llama a la de `UObject`.

use std::ffi::c_void;
use std::iter;
use std::mem;

use crate::image::Image;
use crate::memory;
use crate::reflection::{Kind, Reflection, function_flags, property_flags};
use crate::{Name, Object};

/// Cuántas entradas de la tabla virtual se miran como mucho.
const MAX_SLOTS: usize = 256;
/// Código que se revisa de cada función: la consulta de si es nativa está cerca
/// del principio y la de los parámetros de salida, más adelante.
const NATIVE_RANGE: usize = 0x400;
const OUT_RANGE: usize = 0xF00;
/// Código que se revisa de la versión de `AActor`, que es corta.
const OVERRIDE_RANGE: usize = 0x200;

/// `void UObject::ProcessEvent(UFunction* función, void* parámetros)`.
pub type ProcessEventFn = unsafe extern "system" fn(usize, usize, *mut c_void);

/// Una función del juego, con lo necesario para llamarla.
#[derive(Debug, Clone)]
pub struct Function {
    pub object: Object,
    /// La clase que la declara: solo vale sobre sus instancias.
    pub class: Object,
    params: Vec<Param>,
    params_size: usize,
}

/// Un parámetro (o el resultado, que se llama `ReturnValue`).
#[derive(Debug, Clone)]
struct Param {
    name: String,
    kind: String,
    offset: usize,
    size: usize,
    /// Solo en los `bool`: su bit dentro del byte.
    mask: u8,
}

/// El valor que se da a un parámetro.
#[derive(Debug, Clone, Copy)]
pub enum Value<'a> {
    Bool(bool),
    Int(i32),
    Float(f32),
    /// Un enumerado de un byte.
    Byte(u8),
    Name(Name),
    /// Un objeto o una clase.
    Object(Option<Object>),
    /// Un `Vector` (x, y, z) o un `Rotator` (cabeceo, guiñada, alabeo).
    Vector([f32; 3]),
    /// Un `FString`, que solo vale mientras dura la llamada.
    Str(&'a str),
    /// Una estructura, una referencia blanda, una interfaz o un delegado, con
    /// sus bytes tal como los usa el juego.
    Raw(&'a [u8]),
}

impl Value<'_> {
    fn fits(&self, kind: &str) -> bool {
        match self {
            Self::Bool(_) => kind == "BoolProperty",
            Self::Int(_) => kind == "IntProperty",
            Self::Float(_) => kind == "FloatProperty",
            Self::Byte(_) => matches!(kind, "ByteProperty" | "EnumProperty"),
            Self::Name(_) => kind == "NameProperty",
            Self::Object(_) => matches!(kind, "ObjectProperty" | "ClassProperty"),
            Self::Vector(_) => kind == "StructProperty",
            Self::Str(_) => kind == "StrProperty",
            Self::Raw(_) => matches!(
                kind,
                "StructProperty" | "SoftClassProperty" | "InterfaceProperty" | "DelegateProperty"
            ),
        }
    }

    /// Los bytes del parámetro. El texto de un `Str` se deja en `texts`, que
    /// debe vivir hasta después de la llamada.
    fn bytes(&self, texts: &mut Vec<Vec<u16>>) -> Vec<u8> {
        match *self {
            Self::Bool(value) => vec![u8::from(value)],
            Self::Byte(value) => vec![value],
            Self::Int(value) => value.to_le_bytes().into(),
            Self::Float(value) => value.to_le_bytes().into(),
            Self::Name(name) => [name.id.to_le_bytes(), name.number.to_le_bytes()].concat(),
            Self::Object(object) => object.map_or(0, |o| o.0 as u64).to_le_bytes().into(),
            Self::Vector(parts) => parts.iter().flat_map(|p| p.to_le_bytes()).collect(),
            Self::Str(text) => {
                let units: Vec<u16> = text.encode_utf16().chain([0]).collect();
                let length = (units.len() as i32).to_le_bytes();
                // Puntero, letras y sitio reservado.
                let mut bytes = (units.as_ptr() as u64).to_le_bytes().to_vec();
                bytes.extend(length);
                bytes.extend(length);
                texts.push(units);
                bytes
            }
            Self::Raw(bytes) => bytes.to_vec(),
        }
    }
}

/// Lo que queda en los parámetros después de llamar: el resultado y las salidas.
pub struct Reply<'a> {
    function: &'a Function,
    bytes: Vec<u8>,
}

impl Reply<'_> {
    fn field<const N: usize>(&self, name: &str) -> Option<[u8; N]> {
        let param = self.function.params.iter().find(|p| p.name == name)?;
        let fits = N <= param.size;
        let bytes = self.bytes.get(param.offset..param.offset + N)?;
        fits.then(|| bytes.try_into().ok()).flatten()
    }

    pub fn bool(&self, name: &str) -> Option<bool> {
        let param = self.function.params.iter().find(|p| p.name == name)?;
        let [byte] = self.field(name)?;
        Some(byte & param.mask != 0)
    }

    pub fn object(&self, name: &str) -> Option<Object> {
        let address = self.field(name).map(u64::from_le_bytes)? as usize;
        memory::plausible(address).then_some(Object(address))
    }

    /// El parámetro entero, para dárselo a otra función.
    pub fn raw(&self, name: &str) -> Option<Vec<u8>> {
        let param = self.function.params.iter().find(|p| p.name == name)?;
        let bytes = self.bytes.get(param.offset..param.offset + param.size)?;
        Some(bytes.to_vec())
    }

    pub fn float(&self, name: &str) -> Option<f32> {
        self.field(name).map(f32::from_le_bytes)
    }

    pub fn int(&self, name: &str) -> Option<i32> {
        self.field(name).map(i32::from_le_bytes)
    }

    pub fn name(&self, name: &str) -> Option<Name> {
        self.field(name).map(Name::from_bytes)
    }

    pub fn vector(&self, name: &str) -> Option<[f32; 3]> {
        let bytes: [u8; 12] = self.field(name)?;
        let (parts, _) = bytes.as_chunks::<4>();
        let [x, y, z] = parts else {
            return None;
        };
        Some([*x, *y, *z].map(f32::from_le_bytes))
    }
}

/// Lo necesario para llamar funciones, ya localizado.
#[derive(Debug, Clone, Copy)]
pub struct Caller {
    /// Dirección de `UObject::ProcessEvent`.
    pub address: usize,
    /// Su posición en la tabla virtual.
    pub slot: usize,
    /// Sección de código en la que está.
    code: (usize, usize),
    super_struct: usize,
}

impl Reflection<'_> {
    /// Una función por nombre, en la clase o en sus madres.
    pub fn find_function(&self, class: Object, name: &str) -> Option<Function> {
        self.chain(class).find_map(|class| {
            let object = self
                .functions(class)
                .into_iter()
                .find(|&function| self.engine.name(function).as_deref() == Some(name))?;
            // Marcas, número de parámetros y su tamaño.
            let bytes = memory::read::<8>(object.0 + self.layout.function_flags)?;
            let params_size = usize::from(memory::u16_at(&bytes, 6));
            let params: Vec<Param> = self
                .properties(object)
                .into_iter()
                .filter(|property| property.flags & property_flags::PARM != 0)
                .map(|property| {
                    let (byte, mask) = match self.kind(&property) {
                        Kind::Bool(bit) => (bit.byte, bit.mask),
                        _ => (0, 0),
                    };
                    Param {
                        name: property.name,
                        kind: property.kind,
                        offset: property.offset + byte,
                        size: property.size * property.count,
                        mask,
                    }
                })
                .collect();
            // Si no salen todos, no se puede llamar sin riesgo.
            let complete = params.len() == usize::from(bytes[4])
                && params.iter().all(|p| p.offset + p.size <= params_size);
            complete.then_some(Function {
                object,
                class,
                params,
                params_size,
            })
        })
    }

    pub fn caller(&self) -> Result<Caller, String> {
        // La tabla virtual de `Default__Object` es la de `UObject`, sin que
        // ninguna clase haya redefinido nada.
        let [object, actor] = self.engine.find_objects([
            "/Script/CoreUObject.Default__Object",
            "/Script/Engine.Default__Actor",
        ])?;
        let image = Image::at(self.engine.base).ok_or("no pude leer la cabecera del ejecutable")?;
        let vtable = memory::pointer(object.0).ok_or("Default__Object no tiene tabla virtual")?;
        let actor_vtable =
            memory::pointer(actor.0).ok_or("Default__Actor no tiene tabla virtual")?;
        let flags = self.layout.function_flags;

        let mut found = Vec::new();
        for slot in 0..MAX_SLOTS {
            let Some(address) = memory::pointer(vtable + slot * 8) else {
                break;
            };
            // La tabla acaba donde deja de haber punteros a código.
            let Some(code) = image.code_section(address) else {
                break;
            };
            let mut body = vec![0; OUT_RANGE.min(code.1 - address)];
            if !memory::read_into(address, &mut body) {
                continue;
            }
            let start = &body[..NATIVE_RANGE.min(body.len())];
            if tests_flag(start, flags, function_flags::NATIVE)
                && tests_flag(&body, flags, function_flags::HAS_OUT_PARAMS)
            {
                found.push(Caller {
                    address,
                    slot,
                    code,
                    super_struct: self.layout.super_struct,
                });
            }
        }
        // Las tablas van pegadas en memoria, así que el recorrido puede meterse
        // en la siguiente y dar con más de una.
        let confirmed: Vec<Caller> = found
            .iter()
            .copied()
            .filter(|caller| {
                memory::pointer(actor_vtable + caller.slot * 8)
                    .is_some_and(|actor| calls(actor, caller.address))
            })
            .collect();
        if !confirmed.is_empty() {
            found = confirmed;
        }
        match found[..] {
            [caller] => Ok(caller),
            [] => Err("no reconozco ProcessEvent en la tabla virtual".into()),
            _ => {
                let slots: Vec<usize> = found.iter().map(|caller| caller.slot).collect();
                Err(format!(
                    "varias funciones parecen ProcessEvent: posiciones {slots:?}"
                ))
            }
        }
    }
}

impl Caller {
    /// Como `Reflection::is_a`, para usarlo sin la reflexión a mano.
    pub fn is_a(&self, object: Object, class: Object) -> bool {
        let first = object.header().map(|header| header.class);
        iter::successors(first, |current| {
            memory::pointer(current.0 + self.super_struct).map(Object)
        })
        .take(64)
        .any(|current| current == class)
    }

    /// Llama una función con esos parámetros; los que no se den van a cero.
    /// `None` si el objeto, la función o algún parámetro no son los esperados.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego y con un objeto vivo.
    pub unsafe fn call<'a>(
        &self,
        object: Object,
        function: &'a Function,
        args: &[(&str, Value<'_>)],
    ) -> Option<Reply<'a>> {
        if !self.is_a(object, function.class) {
            return None;
        }
        // La versión del objeto, que en un actor está redefinida.
        let vtable = memory::pointer(object.0)?;
        let address = memory::pointer(vtable + self.slot * 8)?;
        if !(self.code.0..self.code.1).contains(&address) {
            return None;
        }
        // En bloques de 16 bytes, que es la alineación que pide cualquier tipo.
        let mut blocks = vec![0u128; function.params_size.div_ceil(16).max(1)];
        // SAFETY: los bloques son contiguos y cualquier byte es válido.
        let buffer = unsafe {
            std::slice::from_raw_parts_mut(blocks.as_mut_ptr().cast::<u8>(), blocks.len() * 16)
        };
        let mut texts = Vec::new();
        for &(name, value) in args {
            let param = function.params.iter().find(|p| p.name == name)?;
            let bytes = value.bytes(&mut texts);
            let fits = match value {
                Value::Bool(_) => param.size >= 1,
                _ => param.size == bytes.len(),
            };
            if !value.fits(&param.kind) || !fits {
                return None;
            }
            match value {
                Value::Bool(true) => buffer[param.offset] |= param.mask,
                Value::Bool(false) => {}
                _ => buffer[param.offset..param.offset + bytes.len()].copy_from_slice(&bytes),
            }
        }
        // SAFETY: es la entrada de `ProcessEvent` en la tabla del objeto, y los
        // parámetros tienen el tamaño que declara la función.
        unsafe {
            let process_event = mem::transmute::<usize, ProcessEventFn>(address);
            process_event(object.0, function.object.0, blocks.as_mut_ptr().cast());
        }
        // Los textos tenían que seguir vivos hasta aquí.
        drop(texts);
        let bytes = blocks
            .iter()
            .flat_map(|block| block.to_le_bytes())
            .collect();
        Some(Reply { function, bytes })
    }
}

/// Si la función de `address` llama o salta a `target`.
fn calls(address: usize, target: usize) -> bool {
    let Some(code) = memory::read::<OVERRIDE_RANGE>(address) else {
        return false;
    };
    code.windows(5).enumerate().any(|(at, bytes)| {
        // `call` o `jmp` con desplazamiento desde la instrucción siguiente.
        let displacement = memory::u32_at(bytes, 1) as i32 as isize;
        matches!(bytes[0], 0xE8 | 0xE9)
            && (address + at + 5).wrapping_add_signed(displacement) == target
    })
}

/// Si en `code` hay un `test` de ese bit en `[registro + offset]`, sobre los
/// cuatro bytes o solo sobre el byte que lo contiene.
fn tests_flag(code: &[u8], offset: usize, bit: u32) -> bool {
    let byte = bit.trailing_zeros() / 8;
    let narrow = (bit >> (byte * 8)) as u8;
    has_test(code, 0xF7, offset as u32, &bit.to_le_bytes())
        || has_test(code, 0xF6, offset as u32 + byte, &[narrow])
}

/// Busca `opcode /0 [registro + disp32], inmediato`.
fn has_test(code: &[u8], opcode: u8, displacement: u32, immediate: &[u8]) -> bool {
    code.windows(6 + immediate.len()).any(|bytes| {
        bytes[0] == opcode
            && bytes[1] & 0xF8 == 0x80
            && bytes[2..6] == displacement.to_le_bytes()
            && &bytes[6..] == immediate
    })
}
