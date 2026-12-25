//! Volcado a `dumps/`, junto a la DLL, para investigar qué clase, propiedad o
//! función controla cada cosa:
//!
//! - `classes.txt`: todas las clases y estructuras, con propiedades y funciones.
//! - `players.txt`: los valores actuales de los jugadores y de lo que contienen.
//! - `zombies.txt`: lo mismo de cada enemigo que haya y de su controlador.
//!
//! Cada línea lleva delante su clase, para poder buscar en el archivo sin leerlo.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use drl_engine::{
    Engine, Header, Kind, Name, Object, Property, Reflection, function_flags, pointer,
    property_flags, read, read_into,
};
use hudhook::windows::Win32::Foundation::HMODULE;
use hudhook::windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use hudhook::windows::core::PCWSTR;
use tracing::info;

/// Hasta dónde se entra en estructuras, arrays y subobjetos.
const MAX_DEPTH: usize = 3;
/// Elementos de un array cuyos valores se anotan.
const MAX_ELEMENTS: usize = 16;

/// Qué es un objeto, según su clase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Class,
    Struct,
    GameState,
    Controller,
    Enemy,
    Other,
}

struct Dump<'a> {
    reflection: Reflection<'a>,
    objects: Vec<(Object, Header, Role)>,
}

pub fn run(engine: &Engine) -> Result<(), String> {
    let start = Instant::now();
    let reflection = Reflection::new(engine)?;
    info!("reflexión: {:x?}", reflection.layout);
    let dir = output_dir().ok_or("no sé dónde está la DLL")?;
    fs::create_dir_all(&dir).map_err(|e| format!("no pude crear dumps/: {e}"))?;

    let dump = Dump::new(reflection);
    for (file, text) in [
        ("classes.txt", dump.types()),
        ("players.txt", dump.players()),
        ("zombies.txt", dump.enemies()),
    ] {
        fs::write(dir.join(file), &text).map_err(|e| format!("no pude escribir {file}: {e}"))?;
        info!("volcado: dumps/{file}, {} líneas", text.lines().count());
    }
    info!("volcado en {} ms", start.elapsed().as_millis());
    Ok(())
}

impl<'a> Dump<'a> {
    fn new(reflection: Reflection<'a>) -> Self {
        let engine = reflection.engine;
        let mut roles: HashMap<Object, Role> = HashMap::new();
        let objects = engine
            .objects
            .snapshot()
            .into_iter()
            .filter_map(|object| {
                let header = object.header()?;
                let role = *roles.entry(header.class).or_insert_with(|| {
                    reflection
                        .chain(header.class)
                        .find_map(|class| match engine.name(class)?.as_str() {
                            "Class" => Some(Role::Class),
                            "ScriptStruct" => Some(Role::Struct),
                            "GameStateBase" => Some(Role::GameState),
                            "PlayerController" => Some(Role::Controller),
                            "DIAICharacter" => Some(Role::Enemy),
                            _ => None,
                        })
                        .unwrap_or(Role::Other)
                });
                Some((object, header, role))
            })
            .collect();
        Self {
            reflection,
            objects,
        }
    }

    fn name(&self, object: Object) -> String {
        self.reflection
            .engine
            .name(object)
            .unwrap_or_else(|| "?".into())
    }

    fn path(&self, object: Object) -> String {
        self.reflection
            .engine
            .path(object)
            .unwrap_or_else(|| "?".into())
    }

    fn types(&self) -> String {
        let mut types: Vec<(String, Object, Role)> = self
            .objects
            .iter()
            .filter(|(_, _, role)| matches!(role, Role::Class | Role::Struct))
            .map(|&(object, _, role)| (self.path(object), object, role))
            .collect();
        types.sort_by(|a, b| a.0.cmp(&b.0));

        let mut out = String::new();
        for (path, object, role) in types {
            let kind = if role == Role::Class {
                "class"
            } else {
                "struct"
            };
            let parent = self.reflection.parent(object);
            let parent = parent.map_or(String::new(), |p| format!(" : {}", self.name(p)));
            let size = self.reflection.size_of(object).unwrap_or_default();
            let _ = writeln!(out, "{kind} {path}{parent} (tamaño {size:#x})");

            let owner = self.name(object);
            for property in self.reflection.properties(object) {
                let mut marks = String::new();
                if property.flags & property_flags::NET != 0 {
                    marks.push_str(" [Net]");
                }
                if property.flags & property_flags::SAVE_GAME != 0 {
                    marks.push_str(" [SaveGame]");
                }
                let count = match property.count {
                    1 => String::new(),
                    count => format!("[{count}]"),
                };
                let _ = writeln!(
                    out,
                    "  {owner}.{} +{:#x} {}{count}{marks}",
                    property.name,
                    property.offset,
                    self.type_name(&property),
                );
            }
            if role == Role::Class {
                for function in self.reflection.functions(object) {
                    let _ = writeln!(out, "  {owner}.{}", self.signature(function));
                }
            }
        }
        out
    }

