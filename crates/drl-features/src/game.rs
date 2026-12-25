//! Lo que los mods necesitan del juego. `Resolver` busca clases, funciones y
//! propiedades por nombre, una vez y fuera del hilo del juego. `Game` llega desde
//! `GameEngine`, que dura toda la sesión, a los jugadores: vale aunque se cambie
//! de mapa.

use std::collections::HashMap;

use drl_engine::{
    Caller, Function, Header, Kind, Object, ObjectArray, Reflection, Reply, Value, fstring,
    pointer, read, write,
};
use drl_protocol::Target;

/// Más jugadores que estos es señal de que el puntero no era la lista.
const MAX_PLAYERS: usize = 64;
/// Límite de una lista de actores.
const MAX_ACTORS: usize = 4096;
/// Lo mismo para las letras de un nombre.
const MAX_NAME: usize = 128;

/// Un `bool` del juego, que puede ser un solo bit.
#[derive(Debug, Clone, Copy)]
pub struct Bit {
    pub offset: usize,
    pub mask: u8,
}

pub struct Resolver<'a> {
    reflection: &'a Reflection<'a>,
    caller: Caller,
    objects: Vec<(Object, Header)>,
    /// Las clases y estructuras nativas, como `Engine.Actor`.
    classes: HashMap<String, Object>,
}

impl<'a> Resolver<'a> {
    /// Recorre una sola vez todos los objetos: tarda, no vale en el hilo del juego.
    pub fn new(reflection: &'a Reflection<'a>) -> Result<Self, String> {
        let engine = reflection.engine;
        let caller = reflection.caller()?;
        let [class_class, struct_class] = engine.find_objects([
            "/Script/CoreUObject.Class",
            "/Script/CoreUObject.ScriptStruct",
        ])?;
        let objects: Vec<(Object, Header)> = engine
            .objects
            .snapshot()
            .into_iter()
            .filter_map(|object| Some((object, object.header()?)))
            .collect();
        let classes = objects
            .iter()
            .filter(|(_, header)| header.class == class_class || header.class == struct_class)
            .filter_map(|&(object, header)| {
                let package = engine.name(header.outer?)?;
                let package = package.strip_prefix("/Script/")?;
                Some((format!("{package}.{}", engine.name(object)?), object))
            })
            .collect();
        Ok(Self {
            reflection,
            caller,
            objects,
            classes,
        })
    }

    pub fn class(&self, class: &str) -> Result<Object, String> {
        let found = self.classes.get(class).copied();
        found.ok_or_else(|| format!("no encuentro la clase {class}"))
    }

    pub fn function(&self, class: &str, name: &str) -> Result<Function, String> {
        self.reflection
            .find_function(self.class(class)?, name)
            .ok_or_else(|| format!("no encuentro la función {class}.{name}"))
    }

    pub fn offset(&self, class: &str, name: &str) -> Result<usize, String> {
        self.reflection
            .find_property(self.class(class)?, name)
            .map(|property| property.offset)
            .ok_or_else(|| format!("no encuentro la propiedad {class}.{name}"))
    }

    /// Cuántos bytes ocupa una estructura o una instancia.
    pub fn size(&self, class: &str) -> Result<usize, String> {
        self.reflection
            .size_of(self.class(class)?)
            .ok_or_else(|| format!("no sé cuánto ocupa {class}"))
    }

    pub fn bit(&self, class: &str, name: &str) -> Result<Bit, String> {
        let property = self
            .reflection
            .find_property(self.class(class)?, name)
            .ok_or_else(|| format!("no encuentro la propiedad {class}.{name}"))?;
        match self.reflection.kind(&property) {
            Kind::Bool(layout) => Ok(Bit {
                offset: property.offset + layout.byte,
                mask: layout.mask,
            }),
            _ => Err(format!("{class}.{name} no es un bool")),
        }
    }

    /// El objeto por defecto de una clase, sobre el que se llaman sus funciones
    /// estáticas.
    pub fn default_object(&self, class: &str) -> Result<Object, String> {
        let wanted = self.class(class)?;
        let engine = self.reflection.engine;
        self.objects
            .iter()
            .find(|&&(object, header)| {
                header.class == wanted
                    && engine
                        .name(object)
                        .is_some_and(|name| name.starts_with("Default__"))
            })
            .map(|&(object, _)| object)
            .ok_or_else(|| format!("no encuentro el objeto por defecto de {class}"))
    }

