//! Armas de fuego: sin recarga (el cargador no se vacía) y munición infinita (la
//! de reserva no se acaba). Para todas las que lleva el jugador.
//!
//! Sin recarga:
//! 1. Que cada disparo no gaste balas (`AmmoConsumedPerShot` a 0).
//! 2. Pedir al host que deje el cargador lleno: `ServerRequestAmmoSetToValue`.
//!
//! `bInfiniteClip` no sirve: con él puesto el cargador se vacía igual (se probó
//! el 2026-12-25).
//!
//! Munición:
//! 1. `bInfiniteAmmoInReserve`, del propio juego.
//! 2. Reponer en el inventario lo gastado: `ServerAddItemByArchetype`.

use std::time::Duration;

use drl_engine::{Function, Object, Value, array, pointer};

use crate::feature::{self, Applied, Check, Ctx, Feature, Method, Reach, Subject};
use crate::game::{Bit, Game, Handle, Resolver, World};
use crate::gear::{Every, Inventory, NoDrop, Stuck, Tracked};

const GUN: &str = "DeadIsland.RangedWeaponItemActor";
const MODULES: &str = "DeadIsland.RangedWeaponModulesComponent";
const CONFIG: &str = "DeadIsland.AmmoConfigWithSupportedFireModes";
const CLIP: &str = "DeadIsland.ClipAmmoHandlerBase";
const BAG: &str = "DSFramework.InventoryComponent";
/// Más modos de disparo que estos es señal de que el puntero no era la lista.
const MAX_CONFIGS: usize = 16;
/// Cada cuánto se pregunta al juego cómo va un arma.
const LOOK: Duration = Duration::from_millis(100);

pub fn no_reload(resolver: &Resolver) -> Feature {
    Feature {
        id: "noreload",
        label: "Sin recarga",
        reach: Reach::Anyone,
        lasting: true,
        changes_target: true,
        host_only: false,
        choices: [].into(),
        methods: vec![
            feature::method("balas sin coste", Free::new(resolver)),
            feature::method("rellenar el cargador", Refill::new(resolver)),
        ],
    }
}

pub fn reserve(resolver: &Resolver) -> Feature {
    Feature {
        id: "ammo",
        label: "Munición infinita",
        reach: Reach::Anyone,
        lasting: true,
        changes_target: true,
        host_only: false,
        choices: [].into(),
        methods: vec![
            feature::method("reserva infinita", Flag::new(resolver)),
            feature::method("reponer la munición", Restock::new(resolver)),
        ],
    }
}

/// Las armas de fuego de un jugador y sus cargadores.
#[derive(Clone)]
struct Guns {
    inventory: Inventory,
    class: Object,
    modules: usize,
    configs: usize,
    config_size: usize,
    handler: usize,
    fire_modes: usize,
    shot_handler: usize,
    clip: Object,
    info: Function,
}

/// Un cargador de un arma.
#[derive(Clone, Copy)]
struct Gun {
    weapon: Object,
    clip: Handle,
}

/// Lo que dice el juego de la munición de un arma.
#[derive(Clone, Copy)]
struct Ammo {
    loaded: i32,
    capacity: i32,
    reserve: i32,
}

