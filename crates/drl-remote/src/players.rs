//! La partida leída desde fuera: vida, daño que recibe y posición de cada
//! jugador, y acercarse al zombi más cercano. Sirve para comprobar un mod sin fiarse de lo
//! que diga el propio mod.

use std::collections::HashMap;
use std::thread;
use std::time::Duration;

use drl_engine::{Engine, Object, Reflection, pointer, read};
use drl_features::{Game, Resolver, World};

use crate::game::{Target, Window};
use crate::input;
use crate::ui::Ui;

/// Movimiento de ratón que gira la cámara un grado.
const TURN: f32 = 600.0 / 180.0;
/// A esta distancia (centímetros) el zombi ya puede pegar.
const REACH: f32 = 180.0;
/// Diferencia de altura a partir de la cual está en otra planta.
const FLOOR: f32 = 250.0;
/// Pasos antes de rendirse.
const STEPS: usize = 60;
/// Pasos sin acercarse a un zombi antes de buscar otro (habrá una pared).
const PATIENCE: usize = 6;

/// Lo preparado para mirar la partida.
struct Watch<'a> {
    engine: &'a Engine,
    reflection: &'a Reflection<'a>,
    game: Game,
    damage_component: usize,
    multiplier: usize,
    zombie: Object,
    owner: usize,
    control_rotation: usize,
}

fn watch(run: impl FnOnce(&Watch) -> Result<(), String>) -> Result<(), String> {
    let ui = Ui::open()?;
    let reflection = Reflection::new(ui.engine())?;
    let resolver = Resolver::new(&reflection)?;
    run(&Watch {
        engine: ui.engine(),
        reflection: &reflection,
        game: Game::prepare(&resolver)?,
        damage_component: resolver.offset("DeadIsland.DICharacter", "DamageComponent")?,
        multiplier: resolver.offset("DeadIsland.DamageableComponent", "GlobalDamageMultiplier")?,
        zombie: resolver.class("DeadIsland.DIAICharacter")?,
        owner: resolver.offset("Engine.Actor", "Owner")?,
        control_rotation: resolver.offset("Engine.Controller", "ControlRotation")?,
    })
}

pub fn print() -> Result<(), String> {
    watch(|watch| {
        let game = &watch.game;
        let world = game.world().ok_or("no llego a la partida")?;
        let host = if world.game_mode.is_some() {
            "este PC es el host (o juega solo)"
        } else {
            "este PC es invitado"
        };
        println!("{host}; {} jugadores", world.players.len());
        for player in &world.players {
            let you = if player.local { " (yo)" } else { "" };
            print!("  {}: {}{you}", player.id, player.name);
            let Some(pawn) = player.pawn else {
                println!(", sin personaje");
                continue;
            };
            if let Some((health, max)) = game.health(pawn) {
                print!(", vida {health:.0}/{max:.0}");
            }
            let multiplier = game
                .child(pawn, watch.damage_component)
                .and_then(|component| game.float(component, watch.multiplier));
            if let Some(multiplier) = multiplier {
                print!(", daño x{multiplier}");
            }
            match game.position(pawn) {
                Some([x, y, z]) => println!(", en {x:.0} {y:.0} {z:.0}"),
                None => println!(),
            }
        }
        Ok(())
    })
}

/// Cuántos enemigos vivos hay y los más cercanos, con su clase.
pub fn enemies() -> Result<(), String> {
    watch(|watch| {
        let world = watch.game.world().ok_or("no llego a la partida")?;
        let (at, _) = watch.me(&world).ok_or("no tengo personaje")?;
        let mut alive: Vec<(f32, f32, Object)> = watch
            .zombies()
            .into_iter()
            .filter_map(|zombie| {
                let to = watch.alive_at(zombie)?;
                Some((flat(at, to), to[2] - at[2], zombie))
            })
            .collect();
        alive.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!("{} enemigos vivos", alive.len());
        for (distance, height, zombie) in alive.iter().take(8) {
            let class = zombie
                .header()
                .and_then(|header| watch.engine.name(header.class))
                .unwrap_or_default();
            println!(
                "  {class}: a {:.1} m, altura {:+.1} m",
                distance / 100.0,
                height / 100.0
            );
        }
        Ok(())
    })
}

