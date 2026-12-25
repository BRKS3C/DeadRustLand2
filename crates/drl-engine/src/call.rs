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

use crate::Object;
use crate::image::Image;
use crate::memory;
use crate::reflection::{Reflection, function_flags};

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
#[derive(Debug, Clone, Copy)]
pub struct Function {
    pub object: Object,
    /// La clase que la declara: solo vale sobre sus instancias.
    pub class: Object,
    param_count: u8,
    params_size: usize,
    /// Posición del resultado dentro de los parámetros.
    result: Option<usize>,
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
            // Marcas, número de parámetros, su tamaño y dónde va el resultado.
            let bytes = memory::read::<10>(object.0 + self.layout.function_flags)?;
            let result = memory::u16_at(&bytes, 8);
            Some(Function {
                object,
                class,
                param_count: bytes[4],
                params_size: usize::from(memory::u16_at(&bytes, 6)),
                result: (result != u16::MAX).then_some(usize::from(result)),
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

    /// Llama una función sin entradas y devuelve el principio de su resultado.
    /// `None` si el objeto o la función no son los esperados.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego y con un objeto vivo.
    pub unsafe fn query<const N: usize>(
        &self,
        object: Object,
        function: &Function,
    ) -> Option<[u8; N]> {
        let result = function.result?;
        let fits = function.param_count == 1 && result + N <= function.params_size;
        if !fits || !self.is_a(object, function.class) {
            return None;
        }
        // La versión del objeto, que en un actor está redefinida.
        let vtable = memory::pointer(object.0)?;
        let address = memory::pointer(vtable + self.slot * 8)?;
        if !(self.code.0..self.code.1).contains(&address) {
            return None;
        }
        // En bloques de 16 bytes, que es la alineación que pide cualquier tipo.
        let mut params = vec![0u128; function.params_size.div_ceil(16)];
        // SAFETY: es la entrada de `ProcessEvent` en la tabla del objeto, y los
        // parámetros tienen el tamaño que declara la función.
        unsafe {
            let process_event = mem::transmute::<usize, ProcessEventFn>(address);
            process_event(object.0, function.object.0, params.as_mut_ptr().cast());
        }
        let bytes: Vec<u8> = params
            .iter()
            .flat_map(|block| block.to_le_bytes())
            .collect();
        bytes.get(result..result + N)?.try_into().ok()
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