    fn signature(&self, function: Object) -> String {
        let mut params = Vec::new();
        let mut result = String::new();
        for property in self.reflection.properties(function) {
            if property.flags & property_flags::PARM == 0 {
                continue;
            }
            let kind = self.type_name(&property);
            if property.flags & property_flags::RETURN_PARM != 0 {
                result = format!(" -> {kind}");
                continue;
            }
            let out = if property.flags & property_flags::OUT_PARM != 0 {
                "out "
            } else {
                ""
            };
            params.push(format!("{out}{}: {kind}", property.name));
        }

        let flags = self.reflection.function_flags(function);
        let marks: Vec<&str> = [
            (function_flags::NATIVE, "Native"),
            (function_flags::STATIC, "Static"),
            (function_flags::NET, "Net"),
            (function_flags::NET_SERVER, "Server"),
            (function_flags::NET_CLIENT, "Client"),
            (function_flags::NET_MULTICAST, "Multicast"),
            (function_flags::BLUEPRINT_CALLABLE, "Callable"),
        ]
        .into_iter()
        .filter(|&(flag, _)| flags & flag != 0)
        .map(|(_, mark)| mark)
        .collect();
        format!(
            "{}({}){result} [{}]",
            self.name(function),
            params.join(", "),
            marks.join(" ")
        )
    }

