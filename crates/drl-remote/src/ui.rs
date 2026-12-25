//! Qué pantalla enseña el juego, leyendo su memoria desde fuera: no hace falta
//! cargar el mod.
//!
//! `GameEngine` y `DIGameInstance` duran toda la sesión. Del primero se llega al
//! mundo; del segundo, a los menús abiertos, a los avisos y al personaje propio.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::fmt;

use drl_engine::{Engine, Object, Reflection, fstring, pointer, read, read_into};
use drl_launcher::process;
use drl_protocol::GAME_PROCESS;

/// Más menús o avisos que estos es señal de que el puntero no era la lista.
const MAX_ITEMS: usize = 64;
/// Los valores del tipo de partida. `Local` es "Individual".
const GAME_TYPES: [&str; 4] = ["Local", "HostPublic", "HostPrivate", "HostFriends"];
pub const FRONT_END: &str = "BP_MenuInstance_FrontEnd_C";
pub const PAUSE_MENU: &str = "BP_MenuInstance_InGamePauseMenu_C";

/// Lo que se ve ahora en el juego.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Screen {
    /// Nombre del mundo cargado.
    pub world: String,
    /// De cada menú abierto, su clase y la pantalla en la que está.
    pub menus: Vec<(String, String)>,
    /// Clase de cada aviso a la vista.
    pub dialogs: Vec<String>,
    /// Si el jugador de este PC tiene personaje. En una partida sin él, el juego
    /// está cargando o esperando la `F` de "Entrar en la partida".
    pub has_pawn: bool,
    /// Si ese personaje está muerto: se ve la pantalla de muerte.
    pub dead: bool,
}

impl Screen {
    /// El menú principal a la vista y sin nada encima.
    pub fn is_main_menu(&self) -> bool {
        self.dialogs.is_empty()
            && self
                .menus
                .iter()
                .any(|(menu, screen)| menu == FRONT_END && screen == "MainMenu")
    }

    /// Si hay cargado un mundo de partida, no el del arranque ni el del menú
    /// principal.
    pub fn in_game(&self) -> bool {
        !matches!(self.world.as_str(), "" | "Untitled" | "EntryMap")
    }

    pub fn has(&self, menu: &str, screen: &str) -> bool {
        self.menus.iter().any(|(m, s)| m == menu && s == screen)
    }
}

impl fmt::Display for Screen {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "mundo {:?}", self.world)?;
        for (menu, screen) in &self.menus {
            write!(f, ", {menu} en {screen:?}")?;
        }
        for dialog in &self.dialogs {
            write!(f, ", aviso {dialog}")?;
        }
        if self.dead {
            write!(f, ", muerto")?;
        } else if self.has_pawn {
            write!(f, ", con personaje")?;
        }
        Ok(())
    }
}

pub struct Ui {
    engine: Engine,
    game_engine: Object,
    game_instance: Object,
    // Posiciones de las propiedades que se recorren.
    viewport: usize,
    world: usize,
    menu_manager: usize,
    active_menus: usize,
    current_screen: usize,
    screen_name: usize,
    dialog_manager: usize,
    active_dialogs: usize,
    local_players: usize,
    player_controller: usize,
    pawn: usize,
    health_component: usize,
    health: usize,
    /// La opción "Tipo de partida", que se busca la primera vez que hace falta.
    game_type: OnceCell<Object>,
}

