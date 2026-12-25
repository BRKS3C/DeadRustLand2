//! Armas irrompibles, para todas las de cuerpo a cuerpo que lleva el jugador.
//!
//! 1. La del propio juego: `AddInfiniteDurabilityReason`. Solo siendo host: como
//!    invitado el desgaste lo calcula el host.
//! 2. Pedir al host que la repare: `ServerSetCurrentDurabilityToMax`. Es la de
//!    invitado.
//! 3. Poner a cero lo que se gasta por golpe en esa arma.
//!
//! Probado el 2026-12-25: los tres como host y el 2 como invitado.

use std::time::Duration;

use drl_engine::{Function, Name, Object, Value};

use crate::feature::{self, Applied, Check, Ctx, Feature, Method, Reach, Subject};
use crate::game::{Game, Resolver, World};
use crate::gear::{Every, Inventory, NoDrop, Stuck, Tracked};

const MELEE: &str = "DeadIsland.MeleeWeaponItemActor";
/// El nombre con el que se pide la irrompibilidad, para quitar solo la nuestra.
const REASON: &str = "DeadRustLand2";

pub fn feature(resolver: &Resolver) -> Feature {
    Feature {
        id: "durability",
        label: "Armas irrompibles",
        reach: Reach::Anyone,
        lasting: true,
        changes_target: true,
        host_only: false,
        choices: [].into(),
        methods: vec![
            feature::method("irrompible del juego", ByReason::new(resolver)),
            feature::method("reparar en el host", ByRepair::new(resolver)),
            feature::method("sin desgaste", ByLoss::new(resolver)),
        ],
    }
}

/// Las armas de cuerpo a cuerpo de un jugador.
#[derive(Clone, Copy)]
struct Melee {
    inventory: Inventory,
    class: Object,
    current: usize,
}

impl Melee {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            inventory: Inventory::new(resolver)?,
            class: resolver.class(MELEE)?,
            current: resolver.offset(MELEE, "CurrentDurability")?,
        })
    }

    /// Si alguna de las que lleva se ha gastado.
    fn worn(&self, watch: &mut NoDrop, ctx: &Ctx, subject: &Subject) -> Check {
        let mut worn = false;
        for weapon in self.inventory.items(ctx.game, subject.pawn, self.class) {
            if let Some(durability) = ctx.game.float(weapon.object, self.current) {
                worn |= watch.dropped(weapon.object, durability);
            }
        }
        if worn {
            Check::Failed("el arma se ha gastado")
        } else {
            Check::Working
        }
    }
}

struct ByReason {
    melee: Melee,
    add: Function,
    remove: Function,
    strings: Object,
    to_name: Function,
}

impl ByReason {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        const STRINGS: &str = "Engine.KismetStringLibrary";
        Ok(Self {
            melee: Melee::new(resolver)?,
            add: resolver.function(MELEE, "AddInfiniteDurabilityReason")?,
            remove: resolver.function(MELEE, "RemoveInfiniteDurabilityReason")?,
            strings: resolver.default_object(STRINGS)?,
            to_name: resolver.function(STRINGS, "Conv_StringToName")?,
        })
    }
}

impl Method for ByReason {
    fn name(&self) -> &'static str {
        "irrompible del juego"
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        if ctx.world.game_mode.is_none() {
            return Err("como invitado el desgaste lo calcula el host".into());
        }
        let args = [("inString", Value::Str(REASON))];
        // SAFETY: hilo del juego; es una función estática del motor.
        let reply = unsafe { ctx.game.call(self.strings, &self.to_name, &args) };
        let reason = reply.and_then(|reply| reply.name("ReturnValue"));
        let mut applied = Reasoned {
            melee: self.melee,
            add: self.add.clone(),
            remove: self.remove.clone(),
            reason: reason.ok_or("no pude crear el nombre")?,
            done: Tracked::default(),
            watch: NoDrop::default(),
        };
        // SAFETY: lo garantiza quien llama.
        unsafe { applied.tick(ctx, subject) };
        Ok(Box::new(applied))
    }
}

struct Reasoned {
    melee: Melee,
    add: Function,
    remove: Function,
    reason: Name,
    done: Tracked<()>,
    watch: NoDrop,
}

impl Applied for Reasoned {
    unsafe fn tick(&mut self, ctx: &Ctx, subject: &Subject) {
        let found = self
            .melee
            .inventory
            .items(ctx.game, subject.pawn, self.melee.class);
        let args = [("Reason", Value::Name(self.reason))];
        self.done.adopt(&found, |weapon| {
            // SAFETY: hilo del juego y un arma recién leída de su inventario.
            unsafe { ctx.game.call(weapon, &self.add, &args) }.map(|_| ())
        });
    }

