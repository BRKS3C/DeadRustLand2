//! Stamina infinita.
//!
//! 1. La del modo furia: el juego no la gasta con `bInfiniteStaminaExpressionValue`.
//!    Solo sirve siendo host: como invitado el host la descuenta igual.
//! 2. Devolvérsela al host, restando en negativo con `ServerDecrementStamina`.
//!    Siendo invitado es la buena: la cuenta del host no llega a vaciarse.
//! 3. Rellenarla en cada latido. Aquí no baja, pero la cuenta del host sí.
//!
//! Probado el 2026-12-25 como host y como invitado.

use std::time::Duration;

use drl_engine::{Function, Value};

use crate::feature::{self, Applied, Check, Ctx, Feature, Method, Reach, Subject};
use crate::game::{Bit, Game, Handle, Resolver, World};
use crate::gear::{Every, NoDrop, Stuck};

const STAMINA: &str = "DeadIsland.StaminaComponent";
const PLAYER_STAMINA: &str = "DeadIsland.PlayerStaminaComponent";
/// Diferencias menores que esta no cuentan.
const MARGIN: f32 = 0.5;

pub fn feature(resolver: &Resolver) -> Feature {
    Feature {
        id: "stamina",
        label: "Stamina infinita",
        reach: Reach::Anyone,
        lasting: true,
        changes_target: true,
        host_only: false,
        choices: [].into(),
        methods: vec![
            feature::method("modo furia", Fury::new(resolver)),
            feature::method("devolvérsela al host", GiveBack::new(resolver)),
            feature::method("rellenarla", Refill::new(resolver)),
        ],
    }
}

/// Dónde está la stamina de un personaje.
#[derive(Debug, Clone, Copy)]
struct Parts {
    component: usize,
    stamina: usize,
    max: usize,
    server: usize,
}

impl Parts {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            component: resolver.offset("DeadIsland.DICharacter", "StaminaComponent")?,
            stamina: resolver.offset(STAMINA, "Stamina")?,
            max: resolver.offset(STAMINA, "MaxStamina")?,
            server: resolver.offset(PLAYER_STAMINA, "ServerStamina")?,
        })
    }

    fn of(&self, ctx: &Ctx, subject: &Subject) -> Result<Handle, String> {
        ctx.game
            .child(subject.pawn, self.component)
            .and_then(|component| ctx.game.handle(component))
            .ok_or_else(|| "sin componente de stamina".into())
    }

    /// Pone la stamina (la de aquí y la copia de la del host) al máximo.
    fn fill(&self, game: &Game, component: Handle) {
        if !game.alive(component) {
            return;
        }
        let object = component.object;
        let Some(max) = game.float(object, self.max) else {
            return;
        };
        for offset in [self.stamina, self.server] {
            if game.float(object, offset) != Some(max) {
                game.set_bytes(object, offset, &max.to_le_bytes());
            }
        }
    }
}

struct Fury {
    parts: Parts,
    flag: Bit,
}

impl Fury {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            parts: Parts::new(resolver)?,
            flag: resolver.bit(PLAYER_STAMINA, "bInfiniteStaminaExpressionValue")?,
        })
    }
}

impl Method for Fury {
    fn name(&self) -> &'static str {
        "modo furia"
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        if ctx.world.game_mode.is_none() {
            return Err("como invitado el host la descuenta igual".into());
        }
        let component = self.parts.of(ctx, subject)?;
        let before = ctx.game.bit(component.object, self.flag);
        let mut applied = Furious {
            parts: self.parts,
            flag: self.flag,
            before: before.ok_or("no pude leer bInfiniteStaminaExpressionValue")?,
            component,
            watch: NoDrop::default(),
        };
        // Se llena una vez: a partir de ahí el juego no debe gastarla.
        self.parts.fill(ctx.game, component);
        // SAFETY: lo garantiza quien llama.
        unsafe { applied.tick(ctx, subject) };
        Ok(Box::new(applied))
    }
}

struct Furious {
    parts: Parts,
    flag: Bit,
    before: bool,
    component: Handle,
    watch: NoDrop,
}

impl Applied for Furious {
    unsafe fn tick(&mut self, ctx: &Ctx, _: &Subject) {
        // El juego la quita al acabar la furia.
        if ctx.game.alive(self.component) {
            ctx.game.set_bit(self.component.object, self.flag, true);
        }
    }

