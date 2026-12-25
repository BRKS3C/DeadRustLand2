//! Teletransporte: traer a otro jugador junto a mí o ir yo junto a él. Se hace
//! una vez; apagarlo devuelve a quien se movió adonde estaba.
//!
//! 1. El del propio juego, que solo tiene el host: lo pide al `GameMode`.
//! 2. `Actor.K2_TeleportTo`.
//!
//! Siendo invitado no hay forma conocida: el host corrige `K2_TeleportTo` e
//! ignora `ServerRequestGoto` (se probó el 2026-12-25).
//! El host puede devolver a su sitio a quien se mueve, así que la posición se
//! relee un rato después.

use std::time::{Duration, Instant};

use drl_engine::{Function, Name, Object, Value, pointer};

use crate::feature::{self, Applied, Check, Ctx, Feature, Method, Reach, Subject};
use crate::game::{Game, Handle, Resolver, World};

/// A qué distancia del otro se deja a quien se mueve, en unidades del juego
/// (centímetros).
const BESIDE: f32 = 150.0;
/// Más cerca que esto del destino es que ha llegado.
const NEAR: f32 = 300.0;
/// Desde qué lado del otro se prueba, en grados desde donde mira.
const SIDES: [f32; 4] = [0.0, 90.0, -90.0, 180.0];
/// Cuánto después de llegar se relee la posición.
const SETTLE: Duration = Duration::from_millis(2500);
/// Lo que se espera a llegar: el del juego funde la pantalla antes de mover.
const ARRIVAL: Duration = Duration::from_secs(10);

pub fn bring(resolver: &Resolver) -> Feature {
    feature(resolver, "bring", "Traer junto a mí", true)
}

pub fn goto(resolver: &Resolver) -> Feature {
    feature(resolver, "goto", "Ir junto a él", false)
}

fn feature(resolver: &Resolver, id: &'static str, label: &'static str, brings: bool) -> Feature {
    let method = |name, via: Result<Via, String>| {
        feature::method(name, via.map(|via| Teleport { name, via, brings }))
    };
    Feature {
        id,
        label,
        reach: Reach::Others,
        lasting: false,
        // Yendo yo hacia él, el que cambia soy yo.
        changes_target: brings,
        host_only: false,
        choices: [].into(),
        methods: vec![
            method("teletransporte del juego", Via::game(resolver)),
            method("K2_TeleportTo", Via::actor(resolver)),
        ],
    }
}

/// La forma de mover un personaje.
#[derive(Clone)]
enum Via {
    Game {
        story_mode: Object,
        component: usize,
        request: Function,
    },
    Actor {
        teleport: Function,
    },
}

impl Via {
    fn game(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self::Game {
            story_mode: resolver.class("DeadIsland.StoryGameMode")?,
            component: resolver.offset("DeadIsland.StoryGameMode", "PlayerTeleportComponent")?,
            request: resolver.function(
                "DeadIsland.PlayerTeleportGameModeComponent",
                "BlueprintRequestTeleportForPlayer",
            )?,
        })
    }

    fn actor(resolver: &Resolver) -> Result<Self, String> {
        Ok(Self::Actor {
            teleport: resolver.function("Engine.Actor", "K2_TeleportTo")?,
        })
    }

    /// Pide mover el personaje.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con el mundo recién leído y `pawn` vivo.
    unsafe fn send(
        &self,
        game: &Game,
        world: &World,
        pawn: Object,
        to: [f32; 3],
        yaw: f32,
    ) -> Result<(), String> {
        match self {
            Self::Game {
                story_mode,
                component,
                request,
            } => {
                let mode = world.game_mode.ok_or("no soy el host")?;
                if !game.is_a(mode, *story_mode) {
                    return Err("este modo de juego no lo tiene".into());
                }
                let component = pointer(mode.0 + component).map(Object);
                let component = component.ok_or("el modo de juego no tiene el componente")?;
                let none = Name { id: 0, number: 0 };
                let args = [
                    ("PlayerCharacter", Value::Object(Some(pawn))),
                    ("DestinationWorldLocation", Value::Vector(to)),
                    ("DestinationWorldYaw", Value::Float(yaw)),
                    ("OnCompleteObject", Value::Object(None)),
                    ("OnCompleteFunctionName", Value::Name(none)),
                    ("ActionBeginTimeoutSecs", Value::Float(5.0)),
                ];
                // SAFETY: lo garantiza quien llama; el componente es el del modo.
                let reply = unsafe { game.call(component, request, &args) };
                let reply = reply.ok_or("no pude pedir el teletransporte")?;
                if reply.bool("bOutSuccessful") != Some(true) {
                    return Err("el juego rechaza la petición".into());
                }
            }
            Self::Actor { teleport } => {
                let args = [
                    ("DestLocation", Value::Vector(to)),
                    ("DestRotation", Value::Vector([0.0, yaw, 0.0])),
                ];
                // SAFETY: lo garantiza quien llama.
                let reply = unsafe { game.call(pawn, teleport, &args) };
                let reply = reply.ok_or("no pude llamar a K2_TeleportTo")?;
                if reply.bool("ReturnValue") != Some(true) {
                    return Err("no cabe ahí".into());
                }
            }
        }
        Ok(())
    }
}

