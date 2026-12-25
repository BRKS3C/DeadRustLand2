//! Qué pantalla enseña el juego, leyendo su memoria desde fuera: no hace falta
//! cargar el mod.
//!
//! `GameEngine` y `DIGameInstance` duran toda la sesión. Del primero se llega al
//! mundo; del segundo, a los menús abiertos y a los avisos.

use std::collections::HashMap;
use std::fmt;

use drl_engine::{Engine, Object, Reflection, pointer, read};
use drl_launcher::process;
use drl_protocol::GAME_PROCESS;

/// Más menús o avisos que estos es señal de que el puntero no era la lista.
const MAX_ITEMS: usize = 64;

/// Lo que se ve ahora en el juego.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Screen {
    /// Nombre del mundo cargado.
    pub world: String,
    /// De cada menú abierto, su clase y la pantalla en la que está.
    pub menus: Vec<(String, String)>,
    /// Clase de cada aviso a la vista.
    pub dialogs: Vec<String>,
}

impl Screen {
    /// El menú principal a la vista y sin nada encima.
    pub fn is_main_menu(&self) -> bool {
        self.dialogs.is_empty()
            && self
                .menus
                .iter()
                .any(|(menu, screen)| menu == "BP_MenuInstance_FrontEnd_C" && screen == "MainMenu")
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
        ] = engine.find_objects([
            "/Script/Engine.GameEngine",
            "/Script/Engine.GameViewportClient",
            "/Script/DeadIsland.DIGameInstance",
            "/Script/DeadIsland.MenuManager",
            "/Script/DeadIsland.MenuInstance",
            "/Script/DeadIsland.MenuScreen",
            "/Script/DeadIsland.DialogPopUpManager",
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
            game_engine: game_engine_instance,
            game_instance: game_instance_instance,
            engine,
        })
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
        Screen {
            world,
            menus,
            dialogs,
        }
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
