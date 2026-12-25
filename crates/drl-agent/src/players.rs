//! Los jugadores de la partida y su vida. Se prepara en el hilo del motor, porque
//! buscar es caro, y se lee en el del juego siguiendo punteros desde
//! `GameEngine`, que dura toda la sesión: vale aunque se cambie de mapa. Lo leído
//! queda en una foto compartida, que es lo que enseña el menú.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use drl_engine::{Caller, Function, Object, Reflection, pointer, read, read_into};

/// Más jugadores que estos es señal de que el puntero no era la lista.
const MAX_PLAYERS: usize = 64;
/// Lo mismo para las letras de un nombre.
const MAX_NAME: usize = 128;

/// Lo que se sabe de un jugador.
pub struct Player {
    pub name: String,
    /// `None` si no tiene personaje, como en el menú principal.
    pub vitals: Option<Vitals>,
}

pub struct Vitals {
    pub health: f32,
    pub max_health: f32,
    /// La parte de vida que le queda según el propio juego, de 0 a 1.
    pub fraction: f32,
    pub dead: bool,
}

/// La última mirada a los jugadores.
#[derive(Default)]
pub enum Photo {
    /// Aún no se ha mirado.
    #[default]
    Pending,
    /// No se pudo, y por qué.
    Failed(String),
    Taken {
        players: Vec<Player>,
        at: Instant,
    },
}

/// La foto compartida: la escriben el hilo del juego y el del motor y la lee el
/// menú.
#[derive(Default)]
pub struct Roster {
    /// Solo se refresca mientras alguien la mira.
    watched: AtomicBool,
    photo: Mutex<Photo>,
}

impl Roster {
    /// Dice si hay alguien mirando. Al dejar de mirar se tira la foto, para no
    /// enseñar una vieja la próxima vez.
    pub fn watch(&self, watched: bool) {
        if self.watched.swap(watched, Ordering::Relaxed) && !watched {
            *self.photo() = Photo::Pending;
        }
    }

    pub fn watched(&self) -> bool {
        self.watched.load(Ordering::Relaxed)
    }

    pub fn photo(&self) -> MutexGuard<'_, Photo> {
        self.photo.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn publish(&self, players: Vec<Player>) {
        let at = Instant::now();
        *self.photo() = Photo::Taken { players, at };
    }

    /// Deja dicho por qué no se puede mirar. `true` si el motivo es nuevo.
    pub fn fail(&self, reason: &str) -> bool {
        let mut photo = self.photo();
        let new = !matches!(&*photo, Photo::Failed(old) if old == reason);
        *photo = Photo::Failed(reason.to_owned());
        new
    }
}

pub struct Players {
    caller: Caller,
    game_engine: Object,
    character: Object,
    // Posiciones de las propiedades, en el orden en que se recorren.
    viewport: usize,
    world: usize,
    game_state: usize,
    player_array: usize,
    name: usize,
    pawn: usize,
    health_component: usize,
    health: usize,
    max_health: usize,
    health_frac: Function,
    is_dead: Function,
}