struct Teleport {
    name: &'static str,
    via: Via,
    /// Si se mueve al otro hacia mí; si no, yo hacia él.
    brings: bool,
}

impl Method for Teleport {
    fn name(&self) -> &'static str {
        self.name
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        let me = ctx.world.me().ok_or("no sé quién soy")?;
        let mine = me.pawn.ok_or("no tengo personaje")?;
        let (player, moved, anchor) = if self.brings {
            (subject.player.state, subject.pawn, mine)
        } else {
            (me.state, mine, subject.pawn)
        };
        // SAFETY: hilo del juego y personajes recién alcanzados.
        let (origin, facing, anchor_at, anchor_facing) = unsafe {
            (
                ctx.game.location(moved),
                ctx.game.rotation(moved),
                ctx.game.location(anchor),
                ctx.game.rotation(anchor),
            )
        };
        let origin = origin.ok_or("no sé dónde está")?;
        let facing = facing.ok_or("no sé hacia dónde mira")?;
        let anchor_at = anchor_at.ok_or("no sé dónde está el destino")?;
        let anchor_facing = anchor_facing.ok_or("no sé hacia dónde mira el destino")?;
        let pawn = ctx.game.handle(moved).ok_or("no pude leer su personaje")?;

        let mut refused = String::new();
        for side in SIDES {
            let angle = anchor_facing[1] + side;
            let (sin, cos) = angle.to_radians().sin_cos();
            let [x, y, z] = anchor_at;
            let target = [x + BESIDE * cos, y + BESIDE * sin, z];
            // Mirando hacia quien se queda.
            // SAFETY: hilo del juego, mundo y personaje recién leídos.
            let sent = unsafe {
                self.via
                    .send(ctx.game, ctx.world, moved, target, angle + 180.0)
            };
            match sent {
                Ok(()) => {
                    tracing::info!("teletransporte pedido: de {origin:.0?} a {target:.0?}");
                    return Ok(Box::new(Moved {
                        via: self.via.clone(),
                        player,
                        pawn,
                        origin,
                        yaw: facing[1],
                        target,
                        sent: Instant::now(),
                        arrived: None,
                        verdict: Check::Pending,
                    }));
                }
                Err(e) => refused = e,
            }
        }
        Err(refused)
    }
}

/// Alguien a quien se ha movido.
struct Moved {
    via: Via,
    /// `PlayerState` de quien se movió.
    player: Object,
    pawn: Handle,
    origin: [f32; 3],
    yaw: f32,
    target: [f32; 3],
    sent: Instant,
    arrived: Option<Instant>,
    verdict: Check,
}

impl Moved {
    /// El personaje movido, si sigue siendo el de ese jugador.
    fn pawn(&self, game: &Game, world: &World) -> Option<Object> {
        let player = world.players.iter().find(|p| p.state == self.player)?;
        let pawn = player.pawn?;
        (pawn == self.pawn.object && game.alive(self.pawn)).then_some(pawn)
    }
}

impl Applied for Moved {
    unsafe fn verify(&mut self, ctx: &Ctx, _: &Subject) -> Check {
        if self.verdict != Check::Pending {
            return self.verdict;
        }
        let Some(pawn) = self.pawn(ctx.game, ctx.world) else {
            return Check::Pending;
        };
        // SAFETY: hilo del juego y personaje recién alcanzado.
        let Some(at) = (unsafe { ctx.game.location(pawn) }) else {
            return Check::Pending;
        };
        // Estar cerca del destino no basta: si ya se salía de al lado, sin
        // moverse también se estaría cerca.
        let off = distance(at, self.target);
        let near = off < NEAR && off < distance(at, self.origin);
        if near && self.arrived.is_none() {
            self.arrived = Some(Instant::now());
        }
        let due = match self.arrived {
            Some(arrived) => arrived.elapsed() >= SETTLE,
            None => self.sent.elapsed() >= ARRIVAL,
        };
        if due {
            // Quien ha llegado y se ha ido andando sigue más cerca del destino
            // que de donde salió.
            let back = !near && distance(at, self.origin) < distance(at, self.target);
            self.verdict = if back {
                Check::Failed("sigue donde estaba (el host no lo deja)")
            } else {
                Check::Working
            };
            tracing::info!(
                "teletransporte: está en {at:.0?}, se pidió {:.0?}",
                self.target
            );
        }
        self.verdict
    }

    unsafe fn revert(&mut self, game: &Game, world: Option<&World>) {
        // Si no llegó a moverse no hay a dónde devolverlo.
        if matches!(self.verdict, Check::Failed(_)) {
            return;
        }
        let Some(world) = world else {
            return;
        };
        let Some(pawn) = self.pawn(game, world) else {
            tracing::info!("teletransporte: ya no está el mismo personaje, no se devuelve");
            return;
        };
        // SAFETY: hilo del juego, mundo y personaje recién leídos.
        match unsafe { self.via.send(game, world, pawn, self.origin, self.yaw) } {
            Ok(()) => tracing::info!("teletransporte: devuelto a {:.0?}", self.origin),
            Err(e) => tracing::warn!("teletransporte: no pude devolverlo: {e}"),
        }
    }
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b) * (a - b))
        .sum::<f32>()
        .sqrt()
}