impl Guns {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            inventory: Inventory::new(resolver)?,
            class: resolver.class(GUN)?,
            modules: resolver.offset(GUN, "RangedWeaponModulesComponent")?,
            configs: resolver.offset(MODULES, "AmmoConfigsWithSupportedFireModes")?,
            config_size: resolver.size(CONFIG)?,
            handler: resolver.offset(CONFIG, "AmmoHandler")?,
            fire_modes: resolver.offset(CONFIG, "FireModes")?,
            shot_handler: resolver.offset("DeadIsland.RangedWeaponFireMode", "ShotHandler")?,
            clip: resolver.class(CLIP)?,
            info: resolver.function(GUN, "GetAmmoInfo")?,
        })
    }

    /// Cada arma y la dirección de cada una de sus configuraciones de munición.
    fn configs(&self, game: &Game, pawn: Object) -> Vec<(Object, usize)> {
        let mut found = Vec::new();
        for weapon in self.inventory.items(game, pawn, self.class) {
            let weapon = weapon.object;
            let Some(modules) = game.child(weapon, self.modules) else {
                continue;
            };
            let (configs, count) = array(modules.0 + self.configs);
            let each = (0..count.min(MAX_CONFIGS)).map(|i| configs + i * self.config_size);
            found.extend(each.map(|config| (weapon, config)));
        }
        found
    }

    fn list(&self, game: &Game, pawn: Object) -> Vec<Gun> {
        let configs = self.configs(game, pawn).into_iter();
        configs
            .filter_map(|(weapon, config)| {
                let clip = pointer(config + self.handler)
                    .map(Object)
                    .filter(|&clip| game.is_a(clip, self.clip))
                    .and_then(|clip| game.handle(clip))?;
                Some(Gun { weapon, clip })
            })
            .collect()
    }

    /// Lo que dispara en cada modo de cada arma.
    fn shots(&self, game: &Game, pawn: Object, class: Object) -> Vec<Handle> {
        let mut found = Vec::new();
        for (_, config) in self.configs(game, pawn) {
            let (modes, count) = array(config + self.fire_modes);
            let shots = (0..count.min(MAX_CONFIGS))
                .filter_map(|i| pointer(modes + i * 8))
                .filter_map(|mode| pointer(mode + self.shot_handler))
                .map(Object)
                .filter(|&shot| game.is_a(shot, class))
                .filter_map(|shot| game.handle(shot));
            found.extend(shots);
        }
        found
    }

    /// # Safety
    ///
    /// Solo en el hilo del juego, con un arma recién leída del inventario.
    unsafe fn ammo(&self, game: &Game, weapon: Object, pawn: Object) -> Option<Ammo> {
        let args = [("QueryingUser", Value::Object(Some(pawn)))];
        // SAFETY: lo garantiza quien llama.
        let reply = unsafe { game.call(weapon, &self.info, &args) }?;
        let bytes = reply.raw("AmmoInfoOut")?;
        let (parts, _) = bytes.as_chunks::<4>();
        let [loaded, capacity, reserve, ..] = parts else {
            return None;
        };
        Some(Ammo {
            loaded: i32::from_le_bytes(*loaded),
            capacity: i32::from_le_bytes(*capacity),
            reserve: i32::from_le_bytes(*reserve),
        })
    }
}

/// El `bool` del juego que hace infinita la reserva.
struct Flag {
    guns: Guns,
    flag: Bit,
}

impl Flag {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            guns: Guns::new(resolver)?,
            flag: resolver.bit(CLIP, "bInfiniteAmmoInReserve")?,
        })
    }
}

impl Method for Flag {
    fn name(&self) -> &'static str {
        "reserva infinita"
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        let mut applied = Flagged {
            guns: self.guns.clone(),
            flag: self.flag,
            done: Tracked::default(),
            look: Every::default(),
            watch: NoDrop::default(),
            spent: false,
        };
        // SAFETY: lo garantiza quien llama.
        unsafe { applied.tick(ctx, subject) };
        Ok(Box::new(applied))
    }
}

struct Flagged {
    guns: Guns,
    flag: Bit,
    done: Tracked<bool>,
    look: Every,
    watch: NoDrop,
    spent: bool,
}

impl Applied for Flagged {
    unsafe fn tick(&mut self, ctx: &Ctx, subject: &Subject) {
        let guns = self.guns.list(ctx.game, subject.pawn);
        let clips: Vec<Handle> = guns.iter().map(|gun| gun.clip).collect();
        self.done.adopt(&clips, |clip| {
            let before = ctx.game.bit(clip, self.flag)?;
            ctx.game.set_bit(clip, self.flag, true).then_some(before)
        });
        // El juego puede volver a escribirlos.
        self.done.each(ctx.game, |clip, _| {
            if ctx.game.bit(clip, self.flag) == Some(false) {
                ctx.game.set_bit(clip, self.flag, true);
            }
        });
        if !self.look.due(0, LOOK) {
            return;
        }
        for gun in guns {
            // SAFETY: hilo del juego y un arma recién leída de su inventario.
            let ammo = unsafe { self.guns.ammo(ctx.game, gun.weapon, subject.pawn) };
            if let Some(ammo) = ammo {
                let reserve = ammo.reserve as f32;
                self.spent |= self.watch.dropped(gun.clip.object, reserve);
            }
        }
    }

