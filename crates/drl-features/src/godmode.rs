//! Godmode: que la vida no baje.
//!
//! 1. Poner a cero el daño que recibe (`SetGlobalDamageMultiplier`).
//! 2. Quitar `bCanBeDamaged` al personaje.
//! 3. Rellenar la vida en cada latido.
//!
//! Que un ajuste quede escrito no dice si sirve: los dos primeros se dan por
//! malos si la vida baja con ellos puestos.
//!
//! `AddGodModeReason` y `bInvincible` no frenan el daño en este juego (se
//! probaron el 2026-12-25), así que no se usan.

use std::time::{Duration, Instant};

use drl_engine::{Function, Object, Value};

use crate::feature::{self, Applied, Check, Ctx, Feature, Method, Reach, Subject};
use crate::game::{Bit, Game, Handle, Resolver, World};

const HEALTH: &str = "DeadIsland.SimpleHealthComponent";
const DAMAGE: &str = "DeadIsland.DamageableComponent";
/// Rato en el que no se juzga: puede llegar tarde un golpe de antes.
const GRACE: Duration = Duration::from_millis(500);
/// Diferencias de vida menores que esta no cuentan.
const MARGIN: f32 = 0.5;

pub fn feature(resolver: &Resolver) -> Feature {
    Feature {
        id: "godmode",
        label: "Godmode",
        reach: Reach::Anyone,
        lasting: true,
        changes_target: true,
        host_only: false,
        choices: [].into(),
        methods: vec![
            feature::method("daño a cero", NoDamage::new(resolver)),
            feature::method("bCanBeDamaged", Undamageable::new(resolver)),
            feature::method("rellenar la vida", Refill::new(resolver)),
        ],
    }
}

/// El componente de vida del personaje, guardado.
fn component(ctx: &Ctx, subject: &Subject) -> Result<Handle, String> {
    ctx.game
        .health_component(subject.pawn)
        .and_then(|component| ctx.game.handle(component))
        .ok_or_else(|| "sin componente de vida".into())
}

/// Vigila que no le quiten vida.
struct Watch {
    since: Instant,
    health: f32,
}

impl Watch {
    fn new(ctx: &Ctx, subject: &Subject) -> Self {
        let health = ctx.game.health(subject.pawn);
        Self {
            since: Instant::now(),
            health: health.map_or(0.0, |(health, _)| health),
        }
    }

    /// Si la vida ha bajado. Que baje la máxima y la recorte no cuenta.
    fn check(&mut self, ctx: &Ctx, subject: &Subject) -> Check {
        let Some((health, max)) = ctx.game.health(subject.pawn) else {
            return Check::Pending;
        };
        let hurt = health < self.health - MARGIN && health < max - MARGIN;
        self.health = health;
        if hurt && self.since.elapsed() > GRACE {
            Check::Failed("la vida ha bajado")
        } else {
            Check::Working
        }
    }
}

struct NoDamage {
    component: usize,
    multiplier: usize,
    set: Function,
}

impl NoDamage {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            component: resolver.offset("DeadIsland.DICharacter", "DamageComponent")?,
            multiplier: resolver.offset(DAMAGE, "GlobalDamageMultiplier")?,
            set: resolver.function(DAMAGE, "SetGlobalDamageMultiplier")?,
        })
    }
}

impl Method for NoDamage {
    fn name(&self) -> &'static str {
        "daño a cero"
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        let component = ctx
            .game
            .child(subject.pawn, self.component)
            .and_then(|component| ctx.game.handle(component))
            .ok_or("sin componente de daño")?;
        let before = ctx.game.float(component.object, self.multiplier);
        let applied = Undamaged {
            multiplier: self.multiplier,
            set: self.set.clone(),
            before: before.ok_or("no pude leer el multiplicador")?,
            component,
            watch: Watch::new(ctx, subject),
        };
        // SAFETY: lo garantiza quien llama.
        unsafe { applied.multiply(ctx.game, 0.0) };
        Ok(Box::new(applied))
    }
}

struct Undamaged {
    multiplier: usize,
    set: Function,
    before: f32,
    component: Handle,
    watch: Watch,
}

impl Undamaged {
    /// # Safety
    ///
    /// Solo en el hilo del juego.
    unsafe fn multiply(&self, game: &Game, value: f32) {
        let object = self.component.object;
        if game.alive(self.component) && game.float(object, self.multiplier) != Some(value) {
            let args = [("InDamageMultiplier", Value::Float(value))];
            // SAFETY: hilo del juego y el componente sigue vivo.
            let _ = unsafe { game.call(object, &self.set, &args) };
        }
    }
}

