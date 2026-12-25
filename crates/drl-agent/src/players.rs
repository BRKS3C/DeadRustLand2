//! Los jugadores de la partida y su vida. Se prepara en el hilo del motor, porque
//! buscar es caro, y se lee en el del juego siguiendo punteros desde
//! `GameEngine`, que dura toda la sesión: vale aunque se cambie de mapa.

use std::collections::HashMap;

use drl_engine::{Caller, Function, Object, Reflection, pointer, read};
use tracing::{info, warn};

/// Más jugadores que estos es señal de que el puntero no era la lista.
const MAX_PLAYERS: usize = 64;

pub struct Players {
    caller: Caller,
    game_engine: Object,
    character: Object,
    // Posiciones de las propiedades, en el orden en que se recorren.
    viewport: usize,
    world: usize,
    game_state: usize,
    player_array: usize,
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
            pawn: offset(player_state, "PawnPrivate")?,
            health_component: offset(character, "HealthComponent")?,
            health: offset(component, "Health")?,
            max_health: offset(component, "MaxHealth")?,
            health_frac: function("GetHealthFrac")?,
            is_dead: function("IsDead")?,
        })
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

    /// Anota la vida de cada jugador, leída y preguntada al juego.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego.
    pub unsafe fn log_health(&self) {
        let Some(states) = self.states() else {
            warn!("no llego a la lista de jugadores");
            return;
        };
        info!("jugadores: {}", states.len());
        for (number, state) in (1..).zip(states) {
            let character = pointer(state + self.pawn)
                .map(Object)
                .filter(|&pawn| self.caller.is_a(pawn, self.character));
            let component =
                character.and_then(|character| pointer(character.0 + self.health_component));
            let Some(component) = component else {
                info!("jugador {number}: sin personaje");
                continue;
            };
            let float = |offset| read(component + offset).map(f32::from_le_bytes);
            // SAFETY: estamos en el hilo del juego y el componente es el del
            // personaje, alcanzado ahora mismo desde el mundo.
            let (fraction, dead) = unsafe {
                let component = Object(component);
                (
                    self.caller
                        .query(component, &self.health_frac)
                        .map(f32::from_le_bytes),
                    self.caller
                        .query::<1>(component, &self.is_dead)
                        .map(|[dead]| dead != 0),
                )
            };
            info!(
                "jugador {number}: vida {:?} de {:?}; el juego responde GetHealthFrac = {fraction:?}, IsDead = {dead:?}",
                float(self.health),
                float(self.max_health),
            );
        }
    }
}