    unsafe fn verify(&mut self, _: &Ctx, _: &Subject) -> Check {
        if self.spent {
            Check::Failed("la munición ha bajado")
        } else {
            Check::Working
        }
    }

    unsafe fn revert(&mut self, game: &Game, _: Option<&World>) {
        self.done.each(game, |clip, &before| {
            game.set_bit(clip, self.flag, before);
        });
    }
}

/// Que disparar no gaste balas.
struct Free {
    guns: Guns,
    shot: Object,
    per_shot: usize,
    per_secondary: usize,
}

impl Free {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        const SHOT: &str = "DeadIsland.StandardShotHandler";
        Ok(Self {
            guns: Guns::new(resolver)?,
            shot: resolver.class(SHOT)?,
            per_shot: resolver.offset(SHOT, "AmmoConsumedPerShot")?,
            per_secondary: resolver.offset(SHOT, "AmmoConsumedPerSecondaryShot")?,
        })
    }
}

impl Method for Free {
    fn name(&self) -> &'static str {
        "balas sin coste"
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        let mut applied = Freed {
            guns: self.guns.clone(),
            shot: self.shot,
            costs: [self.per_shot, self.per_secondary],
            done: Tracked::default(),
            look: Every::default(),
            watch: NoDrop::default(),
            spent: false,
        };
        // SAFETY: lo garantiza quien llama.
        unsafe { applied.tick(ctx, subject) };
        Ok(Box::new(applied))
    }
}

struct Freed {
    guns: Guns,
    shot: Object,
    /// Dónde está lo que gasta el disparo normal y el secundario.
    costs: [usize; 2],
    done: Tracked<[i32; 2]>,
    look: Every,
    watch: NoDrop,
    spent: bool,
}

impl Applied for Freed {
    unsafe fn tick(&mut self, ctx: &Ctx, subject: &Subject) {
        if !self.look.due(0, LOOK) {
            return;
        }
        let game = ctx.game;
        let shots = self.guns.shots(game, subject.pawn, self.shot);
        self.done.adopt(&shots, |shot| {
            let before = [
                game.int(shot, self.costs[0])?,
                game.int(shot, self.costs[1])?,
            ];
            let free = 0i32.to_le_bytes();
            let written = self.costs.map(|cost| game.set_bytes(shot, cost, &free));
            written.contains(&true).then_some(before)
        });
        for gun in self.guns.list(game, subject.pawn) {
            // SAFETY: hilo del juego y un arma recién leída de su inventario.
            let ammo = unsafe { self.guns.ammo(game, gun.weapon, subject.pawn) };
            if let Some(ammo) = ammo {
                let loaded = ammo.loaded as f32;
                self.spent |= self.watch.dropped(gun.clip.object, loaded);
            }
        }
    }

    unsafe fn verify(&mut self, _: &Ctx, _: &Subject) -> Check {
        if self.spent {
            Check::Failed("el cargador se ha vaciado")
        } else {
            Check::Working
        }
    }

    unsafe fn revert(&mut self, game: &Game, _: Option<&World>) {
        self.done.each(game, |shot, before| {
            for (cost, value) in self.costs.into_iter().zip(before) {
                game.set_bytes(shot, cost, &value.to_le_bytes());
            }
        });
    }
}

struct Refill {
    guns: Guns,
    server: Function,
    client: Function,
}

impl Refill {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            guns: Guns::new(resolver)?,
            server: resolver.function(CLIP, "ServerRequestAmmoSetToValue")?,
            client: resolver.function(CLIP, "ClientRequestAmmoSetToValue")?,
        })
    }
}