impl Ui {
    /// Prepara la lectura del juego abierto. Falla mientras está arrancando: hay
    /// que volver a intentarlo.
    pub fn open() -> Result<Self, String> {
        let pid = process::find(GAME_PROCESS).ok_or("el juego no está abierto")?;
        let base = process::module_base(pid, GAME_PROCESS)
            .map_err(|e| format!("no pude ver los módulos del juego: {e}"))?
            .ok_or("el juego aún no ha cargado su ejecutable")?;
        drl_engine::attach(pid)?;
        let engine = Engine::find_in(base)?;
        let reflection = Reflection::new(&engine)?;
        let [
            game_engine,
            viewport,
            game_instance,
            manager,
            menu,
            screen,
            dialogs,
            player,
            controller,
            character,
            health,
        ] = engine.find_objects([
            "/Script/Engine.GameEngine",
            "/Script/Engine.GameViewportClient",
            "/Script/DeadIsland.DIGameInstance",
            "/Script/DeadIsland.MenuManager",
            "/Script/DeadIsland.MenuInstance",
            "/Script/DeadIsland.MenuScreen",
            "/Script/DeadIsland.DialogPopUpManager",
            "/Script/Engine.Player",
            "/Script/Engine.PlayerController",
            "/Script/DeadIsland.DICharacter",
            "/Script/DeadIsland.SimpleHealthComponent",
        ])?;
        let offset = |class: Object, name: &str| {
            let property = reflection.find_property(class, name);
            property
                .map(|property| property.offset)
                .ok_or_else(|| format!("no encuentro la propiedad {name}"))
        };
        let [game_engine_instance, game_instance_instance] =
            instances(&reflection, [game_engine, game_instance])?;

        Ok(Self {
            viewport: offset(game_engine, "GameViewport")?,
            world: offset(viewport, "World")?,
            menu_manager: offset(game_instance, "MenuManager")?,
            active_menus: offset(manager, "ActiveMenus")?,
            current_screen: offset(menu, "CurrentScreen")?,
            screen_name: offset(screen, "Name")?,
            dialog_manager: offset(game_instance, "DialogPopUpManager")?,
            active_dialogs: offset(dialogs, "ActiveDialogs")?,
            local_players: offset(game_instance, "LocalPlayers")?,
            player_controller: offset(player, "PlayerController")?,
            pawn: offset(controller, "Pawn")?,
            health_component: offset(character, "HealthComponent")?,
            health: offset(health, "Health")?,
            game_type: OnceCell::new(),
            game_engine: game_engine_instance,
            game_instance: game_instance_instance,
            engine,
        })
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    pub fn look(&self) -> Screen {
        let world = pointer(self.game_engine.0 + self.viewport)
            .and_then(|viewport| pointer(viewport + self.world))
            .and_then(|world| self.engine.name(Object(world)))
            .unwrap_or_default();
        let manager = pointer(self.game_instance.0 + self.menu_manager);
        let menus = manager.map(|manager| self.array(manager + self.active_menus));
        let menus = menus
            .unwrap_or_default()
            .into_iter()
            .map(|menu| (self.class_name(menu), self.screen_of(menu)))
            .collect();
        let dialogs = pointer(self.game_instance.0 + self.dialog_manager)
            .map(|manager| self.array(manager + self.active_dialogs));
        let dialogs = dialogs
            .unwrap_or_default()
            .into_iter()
            .map(|dialog| self.class_name(dialog))
            .collect();
        let pawn = pointer(self.game_instance.0 + self.local_players)
            .and_then(pointer)
            .and_then(|player| pointer(player + self.player_controller))
            .and_then(|controller| pointer(controller + self.pawn));
        let health = pawn
            .and_then(|pawn| pointer(pawn + self.health_component))
            .and_then(|component| read(component + self.health))
            .map(f32::from_le_bytes);
        Screen {
            world,
            menus,
            dialogs,
            has_pawn: pawn.is_some(),
            dead: health.is_some_and(|health| health <= 0.0),
        }
    }

    /// El tipo de partida elegido en "Continuar partida" (ver `GAME_TYPES`).
    pub fn game_type(&self) -> Result<String, String> {
        let option = match self.game_type.get() {
            Some(&option) => option,
            None => {
                let option = self.find_game_type()?;
                *self.game_type.get_or_init(|| option)
            }
        };
        // Dónde guarda el valor no está reflejado: se reconoce por su forma.
        (0x30..0x70)
            .step_by(8)
            .find_map(|offset| option_text(option.0 + offset))
            .filter(|value| GAME_TYPES.contains(&value.as_str()))
            .ok_or_else(|| "no sé leer el tipo de partida".into())
    }

    fn find_game_type(&self) -> Result<Object, String> {
        let reflection = Reflection::new(&self.engine)?;
        let [option, entry] = self.engine.find_objects([
            "/Script/DSFramework.Option",
            "/Script/DSFramework.OptionsEntry",
        ])?;
        let offset = |class: Object, name: &str| {
            let property = reflection.find_property(class, name);
            property
                .map(|property| property.offset)
                .ok_or_else(|| format!("no encuentro la propiedad {name}"))
        };
        let read_only = offset(option, "ReadOnlyEntry")?;
        let name = offset(entry, "EntryName")?;
        self.engine
            .objects
            .snapshot()
            .into_iter()
            .find(|object| {
                object.header().is_some_and(|header| header.class == option)
                    && pointer(object.0 + read_only)
                        .and_then(|entry| fstring(entry + name, 32))
                        .is_some_and(|name| name == "GameType")
            })
            .ok_or_else(|| "no encuentro la opción del tipo de partida".into())
    }

    /// Los objetos de un `TArray` de punteros.
    fn array(&self, address: usize) -> Vec<Object> {
        let Some(data) = pointer(address) else {
            return Vec::new();
        };
        let length = read(address + 8).map(i32::from_le_bytes).unwrap_or(0);
        let length = usize::try_from(length).ok().filter(|&n| n <= MAX_ITEMS);
        (0..length.unwrap_or(0))
            .filter_map(|i| pointer(data + i * 8))
            .map(Object)
            .collect()
    }

    fn class_name(&self, object: Object) -> String {
        object
            .header()
            .and_then(|header| self.engine.name(header.class))
            .unwrap_or_default()
    }

    /// El nombre de la pantalla en la que está un menú.
    fn screen_of(&self, menu: Object) -> String {
        pointer(menu.0 + self.current_screen)
            .and_then(|screen| read::<8>(screen + self.screen_name))
            .and_then(|bytes| {
                let [a, b, c, d, e, f, g, h] = bytes;
                self.engine.names.resolve(drl_engine::Name {
                    id: u32::from_le_bytes([a, b, c, d]),
                    number: u32::from_le_bytes([e, f, g, h]),
                })
            })
            .unwrap_or_default()
    }
}

/// El texto que hay en una lista de bytes: longitud (contando el cero) y letras.
/// Así guardan su valor las opciones del juego.
fn option_text(address: usize) -> Option<String> {
    let data = pointer(address)?;
    let size = read(address + 8).map(i32::from_le_bytes)?;
    let size = usize::try_from(size)
        .ok()
        .filter(|n| (5..=64).contains(n))?;
    let mut bytes = vec![0; size];
    if !read_into(data, &mut bytes) {
        return None;
    }
    let (length, text) = bytes.split_first_chunk::<4>()?;
    if usize::try_from(i32::from_le_bytes(*length)).ok()? != text.len() {
        return None;
    }
    let text = text.strip_suffix(&[0])?;
    Some(String::from_utf8_lossy(text).into_owned())
}

/// El primer objeto vivo (no una plantilla) de cada una de esas clases o de una
/// que herede de ellas.
fn instances<const N: usize>(
    reflection: &Reflection,
    wanted: [Object; N],
) -> Result<[Object; N], String> {
    let engine = reflection.engine;
    // Muchos objetos comparten clase: la respuesta se guarda por clase.
    let mut classes: HashMap<Object, Option<usize>> = HashMap::new();
    let mut found = [None; N];
    for object in engine.objects.snapshot() {
        let Some(header) = object.header() else {
            continue;
        };
        let kind = *classes.entry(header.class).or_insert_with(|| {
            reflection
                .chain(header.class)
                .find_map(|class| wanted.iter().position(|&w| w == class))
        });
        if let Some(index) = kind
            && found[index].is_none()
            && engine
                .name(object)
                .is_some_and(|name| !name.starts_with("Default__"))
        {
            found[index] = Some(object);
            if found.iter().all(Option::is_some) {
                break;
            }
        }
    }
    if found.iter().any(Option::is_none) {
        return Err("el juego aún no ha creado sus objetos principales".into());
    }
    Ok(found.map(|object| object.unwrap_or(Object(0))))
}