    /// Los nombres del motor que cumplan `wanted`.
    pub fn names(&self, wanted: impl Fn(&str) -> bool) -> Vec<String> {
        let found = self.reflection.engine.names.search(wanted);
        found.into_iter().map(|(_, name)| name).collect()
    }

    /// El primer objeto vivo (no una plantilla) de esa clase o de una hija.
    pub fn instance(&self, class: &str) -> Result<Object, String> {
        let wanted = self.class(class)?;
        // Muchos objetos comparten clase: la respuesta se guarda por clase.
        let mut classes: HashMap<Object, bool> = HashMap::new();
        self.objects
            .iter()
            .find(|&&(object, header)| {
                let fits = *classes
                    .entry(header.class)
                    .or_insert_with(|| self.reflection.chain(header.class).any(|c| c == wanted));
                fits && self
                    .reflection
                    .engine
                    .name(object)
                    .is_some_and(|name| !name.starts_with("Default__"))
            })
            .map(|&(object, _)| object)
            .ok_or_else(|| format!("no hay ningún {class}"))
    }
}

/// Un objeto del juego guardado de un latido a otro: antes de volver a usarlo se
/// comprueba que siga en su sitio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handle {
    pub object: Object,
    index: u32,
    class: Object,
    name: (u32, u32),
}

/// Lo que hay ahora en la partida.
pub struct World {
    pub address: Object,
    /// El `GameMode` solo existe en el PC del host (y jugando solo).
    pub game_mode: Option<Object>,
    pub players: Vec<Player>,
}

pub struct Player {
    /// Su `PlayerState`.
    pub state: Object,
    /// El `PlayerID` del `PlayerState`.
    pub id: i32,
    pub name: String,
    /// Si es el jugador de este PC.
    pub local: bool,
    /// Su personaje, si tiene.
    pub pawn: Option<Object>,
}

impl World {
    pub fn me(&self) -> Option<&Player> {
        self.players.iter().find(|player| player.local)
    }

    pub fn find(&self, target: Target) -> Option<&Player> {
        match target {
            Target::Me => self.me(),
            Target::Player(id) => self.players.iter().find(|player| player.id == id),
        }
    }
}

pub struct Vitals {
    pub health: f32,
    pub max_health: f32,
    /// La parte de vida que le queda según el propio juego, de 0 a 1.
    pub fraction: f32,
    pub dead: bool,
}

pub struct Game {
    caller: Caller,
    objects: ObjectArray,
    engine: Object,
    character: Object,
    // Posiciones de las propiedades, en el orden en que se recorren.
    viewport: usize,
    world: usize,
    game_mode: usize,
    game_state: usize,
    game_instance: usize,
    local_players: usize,
    player_controller: usize,
    controller_state: usize,
    player_array: usize,
    player_id: usize,
    player_name: usize,
    pawn: usize,
    root_component: usize,
    relative_location: usize,
    health_component: usize,
    health: usize,
    max_health: usize,
    health_frac: Function,
    is_dead: Function,
    actor_location: Function,
    actor_rotation: Function,
}

impl Game {
    pub fn prepare(resolver: &Resolver) -> Result<Self, String> {
        let offset = |class: &str, name: &str| resolver.offset(class, name);
        const HEALTH: &str = "DeadIsland.SimpleHealthComponent";
        Ok(Self {
            caller: resolver.caller,
            objects: resolver.reflection.engine.objects,
            engine: resolver.instance("Engine.GameEngine")?,
            character: resolver.class("DeadIsland.DICharacter")?,
            viewport: offset("Engine.GameEngine", "GameViewport")?,
            world: offset("Engine.GameViewportClient", "World")?,
            game_mode: offset("Engine.World", "AuthorityGameMode")?,
            game_state: offset("Engine.World", "GameState")?,
            game_instance: offset("Engine.World", "OwningGameInstance")?,
            local_players: offset("Engine.GameInstance", "LocalPlayers")?,
            player_controller: offset("Engine.Player", "PlayerController")?,
            controller_state: offset("Engine.Controller", "PlayerState")?,
            player_array: offset("Engine.GameStateBase", "PlayerArray")?,
            player_id: offset("Engine.PlayerState", "PlayerID")?,
            player_name: offset("Engine.PlayerState", "PlayerNamePrivate")?,
            pawn: offset("Engine.PlayerState", "PawnPrivate")?,
            root_component: offset("Engine.Actor", "RootComponent")?,
            relative_location: offset("Engine.SceneComponent", "RelativeLocation")?,
            health_component: offset("DeadIsland.DICharacter", "HealthComponent")?,
            health: offset(HEALTH, "Health")?,
            max_health: offset(HEALTH, "MaxHealth")?,
            health_frac: resolver.function(HEALTH, "GetHealthFrac")?,
            is_dead: resolver.function(HEALTH, "IsDead")?,
            actor_location: resolver.function("Engine.Actor", "K2_GetActorLocation")?,
            actor_rotation: resolver.function("Engine.Actor", "K2_GetActorRotation")?,
        })
    }