impl Applied for Undamaged {
    unsafe fn tick(&mut self, ctx: &Ctx, _: &Subject) {
        // SAFETY: lo garantiza quien llama.
        unsafe { self.multiply(ctx.game, 0.0) };
    }

    unsafe fn verify(&mut self, ctx: &Ctx, subject: &Subject) -> Check {
        self.watch.check(ctx, subject)
    }

    unsafe fn revert(&mut self, game: &Game, _: Option<&World>) {
        // SAFETY: lo garantiza quien llama.
        unsafe { self.multiply(game, self.before) };
    }
}

/// Quitar `bCanBeDamaged`, un `bool` del personaje.
struct Undamageable {
    flag: Bit,
}

impl Undamageable {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            flag: resolver.bit("Engine.Actor", "bCanBeDamaged")?,
        })
    }
}

impl Method for Undamageable {
    fn name(&self) -> &'static str {
        "bCanBeDamaged"
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        let pawn = ctx.game.handle(subject.pawn);
        let pawn = pawn.ok_or("no pude leer el personaje")?;
        let before = ctx.game.bit(pawn.object, self.flag);
        let before = before.ok_or("no pude leer bCanBeDamaged")?;
        if !ctx.game.set_bit(pawn.object, self.flag, false) {
            return Err("no pude escribir bCanBeDamaged".into());
        }
        Ok(Box::new(Flagged {
            flag: self.flag,
            before,
            pawn,
            watch: Watch::new(ctx, subject),
        }))
    }
}

struct Flagged {
    flag: Bit,
    before: bool,
    pawn: Handle,
    watch: Watch,
}

impl Flagged {
    fn set(&self, game: &Game, value: bool) {
        let object: Object = self.pawn.object;
        if game.alive(self.pawn) && game.bit(object, self.flag) != Some(value) {
            game.set_bit(object, self.flag, value);
        }
    }
}

impl Applied for Flagged {
    unsafe fn tick(&mut self, ctx: &Ctx, _: &Subject) {
        // El juego puede cambiarlo por su cuenta.
        self.set(ctx.game, false);
    }

    unsafe fn verify(&mut self, ctx: &Ctx, subject: &Subject) -> Check {
        self.watch.check(ctx, subject)
    }

    unsafe fn revert(&mut self, game: &Game, _: Option<&World>) {
        self.set(game, self.before);
    }
}

struct Refill {
    set_health: Function,
}

impl Refill {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            set_health: resolver.function(HEALTH, "SetHealth")?,
        })
    }
}

impl Method for Refill {
    fn name(&self) -> &'static str {
        "rellenar la vida"
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        let mut applied = Refilling {
            set_health: self.set_health.clone(),
            component: component(ctx, subject)?,
        };
        // SAFETY: lo garantiza quien llama.
        unsafe { applied.tick(ctx, subject) };
        Ok(Box::new(applied))
    }
}

struct Refilling {
    set_health: Function,
    component: Handle,
}

impl Applied for Refilling {
    unsafe fn tick(&mut self, ctx: &Ctx, subject: &Subject) {
        let Some((health, max)) = ctx.game.health(subject.pawn) else {
            return;
        };
        // A un muerto no se le toca.
        if health > 0.0 && health < max && ctx.game.alive(self.component) {
            let args = [("Health", Value::Float(max))];
            // SAFETY: hilo del juego y el componente sigue vivo.
            let _ = unsafe {
                ctx.game
                    .call(self.component.object, &self.set_health, &args)
            };
        }
    }

    unsafe fn verify(&mut self, ctx: &Ctx, subject: &Subject) -> Check {
        match ctx.game.health(subject.pawn) {
            None => Check::Pending,
            Some((health, _)) if health <= 0.0 => Check::Failed("ha muerto igual"),
            // Se acaba de rellenar: si no está llena, no hace caso.
            Some((health, max)) if health < max - MARGIN => Check::Failed("no deja fijar la vida"),
            Some(_) => Check::Working,
        }
    }

    unsafe fn revert(&mut self, _: &Game, _: Option<&World>) {
        // No hay nada que deshacer: al dejar de rellenar vuelve a bajar.
    }
}
