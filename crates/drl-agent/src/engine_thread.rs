//! Hilo propio que lee el motor, para no frenar el juego mientras busca. Solo
//! lee memoria: las llamadas al juego se dejan para su hilo (`game_thread`).

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use drl_engine::{Engine, Object, Reflection};
use tracing::{error, info, warn};

use crate::players::Players;
use crate::{dump, game_thread};

/// Clases de las que se anotan las instancias, para ver dónde está el juego.
const WATCHED: [&str; 4] = ["World", "PlayerController", "PlayerState", "GameState"];
/// Cuántos nombres de cada cosa van al log.
const SAMPLES: usize = 8;
/// Cuánto se espera para ver qué pasa por el gancho recién puesto.
const HOOK_CHECK: Duration = Duration::from_millis(500);

/// Trabajo que se le puede pedir al hilo.
#[derive(Debug, Clone, Copy)]
pub enum Request {
    /// Anotar en el log lo que hay ahora en el motor.
    Inspect,
    /// Escribir el volcado en `dumps/`.
    Dump,
    /// Anotar la vida de los jugadores, preguntándosela al juego.
    Health,
}

#[derive(Default)]
pub struct EngineThread {
    requests: Option<Sender<Request>>,
    thread: Option<JoinHandle<()>>,
}

impl EngineThread {
    /// Arranca el hilo y anota lo que encuentre.
    pub fn start(&mut self) {
        self.stop();
        let (requests, received) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("drl-engine".into())
            .spawn(move || {
                let mut engine = None;
                let mut players = None;
                for request in received {
                    // Si falló (por ejemplo, el juego aún cargaba), se reintenta.
                    engine = engine.or_else(find);
                    let Some(engine) = &engine else {
                        continue;
                    };
                    if !game_thread::installed()
                        && let Err(e) = hook(engine)
                    {
                        error!("sin hilo del juego: {e}");
                    }
                    match request {
                        Request::Inspect => report(engine),
                        Request::Dump => {
                            if let Err(e) = dump::run(engine) {
                                error!("volcado cancelado: {e}");
                            }
                        }
                        Request::Health => {
                            if let Err(e) = health(engine, &mut players) {
                                error!("no puedo mirar la vida: {e}");
                            }
                        }
                    }
                }
            });
        match spawned {
            Ok(thread) => {
                self.thread = Some(thread);
                self.requests = Some(requests);
                self.send(Request::Inspect);
            }
            Err(e) => warn!("no pude crear el hilo del motor: {e}"),
        }
    }

    pub fn send(&self, request: Request) {
        if let Some(requests) = &self.requests {
            let _ = requests.send(request);
        }
    }

    /// Espera a que el hilo acabe: no puede seguir vivo cuando la DLL salga.
    pub fn stop(&mut self) {
        self.requests = None;
        if let Some(thread) = self.thread.take()
            && thread.join().is_err()
        {
            warn!("el hilo del motor terminó mal");
        }
    }
}

fn find() -> Option<Engine> {
    let start = Instant::now();
    match Engine::find() {
        Ok(engine) => {
            info!(
                "motor encontrado en {} ms: nombres en exe+{:#x}, objetos en exe+{:#x}",
                start.elapsed().as_millis(),
                engine.names.address.wrapping_sub(engine.base),
                engine.objects.address.wrapping_sub(engine.base),
            );
            Some(engine)
        }
        Err(e) => {
            error!("motor desactivado: {e}");
            None
        }
    }
}

/// Engancha el hilo del juego y comprueba que por el gancho pasa lo esperado.
fn hook(engine: &Engine) -> Result<(), String> {
    let caller = Reflection::new(engine)?.caller()?;
    game_thread::install(caller.address)?;
    info!(
        "ProcessEvent enganchado: exe+{:#x}, posición {} de la tabla virtual",
        caller.address.wrapping_sub(engine.base),
        caller.slot,
    );

    thread::sleep(HOOK_CHECK);
    let traffic = game_thread::traffic();
    info!(
        "en {} ms: {} llamadas, {} en el hilo del juego",
        HOOK_CHECK.as_millis(),
        traffic.calls,
        traffic.game_calls,
    );
    if traffic.game_calls == 0 {
        warn!("el hilo del juego aún no ha llamado a ProcessEvent");
        return Ok(());
    }
    let function = Object(traffic.last_function);
    let class = function
        .header()
        .and_then(|header| engine.name(header.class));
    if class.is_some_and(|class| class.ends_with("Function")) {
        let path = engine.path(function).unwrap_or_else(|| "?".into());
        info!("última función: {path}");
        Ok(())
    } else {
        game_thread::release();
        Err("lo enganchado no recibe funciones: no era ProcessEvent".into())
    }
}

