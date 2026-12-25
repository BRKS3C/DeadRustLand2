//! Hilo propio que lee el motor, para no frenar el juego mientras busca. Solo
//! lee memoria: las llamadas al juego irán en su hilo.

use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use drl_engine::{Engine, Object};
use tracing::{error, info, warn};

use crate::dump;

/// Clases de las que se anotan las instancias, para ver dónde está el juego.
const WATCHED: [&str; 4] = ["World", "PlayerController", "PlayerState", "GameState"];
/// Cuántos nombres de cada cosa van al log.
const SAMPLES: usize = 8;

/// Trabajo que se le puede pedir al hilo.
#[derive(Debug, Clone, Copy)]
pub enum Request {
    /// Anotar en el log lo que hay ahora en el motor.
    Inspect,
    /// Escribir el volcado en `dumps/`.
    Dump,
}

#[derive(Default)]
pub struct EngineThread {
    requests: Option<Sender<Request>>,
    thread: Option<JoinHandle<()>>,
}

impl EngineThread {
    /// Arranca el hilo y anota lo que encuentre.
    pub fn start(&mut self) {
        let (requests, received) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("drl-engine".into())
            .spawn(move || {
                let mut engine = None;
                for request in received {
                    // Si falló (por ejemplo, el juego aún cargaba), se reintenta.
                    engine = engine.or_else(find);
                    let Some(engine) = &engine else {
                        continue;
                    };
                    match request {
                        Request::Inspect => report(engine),
                        Request::Dump => {
                            if let Err(e) = dump::run(engine) {
                                error!("volcado cancelado: {e}");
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