impl Method for Refill {
    fn name(&self) -> &'static str {
        "rellenar el cargador"
    }

    unsafe fn apply(&self, _: &Ctx, _: &Subject) -> Result<Box<dyn Applied>, String> {
        Ok(Box::new(Refilling {
            guns: self.guns.clone(),
            server: self.server.clone(),
            client: self.client.clone(),
            look: Every::default(),
            stuck: Stuck::default(),
            refused: false,
        }))
    }
}

struct Refilling {
    guns: Guns,
    server: Function,
    client: Function,
    look: Every,
    stuck: Stuck,
    refused: bool,
}

impl Applied for Refilling {
    unsafe fn tick(&mut self, ctx: &Ctx, subject: &Subject) {
        if !self.look.due(0, LOOK) {
            return;
        }
        for gun in self.guns.list(ctx.game, subject.pawn) {
            // SAFETY: hilo del juego y un arma recién leída de su inventario.
            let ammo = unsafe { self.guns.ammo(ctx.game, gun.weapon, subject.pawn) };
            let Some(ammo) = ammo else {
                continue;
            };
            let short = ammo.loaded < ammo.capacity;
            let limit = Duration::from_secs(3);
            let key = gun.clip.object.0;
            self.refused |= self.stuck.for_too_long(key, short, limit);
            if short {
                let args = [("AmmoCount", Value::Int(ammo.capacity))];
                for function in [&self.server, &self.client] {
                    // SAFETY: el cargador es del arma recién leída.
                    let _ = unsafe { ctx.game.call(gun.clip.object, function, &args) };
                }
            }
        }
    }

    unsafe fn verify(&mut self, _: &Ctx, _: &Subject) -> Check {
        if self.refused {
            Check::Failed("el cargador no se llena")
        } else {
            Check::Working
        }
    }

    unsafe fn revert(&mut self, _: &Game, _: Option<&World>) {
        // Las balas del cargador se quedan.
    }
}

/// Lo necesario para mirar y cambiar la munición del inventario.
#[derive(Clone)]
struct Bag {
    guns: Guns,
    /// De qué tipo de munición tira un cargador que la saca del inventario.
    kind: usize,
    from_bag: Object,
    /// La reserva propia de los cargadores que no tiran del inventario.
    local: usize,
    with_local: Object,
    count: Function,
    add: Function,
    remove: Function,
}

impl Bag {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        const FROM_BAG: &str = "DeadIsland.InventoryClipAmmoHandler";
        const LOCAL: &str = "DeadIsland.LocalReserveClipAmmoHandler";
        Ok(Self {
            guns: Guns::new(resolver)?,
            kind: resolver.offset(FROM_BAG, "RequiredAmmoType")?,
            from_bag: resolver.class(FROM_BAG)?,
            local: resolver.offset(LOCAL, "RemainingReserveAmmo")?,
            with_local: resolver.class(LOCAL)?,
            count: resolver.function(BAG, "GetItemArchetypeCount")?,
            add: resolver.function(BAG, "ServerAddItemByArchetype")?,
            remove: resolver.function(BAG, "ServerRemoveItemByArchetype")?,
        })
    }

    /// # Safety
    ///
    /// Solo en el hilo del juego, con el inventario recién alcanzado.
    unsafe fn count(&self, game: &Game, bag: Object, kind: Object) -> Option<i32> {
        let args = [("ItemArchetype", Value::Object(Some(kind)))];
        // SAFETY: lo garantiza quien llama.
        let reply = unsafe { game.call(bag, &self.count, &args) }?;
        reply.int("ReturnValue")
    }
}

struct Restock {
    bag: Bag,
}

impl Restock {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            bag: Bag::new(resolver)?,
        })
    }
}

impl Method for Restock {
    fn name(&self) -> &'static str {
        "reponer la munición"
    }

    unsafe fn apply(&self, _: &Ctx, _: &Subject) -> Result<Box<dyn Applied>, String> {
        Ok(Box::new(Restocking {
            bag: self.bag.clone(),
            kinds: Vec::new(),
            owner: None,
            look: Every::default(),
            stuck: Stuck::default(),
            refused: false,
        }))
    }
}