/// Gira hacia el zombi vivo más cercano de la misma planta y camina hasta él. Si
/// no consigue acercarse, prueba con el siguiente.
pub fn approach() -> Result<(), String> {
    watch(|watch| {
        let world = watch.game.world().ok_or("no llego a la partida")?;
        let zombies = watch.zombies();
        let mut unreachable = Vec::new();
        let (mut target, mut best, mut stale) = (Object(0), f32::MAX, 0);
        for step in 0..STEPS {
            let (at, yaw) = watch.me(&world).ok_or("no tengo personaje")?;
            let nearest = zombies
                .iter()
                .filter(|&zombie| !unreachable.contains(zombie))
                .filter_map(|&zombie| Some((zombie, watch.alive_at(zombie)?)))
                .filter(|(_, to)| (to[2] - at[2]).abs() < FLOOR)
                .map(|(zombie, to)| (flat(at, to), zombie, to))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let (distance, zombie, to) = nearest.ok_or("no llego a ningún zombi de esta planta")?;
            if zombie != target {
                (target, best, stale) = (zombie, f32::MAX, 0);
            }
            if distance < best - 50.0 {
                (best, stale) = (distance, 0);
            } else {
                stale += 1;
            }
            let bearing = (to[1] - at[1]).atan2(to[0] - at[0]).to_degrees();
            let turn = (bearing - yaw + 540.0).rem_euclid(360.0) - 180.0;
            let window = Window::in_front(Target::Game)?;
            input::move_by((turn * TURN) as i32, 0)?;
            if distance < REACH {
                println!("zombi a {:.1} m", distance / 100.0);
                return Ok(());
            }
            if stale > PATIENCE {
                unreachable.push(zombie);
                continue;
            }
            // Si no se ha avanzado, hay algo delante: se rodea por un lado.
            if stale > 1 {
                let side = if step % 8 < 4 { "a" } else { "d" };
                input::hold(&window, side, Duration::from_millis(500))?;
            }
            let time = (distance - REACH).clamp(100.0, 500.0) as u64;
            input::hold(&window, "w", Duration::from_millis(time))?;
            thread::sleep(Duration::from_millis(100));
        }
        Err("no llego hasta ningún zombi".into())
    })
}

impl Watch<'_> {
    /// Dónde está mi personaje y hacia dónde mira la cámara.
    fn me(&self, world: &World) -> Option<([f32; 3], f32)> {
        // El mundo es el mismo, pero el personaje se relee.
        let fresh = self.game.world()?;
        let me = fresh.me().or_else(|| world.me())?;
        let at = self.game.position(me.pawn?)?;
        let controller = pointer(me.state.0 + self.owner)?;
        let yaw = read(controller + self.control_rotation + 4).map(f32::from_le_bytes)?;
        Some((at, yaw))
    }

    /// Todos los zombis que hay, vivos o no.
    fn zombies(&self) -> Vec<Object> {
        let mut classes: HashMap<Object, bool> = HashMap::new();
        self.engine
            .objects
            .snapshot()
            .into_iter()
            .filter(|object| {
                let Some(header) = object.header() else {
                    return false;
                };
                let fits = *classes.entry(header.class).or_insert_with(|| {
                    self.reflection
                        .chain(header.class)
                        .any(|class| class == self.zombie)
                });
                fits && self
                    .engine
                    .name(*object)
                    .is_some_and(|name| !name.starts_with("Default__"))
            })
            .collect()
    }

    fn alive_at(&self, zombie: Object) -> Option<[f32; 3]> {
        if self.game.destroyed(zombie) {
            return None;
        }
        let (health, _) = self.game.health(zombie)?;
        let at = self.game.position(zombie)?;
        (health > 0.0 && at != [0.0; 3]).then_some(at)
    }
}

/// Distancia sin contar la altura.
fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