    unsafe fn verify(&mut self, ctx: &Ctx, _: &Subject) -> Check {
        let Some(stamina) = ctx.game.float(self.component.object, self.parts.stamina) else {
            return Check::Pending;
        };
        if self.watch.dropped(self.component.object, stamina) {
            Check::Failed("la stamina ha bajado")
        } else {
            Check::Working
        }
    }

    unsafe fn revert(&mut self, game: &Game, _: Option<&World>) {
        if game.alive(self.component) {
            game.set_bit(self.component.object, self.flag, self.before);
        }
    }
}

struct Refill {
    parts: Parts,
}

impl Refill {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            parts: Parts::new(resolver)?,
        })
    }
}

impl Method for Refill {
    fn name(&self) -> &'static str {
        "rellenarla"
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        let component = self.parts.of(ctx, subject)?;
        self.parts.fill(ctx.game, component);
        Ok(Box::new(Refilling {
            parts: self.parts,
            component,
        }))
    }
}

struct Refilling {
    parts: Parts,
    component: Handle,
}

impl Applied for Refilling {
    unsafe fn tick(&mut self, ctx: &Ctx, _: &Subject) {
        self.parts.fill(ctx.game, self.component);
    }

    unsafe fn verify(&mut self, ctx: &Ctx, _: &Subject) -> Check {
        let object = self.component.object;
        let value = |offset| ctx.game.float(object, offset);
        match (value(self.parts.stamina), value(self.parts.max)) {
            (Some(stamina), Some(max)) if stamina < max - MARGIN => {
                Check::Failed("no deja fijar la stamina")
            }
            (Some(_), Some(_)) => Check::Working,
            _ => Check::Pending,
        }
    }

    unsafe fn revert(&mut self, _: &Game, _: Option<&World>) {
        // Al dejar de rellenar vuelve a gastarse.
    }
}

struct GiveBack {
    parts: Parts,
    decrement: Function,
}

impl GiveBack {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self {
            parts: Parts::new(resolver)?,
            decrement: resolver.function(STAMINA, "ServerDecrementStamina")?,
        })
    }
}

impl Method for GiveBack {
    fn name(&self) -> &'static str {
        "devolvérsela al host"
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        Ok(Box::new(Giving {
            parts: self.parts,
            decrement: self.decrement.clone(),
            component: self.parts.of(ctx, subject)?,
            every: Every::default(),
            stuck: Stuck::default(),
        }))
    }
}

struct Giving {
    parts: Parts,
    decrement: Function,
    component: Handle,
    every: Every,
    stuck: Stuck,
}

impl Giving {
    /// La que le falta en la cuenta del host.
    fn missing(&self, game: &Game) -> Option<f32> {
        let object = self.component.object;
        let server = game.float(object, self.parts.server)?;
        let max = game.float(object, self.parts.max)?;
        Some(max - server)
    }
}

impl Applied for Giving {
    unsafe fn tick(&mut self, ctx: &Ctx, _: &Subject) {
        if !ctx.game.alive(self.component) {
            return;
        }
        let missing = self.missing(ctx.game).filter(|&missing| missing > MARGIN);
        if let Some(missing) = missing
            && self.every.due(0, Duration::from_millis(250))
        {
            let args = [("ByAmount", Value::Float(-missing))];
            // SAFETY: hilo del juego y el componente sigue vivo.
            let _ = unsafe { ctx.game.call(self.component.object, &self.decrement, &args) };
        }
        let object = self.component.object;
        if let Some(max) = ctx.game.float(object, self.parts.max) {
            ctx.game
                .set_bytes(object, self.parts.stamina, &max.to_le_bytes());
        }
    }

    unsafe fn verify(&mut self, ctx: &Ctx, _: &Subject) -> Check {
        let Some(missing) = self.missing(ctx.game) else {
            return Check::Pending;
        };
        let limit = Duration::from_millis(1500);
        if self.stuck.for_too_long(0, missing > MARGIN, limit) {
            Check::Failed("el host no la devuelve")
        } else {
            Check::Working
        }
    }

    unsafe fn revert(&mut self, _: &Game, _: Option<&World>) {
        // Lo devuelto no se quita: es su propia stamina.
    }
}