/// Deja en el hilo del juego la orden de anotar la vida.
fn health(engine: &Engine, players: &mut Option<Arc<Players>>) -> Result<(), String> {
    let players = match players {
        Some(players) => players,
        None => {
            let start = Instant::now();
            let reflection = Reflection::new(engine)?;
            let prepared = Players::prepare(&reflection, reflection.caller()?)?;
            info!("jugadores preparados en {} ms", start.elapsed().as_millis());
            players.insert(Arc::new(prepared))
        }
    };
    let players = Arc::clone(players);
    game_thread::run(move || {
        let start = Instant::now();
        // SAFETY: las órdenes de `game_thread` se ejecutan en el hilo del juego.
        unsafe { players.log_health() };
        info!("{} µs en el hilo del juego", start.elapsed().as_micros());
    })
}

fn report(engine: &Engine) {
    let start = Instant::now();
    let objects = engine.objects.snapshot();
    let mut classes: HashMap<Object, String> = HashMap::new();
    let mut watched: [Vec<Object>; WATCHED.len()] = Default::default();
    let mut game_packages = Vec::new();
    let mut named = 0;

    for &object in &objects {
        let Some(header) = object.header() else {
            continue;
        };
        let Some(name) = engine.names.resolve(header.name) else {
            continue;
        };
        named += 1;
        let class = classes
            .entry(header.class)
            .or_insert_with(|| engine.name(header.class).unwrap_or_default());
        if class == "Package" && name.starts_with("/Game/") {
            game_packages.push(object);
        }
        // `Default__` y `_GEN_VARIABLE` son plantillas, no algo que esté en el
        // juego.
        if !name.starts_with("Default__") && !name.ends_with("_GEN_VARIABLE") {
            for (wanted, found) in WATCHED.iter().zip(&mut watched) {
                // `World` exacto: muchas clases acaban así sin ser un mundo. El
                // resto, por cómo acaba la clase (las de Blueprint, en `_C`).
                let matches = if *wanted == "World" {
                    class == wanted
                } else {
                    class.trim_end_matches("_C").ends_with(wanted)
                };
                if matches {
                    found.push(object);
                }
            }
        }
    }

    let (used, max) = engine.objects.size().unwrap_or_default();
    info!(
        "objetos: {} vivos ({used} posiciones de {max}), {named} con nombre, de {} clases; {} bloques de nombres",
        objects.len(),
        classes.len(),
        engine.names.block_count().unwrap_or_default(),
    );

    let spread = objects.iter().step_by((objects.len() / SAMPLES).max(1));
    log_objects(engine, &classes, "muestra", spread.copied());
    info!("paquetes de /Game/ cargados: {}", game_packages.len());
    log_objects(engine, &classes, "paquete", game_packages.into_iter());
    for (wanted, found) in WATCHED.iter().zip(watched) {
        info!("instancias de *{wanted}*: {}", found.len());
        log_objects(engine, &classes, wanted, found.into_iter());
    }
    info!("anotado en {} ms", start.elapsed().as_millis());
}

fn log_objects(
    engine: &Engine,
    classes: &HashMap<Object, String>,
    label: &str,
    objects: impl Iterator<Item = Object>,
) {
    for object in objects.take(SAMPLES) {
        let class = object
            .header()
            .and_then(|header| classes.get(&header.class));
        let class = class.map_or("?", String::as_str);
        let path = engine.path(object).unwrap_or_else(|| "?".into());
        info!("  {label}: {class} {path}");
    }
}