    unsafe fn verify(&mut self, ctx: &Ctx, subject: &Subject) -> Check {
        self.melee.worn(&mut self.watch, ctx, subject)
    }

    unsafe fn revert(&mut self, game: &Game, _: Option<&World>) {
        let args = [("Reason", Value::Name(self.reason))];
        self.done.each(game, |weapon, ()| {
            // SAFETY: hilo del juego y el arma sigue viva.
            let _ = unsafe { game.call(weapon, &self.remove, &args) };
        });
    }
}

struct ByRepair {
    melee: Melee,
    max: Function,
    repair: Function,
}

impl ByRepair {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            melee: Melee::new(resolver)?,
            max: resolver.function(MELEE, "MaxDurability")?,
            repair: resolver.function(MELEE, "ServerSetCurrentDurabilityToMax")?,
        })
    }
}

impl Method for ByRepair {
    fn name(&self) -> &'static str {
        "reparar en el host"
    }

    unsafe fn apply(&self, _: &Ctx, _: &Subject) -> Result<Box<dyn Applied>, String> {
        Ok(Box::new(Repairing {
            melee: self.melee,
            max: self.max.clone(),
            repair: self.repair.clone(),
            look: Every::default(),
            stuck: Stuck::default(),
            refused: false,
        }))
    }
}

struct Repairing {
    melee: Melee,
    max: Function,
    repair: Function,
    look: Every,
    stuck: Stuck,
    /// Alguna lleva demasiado gastada pese a pedir que la reparen.
    refused: bool,
}

impl Applied for Repairing {
    unsafe fn tick(&mut self, ctx: &Ctx, subject: &Subject) {
        if !self.look.due(0, Duration::from_millis(250)) {
            return;
        }
        let found = self
            .melee
            .inventory
            .items(ctx.game, subject.pawn, self.melee.class);
        for weapon in found {
            let object = weapon.object;
            let args = [("QueryingUser", Value::Object(Some(subject.pawn)))];
            // SAFETY: hilo del juego y un arma recién leída de su inventario.
            let max = unsafe { ctx.game.call(object, &self.max, &args) }
                .and_then(|reply| reply.float("ReturnValue"));
            let current = ctx.game.float(object, self.melee.current);
            let (Some(current), Some(max)) = (current, max) else {
                continue;
            };
            let worn = current < max - 0.5;
            let limit = Duration::from_secs(3);
            self.refused |= self.stuck.for_too_long(object.0, worn, limit);
            if worn {
                // SAFETY: igual que arriba.
                let _ = unsafe { ctx.game.call(object, &self.repair, &[]) };
            }
        }
    }

    unsafe fn verify(&mut self, _: &Ctx, _: &Subject) -> Check {
        if self.refused {
            Check::Failed("el host no la repara")
        } else {
            Check::Working
        }
    }

    unsafe fn revert(&mut self, _: &Game, _: Option<&World>) {
        // Lo reparado se queda reparado.
    }
}

struct ByLoss {
    melee: Melee,
    loss: usize,
}

impl ByLoss {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        let data = resolver.offset(MELEE, "MeleeArchetypeData")?;
        let loss = resolver.offset(
            "DeadIsland.MeleeWeaponArchetypeData",
            "DurabilityLossPerHit",
        )?;
        Ok(Self {
            melee: Melee::new(resolver)?,
            loss: data + loss,
        })
    }
}

impl Method for ByLoss {
    fn name(&self) -> &'static str {
        "sin desgaste"
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        let mut applied = Lossless {
            melee: self.melee,
            loss: self.loss,
            done: Tracked::default(),
            watch: NoDrop::default(),
        };
        // SAFETY: lo garantiza quien llama.
        unsafe { applied.tick(ctx, subject) };
        Ok(Box::new(applied))
    }
}

struct Lossless {
    melee: Melee,
    loss: usize,
    done: Tracked<f32>,
    watch: NoDrop,
}

impl Applied for Lossless {
    unsafe fn tick(&mut self, ctx: &Ctx, subject: &Subject) {
        let found = self
            .melee
            .inventory
            .items(ctx.game, subject.pawn, self.melee.class);
        self.done.adopt(&found, |weapon| {
            let before = ctx.game.float(weapon, self.loss)?;
            ctx.game
                .set_bytes(weapon, self.loss, &0.0f32.to_le_bytes())
                .then_some(before)
        });
    }

    unsafe fn verify(&mut self, ctx: &Ctx, subject: &Subject) -> Check {
        self.melee.worn(&mut self.watch, ctx, subject)
    }

    unsafe fn revert(&mut self, game: &Game, _: Option<&World>) {
        self.done.each(game, |weapon, before| {
            game.set_bytes(weapon, self.loss, &before.to_le_bytes());
        });
    }
}