impl Players {
    pub fn prepare(reflection: &Reflection, caller: Caller) -> Result<Self, String> {
        let engine = reflection.engine;
        let [
            game_engine,
            viewport,
            world,
            game_state,
            player_state,
            character,
            component,
        ] = engine.find_objects([
            "/Script/Engine.GameEngine",
            "/Script/Engine.GameViewportClient",
            "/Script/Engine.World",
            "/Script/Engine.GameStateBase",
            "/Script/Engine.PlayerState",
            "/Script/DeadIsland.DICharacter",
            "/Script/DeadIsland.SimpleHealthComponent",
        ])?;
        let offset = |class: Object, name: &str| {
            let property = reflection.find_property(class, name);
            property
                .map(|property| property.offset)
                .ok_or_else(|| format!("no encuentro la propiedad {name}"))
        };
        let function = |name: &str| {
            reflection
                .find_function(component, name)
                .ok_or_else(|| format!("no encuentro la función {name}"))
        };

        // Muchas clases comparten madre: la respuesta se guarda por clase.
        let mut classes: HashMap<Object, bool> = HashMap::new();
        let instance = engine.objects.snapshot().into_iter().find(|&object| {
            let Some(header) = object.header() else {
                return false;
            };
            let fits = *classes
                .entry(header.class)
                .or_insert_with(|| reflection.chain(header.class).any(|c| c == game_engine));
            fits && engine
                .name(object)
                .is_some_and(|name| !name.starts_with("Default__"))
        });

        Ok(Self {
            caller,
            game_engine: instance.ok_or("no encuentro el GameEngine")?,
            character,
            viewport: offset(game_engine, "GameViewport")?,
            world: offset(viewport, "World")?,
            game_state: offset(world, "GameState")?,
            player_array: offset(game_state, "PlayerArray")?,
            name: offset(player_state, "PlayerNamePrivate")?,
            pawn: offset(player_state, "PawnPrivate")?,
            health_component: offset(character, "HealthComponent")?,
            health: offset(component, "Health")?,
            max_health: offset(component, "MaxHealth")?,
            health_frac: function("GetHealthFrac")?,
            is_dead: function("IsDead")?,
        })
    }

    /// Los jugadores que hay ahora, o `None` si no se llega a la lista.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego.
    pub unsafe fn read(&self) -> Option<Vec<Player>> {
        let states = self.states()?;
        let players = (1..).zip(states).map(|(number, state)| Player {
            name: string(state + self.name)
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| format!("Jugador {number}")),
            // SAFETY: estamos en el hilo del juego y el `PlayerState` se acaba
            // de alcanzar desde el mundo.
            vitals: unsafe { self.vitals(state) },
        });
        Some(players.collect())
    }

    /// Los `PlayerState` del mapa en el que se está.
    fn states(&self) -> Option<Vec<usize>> {
        let viewport = pointer(self.game_engine.0 + self.viewport)?;
        let world = pointer(viewport + self.world)?;
        let game_state = pointer(world + self.game_state)?;
        let array = game_state + self.player_array;
        let data = pointer(array)?;
        let length = read(array + 8).map(i32::from_le_bytes)?;
        let length = usize::try_from(length).ok().filter(|&n| n <= MAX_PLAYERS)?;
        Some((0..length).filter_map(|i| pointer(data + i * 8)).collect())
    }

    /// La vida del personaje de un jugador, si tiene uno.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego y con un `PlayerState` vivo.
    unsafe fn vitals(&self, state: usize) -> Option<Vitals> {
        let character = pointer(state + self.pawn)
            .map(Object)
            .filter(|&pawn| self.caller.is_a(pawn, self.character))?;
        let component = pointer(character.0 + self.health_component)?;
        let float = |address| read(address).map(f32::from_le_bytes);
        // SAFETY: estamos en el hilo del juego y el componente es el del
        // personaje, alcanzado ahora mismo desde el mundo.
        let (fraction, dead) = unsafe {
            let component = Object(component);
            (
                self.caller.query(component, &self.health_frac)?,
                self.caller.query::<1>(component, &self.is_dead)?,
            )
        };
        Some(Vitals {
            health: float(component + self.health)?,
            max_health: float(component + self.max_health)?,
            fraction: f32::from_le_bytes(fraction),
            dead: dead != [0],
        })
    }
}

/// Un `FString`: puntero al texto en UTF-16 y cuántas unidades tiene, contando
/// el cero del final.
fn string(address: usize) -> Option<String> {
    let data = pointer(address)?;
    let length = read(address + 8).map(i32::from_le_bytes)?;
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    if length > MAX_NAME {
        return None;
    }
    let mut bytes = vec![0; length * 2];
    if !read_into(data, &mut bytes) {
        return None;
    }
    let units: Vec<u16> = bytes
        .as_chunks()
        .0
        .iter()
        .map(|&unit| u16::from_le_bytes(unit))
        .collect();
    Some(String::from_utf16_lossy(&units))
}
