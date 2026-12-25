//! Lo que comparten los mods de combate: las armas que lleva un jugador, lo que
//! se ha cambiado en cada una y la vigilancia de que algo no baje.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use drl_engine::{Object, array, pointer};

use crate::game::{Game, Handle, Resolver};

/// Más que esto es señal de que el puntero no era la lista.
const MAX_CATEGORIES: usize = 64;
const MAX_SLOTS: usize = 1024;
/// Rato en el que no se juzga: puede llegar tarde un cambio de antes.
const GRACE: Duration = Duration::from_millis(500);
/// Bajadas menores que esta no cuentan.
const MARGIN: f32 = 0.05;

/// El inventario de un personaje. Se recorre leyendo memoria, sin pedir nada al
/// juego, así que se puede mirar en cada latido.
#[derive(Debug, Clone, Copy)]
pub struct Inventory {
    actor: usize,
    component: usize,
    categories: usize,
    slots: usize,
    slot_size: usize,
    item: usize,
}

impl Inventory {
    pub fn new(resolver: &Resolver) -> Result<Self, String> {
        const CONTAINER: &str = "DSFramework.InventoryCategoryContainer";
        const SLOTS: &str = "DSFramework.InventoryCategorySlots";
        const SLOT: &str = "DSFramework.InventoryCategorySlot";
        Ok(Self {
            actor: resolver.offset("DeadIsland.DICharacter", "InventoryActor")?,
            component: resolver.offset("DSFramework.InventoryActor", "InventoryComponent")?,
            categories: resolver.offset("DSFramework.InventoryComponent", "Categories")?,
            slots: resolver.offset(CONTAINER, "Slots")? + resolver.offset(SLOTS, "Slots")?,
            slot_size: resolver.size(SLOT)?,
            item: resolver.offset(SLOT, "Item")?,
        })
    }

    /// Su `InventoryComponent`.
    pub fn component(&self, game: &Game, pawn: Object) -> Option<Object> {
        let actor = game.child(pawn, self.actor)?;
        game.child(actor, self.component)
    }

    /// Lo que lleva encima que sea de esa clase o de una hija.
    pub fn items(&self, game: &Game, pawn: Object, class: Object) -> Vec<Handle> {
        let Some(component) = self.component(game, pawn) else {
            return Vec::new();
        };
        let (categories, count) = array(component.0 + self.categories);
        (0..count.min(MAX_CATEGORIES))
            .filter_map(|i| pointer(categories + i * 8))
            .flat_map(|container| {
                let (slots, count) = array(container + self.slots);
                (0..count.min(MAX_SLOTS))
                    .filter_map(move |i| pointer(slots + i * self.slot_size + self.item))
            })
            .map(Object)
            .filter(|&item| game.is_a(item, class) && !game.destroyed(item))
            .filter_map(|item| game.handle(item))
            .collect()
    }
}

/// Lo cambiado en cada objeto, con lo que tenía antes, para devolvérselo.
pub struct Tracked<T> {
    items: Vec<(Handle, T)>,
}

impl<T> Default for Tracked<T> {
    fn default() -> Self {
        Self { items: Vec::new() }
    }
}

impl<T> Tracked<T> {
    /// Aplica `start` a los que aún no lo tenían. Si no devuelve nada, se vuelve
    /// a intentar la próxima vez.
    pub fn adopt(&mut self, found: &[Handle], mut start: impl FnMut(Object) -> Option<T>) {
        for &handle in found {
            if self.items.iter().any(|(known, _)| *known == handle) {
                continue;
            }
            if let Some(before) = start(handle.object) {
                self.items.push((handle, before));
            }
        }
    }

    /// Pasa por los que siguen existiendo, aunque ya no los lleve.
    pub fn each(&self, game: &Game, mut run: impl FnMut(Object, &T)) {
        for (handle, before) in &self.items {
            if game.alive(*handle) {
                run(handle.object, before);
            }
        }
    }
}

/// Vigila que un valor de cada objeto no baje.
pub struct NoDrop {
    since: Instant,
    last: HashMap<usize, f32>,
}

impl Default for NoDrop {
    fn default() -> Self {
        Self {
            since: Instant::now(),
            last: HashMap::new(),
        }
    }
}

impl NoDrop {
    pub fn dropped(&mut self, object: Object, value: f32) -> bool {
        let before = self.last.insert(object.0, value);
        before.is_some_and(|before| value < before - MARGIN) && self.since.elapsed() > GRACE
    }
}

/// Para no repetir una petición al juego mientras llega la respuesta.
#[derive(Default)]
pub struct Every {
    last: HashMap<usize, Instant>,
}

impl Every {
    /// Si ya ha pasado `wait` desde la última vez que dijo que sí para `key`.
    pub fn due(&mut self, key: usize, wait: Duration) -> bool {
        let due = self.last.get(&key).is_none_or(|at| at.elapsed() >= wait);
        if due {
            self.last.insert(key, Instant::now());
        }
        due
    }
}

/// Cuánto lleva seguido algo sin arreglarse.
#[derive(Default)]
pub struct Stuck {
    since: HashMap<usize, Instant>,
}

impl Stuck {
    /// `true` si `key` lleva más de `limit` diciendo que sigue mal.
    pub fn for_too_long(&mut self, key: usize, wrong: bool, limit: Duration) -> bool {
        if !wrong {
            self.since.remove(&key);
            return false;
        }
        self.since.entry(key).or_insert_with(Instant::now).elapsed() > limit
    }
}