    /// La partida de ahora, o `None` si no se llega a ella (cargando). Solo lee
    /// memoria.
    pub fn world(&self) -> Option<World> {
        let viewport = pointer(self.engine.0 + self.viewport)?;
        let world = pointer(viewport + self.world)?;
        let game_state = pointer(world + self.game_state)?;
        let local = self.local_state(world);
        let states = array(game_state + self.player_array)?;
        let players = states
            .into_iter()
            .map(|state| {
                let id = read(state + self.player_id).map_or(0, i32::from_le_bytes);
                Player {
                    state: Object(state),
                    id,
                    name: fstring(state + self.player_name, MAX_NAME)
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| format!("Jugador {id}")),
                    local: Some(state) == local,
                    pawn: pointer(state + self.pawn)
                        .map(Object)
                        .filter(|&pawn| self.caller.is_a(pawn, self.character)),
                }
            })
            .collect();
        Some(World {
            address: Object(world),
            game_mode: pointer(world + self.game_mode).map(Object),
            players,
        })
    }

    /// El `PlayerState` del jugador de este PC.
    fn local_state(&self, world: usize) -> Option<usize> {
        let instance = pointer(world + self.game_instance)?;
        let player = *array(instance + self.local_players)?.first()?;
        let controller = pointer(player + self.player_controller)?;
        pointer(controller + self.controller_state)
    }

    pub fn handle(&self, object: Object) -> Option<Handle> {
        let header = object.header()?;
        Some(Handle {
            object,
            index: header.index,
            class: header.class,
            name: (header.name.id, header.name.number),
        })
    }

    /// Si el objeto guardado sigue siendo el mismo.
    pub fn alive(&self, handle: Handle) -> bool {
        self.objects.get(handle.index) == Some(handle.object)
            && !self.objects.destroyed(handle.index)
            && self.handle(handle.object) == Some(handle)
    }

    /// Si es un objeto ya destruido del que aún quedan los datos.
    pub fn destroyed(&self, object: Object) -> bool {
        let header = object.header();
        header.is_some_and(|header| self.objects.destroyed(header.index))
    }

    pub fn is_a(&self, object: Object, class: Object) -> bool {
        self.caller.is_a(object, class)
    }

    /// Un delegado que apunta a esa función de ese objeto, como bytes para
    /// dárselo a una llamada. Falta si nadie ha hecho aún una referencia débil
    /// al objeto.
    pub fn delegate(&self, object: Object, function: &Function) -> Option<Vec<u8>> {
        let index = object.header()?.index;
        let serial = self.objects.serial(index).filter(|&serial| serial != 0)?;
        let name = function.object.header()?.name;
        let parts = [index, serial as u32, name.id, name.number];
        Some(parts.into_iter().flat_map(u32::to_le_bytes).collect())
    }

    /// Llama una función del juego.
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
        // SAFETY: lo garantiza quien llama.
        unsafe { self.caller.call(object, function, args) }
    }

    pub fn health_component(&self, pawn: Object) -> Option<Object> {
        pointer(pawn.0 + self.health_component).map(Object)
    }

    /// Vida y vida máxima, leídas sin llamar al juego.
    pub fn health(&self, pawn: Object) -> Option<(f32, f32)> {
        let component = self.health_component(pawn)?;
        let float = |offset| read(component.0 + offset).map(f32::from_le_bytes);
        Some((float(self.health)?, float(self.max_health)?))
    }

    /// Lo que enseña el menú de la vida de un personaje.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego y con un personaje vivo como objeto.
    pub unsafe fn vitals(&self, pawn: Object) -> Option<Vitals> {
        let component = self.health_component(pawn)?;
        let (health, max_health) = self.health(pawn)?;
        // SAFETY: el componente es el del personaje, alcanzado ahora mismo.
        let (fraction, dead) = unsafe {
            (
                self.call(component, &self.health_frac, &[])?
                    .float("ReturnValue")?,
                self.call(component, &self.is_dead, &[])?
                    .bool("ReturnValue")?,
            )
        };
        Some(Vitals {
            health,
            max_health,
            fraction,
            dead,
        })
    }

    /// Dónde está un actor, leído sin llamar al juego (vale desde fuera).
    pub fn position(&self, actor: Object) -> Option<[f32; 3]> {
        let root = pointer(actor.0 + self.root_component)?;
        let bytes = read::<12>(root + self.relative_location)?;
        let (parts, _) = bytes.as_chunks::<4>();
        let [x, y, z] = parts else {
            return None;
        };
        Some([*x, *y, *z].map(f32::from_le_bytes))
    }

    /// Dónde está un actor, preguntado al juego.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego y con un actor vivo.
    pub unsafe fn location(&self, actor: Object) -> Option<[f32; 3]> {
        // SAFETY: lo garantiza quien llama.
        unsafe { self.call(actor, &self.actor_location, &[]) }?.vector("ReturnValue")
    }

    /// Hacia dónde mira: cabeceo, guiñada y alabeo, en grados.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego y con un actor vivo.
    pub unsafe fn rotation(&self, actor: Object) -> Option<[f32; 3]> {
        // SAFETY: lo garantiza quien llama.
        unsafe { self.call(actor, &self.actor_rotation, &[]) }?.vector("ReturnValue")
    }

    /// El objeto al que apunta una propiedad.
    pub fn child(&self, object: Object, offset: usize) -> Option<Object> {
        pointer(object.0 + offset).map(Object)
    }

    /// El objeto del puntero con el que empiezan esos bytes.
    pub fn object_in(&self, bytes: &[u8]) -> Option<Object> {
        let address = u64::from_le_bytes(*bytes.first_chunk()?) as usize;
        (address != 0).then_some(Object(address))
    }

    /// Los objetos de un `TArray` devuelto por una función.
    pub fn objects_in(&self, bytes: &[u8]) -> Vec<Object> {
        let (Some(data), Some(length)) = (
            self.object_in(bytes),
            bytes.get(8..12).and_then(|b| b.try_into().ok()),
        ) else {
            return Vec::new();
        };
        let length = usize::try_from(i32::from_le_bytes(length)).unwrap_or(0);
        (0..length.min(MAX_ACTORS))
            .filter_map(|i| pointer(data.0 + i * 8).map(Object))
            .collect()
    }

    /// Copia bytes tal como los dio el juego, como una referencia blanda.
    pub fn set_bytes(&self, object: Object, offset: usize, bytes: &[u8]) -> bool {
        write(object.0 + offset, bytes)
    }

    pub fn float(&self, object: Object, offset: usize) -> Option<f32> {
        read(object.0 + offset).map(f32::from_le_bytes)
    }

    pub fn int(&self, object: Object, offset: usize) -> Option<i32> {
        read(object.0 + offset).map(i32::from_le_bytes)
    }

    pub fn bit(&self, object: Object, bit: Bit) -> Option<bool> {
        let [byte] = read(object.0 + bit.offset)?;
        Some(byte & bit.mask != 0)
    }

    /// Cambia un `bool` sin tocar los que comparten su byte.
    pub fn set_bit(&self, object: Object, bit: Bit, value: bool) -> bool {
        let Some([byte]) = read(object.0 + bit.offset) else {
            return false;
        };
        let byte = if value {
            byte | bit.mask
        } else {
            byte & !bit.mask
        };
        write(object.0 + bit.offset, &[byte])
    }
}

/// Los punteros de un `TArray`, o `None` si no tiene forma de serlo.
fn array(address: usize) -> Option<Vec<usize>> {
    let length = read(address + 8).map(i32::from_le_bytes)?;
    let length = usize::try_from(length).ok().filter(|&n| n <= MAX_PLAYERS)?;
    if length == 0 {
        return Some(Vec::new());
    }
    let data = pointer(address)?;
    Some((0..length).filter_map(|i| pointer(data + i * 8)).collect())
}