/// Un tipo de munición del inventario.
struct Kind {
    kind: Object,
    /// La que había al empezar.
    before: i32,
    /// La que se mantiene como mínimo.
    target: i32,
    added: i32,
}

struct Restocking {
    bag: Bag,
    kinds: Vec<Kind>,
    owner: Option<Handle>,
    look: Every,
    stuck: Stuck,
    refused: bool,
}

impl Applied for Restocking {
    unsafe fn tick(&mut self, ctx: &Ctx, subject: &Subject) {
        if !self.look.due(0, Duration::from_millis(500)) {
            return;
        }
        let game = ctx.game;
        let guns = &self.bag.guns;
        let owner = guns.inventory.component(game, subject.pawn);
        let Some(owner) = owner.and_then(|owner| game.handle(owner)) else {
            return;
        };
        self.owner = Some(owner);
        for gun in guns.list(game, subject.pawn) {
            // SAFETY: hilo del juego y un arma recién leída de su inventario.
            let ammo = unsafe { guns.ammo(game, gun.weapon, subject.pawn) };
            let Some(ammo) = ammo else {
                continue;
            };
            let clip = gun.clip.object;
            if game.is_a(clip, self.bag.with_local) {
                if ammo.reserve < ammo.capacity {
                    game.set_bytes(clip, self.bag.local, &ammo.capacity.to_le_bytes());
                }
                continue;
            }
            if !game.is_a(clip, self.bag.from_bag) {
                continue;
            }
            let Some(kind) = game.child(clip, self.bag.kind) else {
                continue;
            };
            // SAFETY: el inventario es el del personaje, alcanzado ahora.
            let Some(count) = (unsafe { self.bag.count(game, owner.object, kind) }) else {
                continue;
            };
            let index = match self.kinds.iter().position(|k| k.kind == kind) {
                Some(index) => index,
                None => {
                    self.kinds.push(Kind {
                        kind,
                        before: count,
                        target: count,
                        added: 0,
                    });
                    self.kinds.len() - 1
                }
            };
            // Al menos un cargador del arma que más pida de ese tipo.
            let entry = &mut self.kinds[index];
            entry.target = entry.target.max(ammo.capacity);
        }
        for entry in &mut self.kinds {
            // SAFETY: el inventario es el del personaje, alcanzado ahora.
            let Some(count) = (unsafe { self.bag.count(game, owner.object, entry.kind) }) else {
                continue;
            };
            let missing = entry.target - count;
            let limit = Duration::from_secs(4);
            let key = entry.kind.0;
            self.refused |= self.stuck.for_too_long(key, missing > 0, limit);
            if missing > 0 {
                let args = [
                    ("ItemArchetype", Value::Object(Some(entry.kind))),
                    ("Count", Value::Int(missing)),
                    ("bShouldDropOnOverflow", Value::Bool(false)),
                ];
                // SAFETY: igual que arriba.
                let asked = unsafe { game.call(owner.object, &self.bag.add, &args) };
                if asked.is_some() {
                    entry.added += missing;
                }
            }
        }
    }

    unsafe fn verify(&mut self, _: &Ctx, _: &Subject) -> Check {
        if self.refused {
            Check::Failed("no llega la munición al inventario")
        } else {
            Check::Working
        }
    }

    unsafe fn revert(&mut self, game: &Game, _: Option<&World>) {
        let Some(owner) = self.owner.filter(|&owner| game.alive(owner)) else {
            return;
        };
        for entry in &self.kinds {
            // SAFETY: hilo del juego y el inventario sigue vivo.
            let Some(count) = (unsafe { self.bag.count(game, owner.object, entry.kind) }) else {
                continue;
            };
            // Se quita lo puesto, sin dejarle menos de lo que tenía.
            let extra = entry.added.min(count - entry.before);
            if extra > 0 {
                let args = [
                    ("ItemArchetype", Value::Object(Some(entry.kind))),
                    ("Count", Value::Int(extra)),
                ];
                // SAFETY: igual que arriba.
                let _ = unsafe { game.call(owner.object, &self.bag.remove, &args) };
            }
        }
    }
}