    fn type_name(&self, property: &Property) -> String {
        let base = property.kind.trim_end_matches("Property");
        let of = |object: Option<Object>| object.map_or("?".into(), |o| self.name(o));
        match self.reflection.kind(property) {
            Kind::Object(class) | Kind::Class(class) => format!("{base}<{}>", of(class)),
            Kind::Struct(structure) => format!("{base}<{}>", self.name(structure)),
            Kind::Enum(Some(value)) => format!("{base}<{}>", self.name(value)),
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

    /// Los subobjetos de cada objeto.
    fn children(&self) -> HashMap<Object, Vec<Object>> {
        let mut children: HashMap<Object, Vec<Object>> = HashMap::new();
        for (object, header, _) in &self.objects {
            if let Some(outer) = header.outer {
                children.entry(outer).or_default().push(*object);
            }
        }
        children
    }

    fn enemies(&self) -> String {
        let children = self.children();
        let mut out = String::new();
        let mut seen = HashSet::new();
        for &(object, _, role) in &self.objects {
            if role != Role::Enemy || self.name(object).starts_with("Default__") {
                continue;
            }
            self.tree(&mut out, object, &children, &mut seen, 0);
            if let Some(controller) = self.object_value(object, "Controller") {
                self.tree(&mut out, controller, &children, &mut seen, 0);
            }
        }
        out
    }

    /// Los jugadores de cada partida y los mandos, con todo lo que contienen.
    fn players(&self) -> String {
        let children = self.children();

        let mut out = String::new();
        let mut targets = Vec::new();
        for &(object, _, role) in &self.objects {
            if !matches!(role, Role::GameState | Role::Controller) {
                continue;
            }
            // `Default__` es la plantilla de la clase, no algo que esté en juego.
            if self.name(object).starts_with("Default__") {
                continue;
            }
            targets.push(object);
            if role == Role::GameState {
                let players = self.object_array(object, "PlayerArray");
                let _ = writeln!(out, "# {}: {} jugadores", self.path(object), players.len());
                for player in players {
                    targets.push(player);
                    let pawn = self.object_value(player, "PawnPrivate");
                    let _ = writeln!(
                        out,
                        "#   {} -> personaje {}",
                        self.path(player),
                        pawn.map_or("ninguno".into(), |p| self.path(p)),
                    );
                    targets.extend(pawn);
                }
            }
        }

        let mut seen = HashSet::new();
        for target in targets {
            self.tree(&mut out, target, &children, &mut seen, 0);
        }
        out
    }

    /// Un objeto y, detrás, sus subobjetos (componentes, atributos...).
    fn tree(
        &self,
        out: &mut String,
        object: Object,
        children: &HashMap<Object, Vec<Object>>,
        seen: &mut HashSet<Object>,
        depth: usize,
    ) {
        if !seen.insert(object) {
            return;
        }
        let Some(header) = object.header() else {
            return;
        };
        let _ = writeln!(
            out,
            "\n== {} {}",
            self.name(header.class),
            self.path(object)
        );
        for structure in self.reflection.chain(header.class) {
            let owner = self.name(structure);
            for property in self.reflection.properties(structure) {
                let label = format!("{owner}.{}", property.name);
                self.value(out, &label, object.0, 0, &property, 0);
            }
        }
        if depth < MAX_DEPTH {
            for &child in children.get(&object).into_iter().flatten() {
                self.tree(out, child, children, seen, depth + 1);
            }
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
        let kind = self.reflection.kind(property);
        let text = match &kind {
            Kind::Struct(structure) if depth < MAX_DEPTH => {
                for structure in self.reflection.chain(*structure) {
                    for member in self.reflection.properties(structure) {
                        let label = format!("{label}.{}", member.name);
                        self.value(out, &label, at, offset, &member, depth + 1);
                    }
                }
                return;
            }
            Kind::Array(inner) => {
                let (data, length) = array_at(at);
                if depth < MAX_DEPTH {
                    for index in 0..length.min(MAX_ELEMENTS) {
                        let label = format!("{label}[{index}]");
                        let element = data + index * inner.size;
                        self.value(out, &label, element, 0, inner, depth + 1);
                    }
                }
                format!("[{length}]")
            }
            Kind::Bool(bits) => read::<1>(at + bits.byte)
                .map_or("?".into(), |b| (b[0] & bits.mask != 0).to_string()),
            _ => self.scalar(property, at),
        };
        let kind = self.type_name(property);
        let _ = writeln!(out, "  {label} +{offset:#x} {kind} = {text}");
    }

    fn scalar(&self, property: &Property, at: usize) -> String {
        fn number<const N: usize, T: ToString>(at: usize, parse: fn([u8; N]) -> T) -> String {
            read(at).map_or("?".into(), |bytes| parse(bytes).to_string())
        }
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
            "NameProperty" => self.name_value(at).unwrap_or_else(|| "?".into()),
            "StrProperty" => string_at(at),
            "ObjectProperty" | "ClassProperty" | "InterfaceProperty" => {
                pointer(at).map_or("null".into(), |object| self.path(Object(object)))
            }
            _ => "?".into(),
        }
    }

    fn name_value(&self, at: usize) -> Option<String> {
        let bytes = read::<8>(at)?;
        let [a, b, c, d, e, f, g, h] = bytes;
        self.reflection.engine.names.resolve(Name {
            id: u32::from_le_bytes([a, b, c, d]),
            number: u32::from_le_bytes([e, f, g, h]),
        })
    }

    /// El valor de una propiedad que apunta a un objeto.
    fn object_value(&self, object: Object, name: &str) -> Option<Object> {
        let class = object.header()?.class;
        let property = self.reflection.find_property(class, name)?;
        pointer(object.0 + property.offset).map(Object)
    }

    /// Los objetos de una propiedad que es un array de punteros.
    fn object_array(&self, object: Object, name: &str) -> Vec<Object> {
        let property = object
            .header()
            .and_then(|header| self.reflection.find_property(header.class, name));
        let Some(property) = property else {
            return Vec::new();
        };
        let (data, length) = array_at(object.0 + property.offset);
        (0..length)
            .filter_map(|index| pointer(data + index * 8).map(Object))
            .collect()
    }
}

/// Datos y número de elementos de un `TArray`. Uno sin sentido cuenta vacío.
fn array_at(address: usize) -> (usize, usize) {
    let data = pointer(address);
    let length = read(address + 8).map(i32::from_le_bytes);
    match (data, length.and_then(|n| usize::try_from(n).ok())) {
        (Some(data), Some(length)) if length <= 1 << 20 => (data, length),
        _ => (0, 0),
    }
}

/// Un `FString`: un array de UTF-16 terminado en cero.
fn string_at(address: usize) -> String {
    let (data, length) = array_at(address);
    let mut bytes = vec![0; length.min(256) * 2];
    if !bytes.is_empty() && !read_into(data, &mut bytes) {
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

/// `dumps/` junto a la DLL del mod (no junto al ejecutable del juego).
fn output_dir() -> Option<PathBuf> {
    let mut module = HMODULE::default();
    let flags =
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
    // SAFETY: con esas marcas, el "nombre" es una dirección de dentro del módulo.
    unsafe {
        GetModuleHandleExW(
            flags,
            PCWSTR(output_dir as *const () as *const u16),
            &mut module,
        )
    }
    .ok()?;
    let mut path = [0; 1024];
    // SAFETY: escribe como mucho lo que cabe en `path`.
    let length = unsafe { GetModuleFileNameW(Some(module), &mut path) } as usize;
    let path = PathBuf::from(String::from_utf16_lossy(path.get(..length)?));
    Some(path.parent()?.join("dumps"))
}
