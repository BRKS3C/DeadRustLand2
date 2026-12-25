//! Hilo propio que lee el motor, para no frenar el juego mientras busca. Solo
//! lee memoria: las llamadas al juego se dejan para su hilo (`game_thread`).
//! Mientras el menú está abierto, pide cada poco una foto de los jugadores. Aquí
//! se preparan también los mods y pasan sus órdenes al hilo del juego.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use drl_engine::{Engine, Object, Reflection};
use drl_features::{Game, Mods};
use drl_protocol::Order;
use tracing::{error, info, warn};

use crate::players::{self, Roster};
use crate::{dump, game_thread, mods};

/// Clases de las que se anotan las instancias, para ver dónde está el juego.
const WATCHED: [&str; 4] = ["World", "PlayerController", "PlayerState", "GameState"];
/// Cuántos nombres de cada cosa van al log.
const SAMPLES: usize = 8;
/// Cuánto se espera para ver qué pasa por el gancho recién puesto.
const HOOK_CHECK: Duration = Duration::from_millis(500);
/// Cada cuánto se refrescan los jugadores mientras se miran.
const REFRESH: Duration = Duration::from_millis(250);
/// Si no se pueden mirar, cuánto se espera antes de volver a intentarlo: la
/// búsqueda es cara.
const RETRY: Duration = Duration::from_secs(5);

/// Trabajo que se le puede pedir al hilo.
#[derive(Debug, Clone)]
pub enum Request {
    /// Anotar en el log lo que hay ahora en el motor.
    Inspect,
    /// Escribir el volcado en `dumps/`.
    Dump,
    /// Dejar los mods listos.
    Prepare,
    /// Encender, apagar o cambiar un mod.
    Order(Order),
}

#[derive(Default)]
pub struct EngineThread {
    requests: Option<Sender<Request>>,
    thread: Option<JoinHandle<()>>,
    roster: Arc<Roster>,
}

impl EngineThread {
    /// Arranca el hilo y anota lo que encuentre.
    pub fn start(&mut self) {
        self.stop();
        let (requests, received) = mpsc::channel();
        let worker = Worker {
            roster: Arc::clone(&self.roster),
            ..Worker::default()
        };
        let spawned = thread::Builder::new()
            .name("drl-engine".into())
            .spawn(move || worker.run(received));
        match spawned {
            Ok(thread) => {
                self.thread = Some(thread);
                self.requests = Some(requests);
                self.send(Request::Inspect);
                self.send(Request::Prepare);
            }
            Err(e) => warn!("no pude crear el hilo del motor: {e}"),
        }
    }

    /// La foto de los jugadores.
    pub fn roster(&self) -> &Roster {
        &self.roster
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

/// Lo que el hilo guarda entre una petición y otra.
#[derive(Default)]
struct Worker {
    roster: Arc<Roster>,
    engine: Option<Engine>,
    /// Con los mods ya preparados.
    game: Option<Arc<Game>>,
    /// Cuándo falló el último refresco.
    failed: Option<Instant>,
}

impl Worker {
    /// Atiende peticiones hasta que se cierre el canal.
    fn run(mut self, requests: Receiver<Request>) {
        loop {
            match requests.recv_timeout(REFRESH) {
                Ok(request) => self.attend(request),
                Err(RecvTimeoutError::Timeout) if self.roster.watched() => self.refresh(),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    /// El motor, buscado y con el hilo del juego enganchado. Si no se encontró
    /// (por ejemplo, el juego aún cargaba), se vuelve a buscar la próxima vez.
    fn engine(&mut self) -> Option<&Engine> {
        if self.engine.is_none() {
            self.engine = find();
        }
        let engine = self.engine.as_ref()?;
        if !game_thread::installed()
            && let Err(e) = hook(engine)
        {
            error!("sin hilo del juego: {e}");
        }
        Some(engine)
    }

    fn attend(&mut self, request: Request) {
        match request {
            Request::Inspect => {
                if let Some(engine) = self.engine() {
                    report(engine);
                }
            }
            Request::Dump => {
                if let Some(engine) = self.engine()
                    && let Err(e) = dump::run(engine)
                {
                    error!("volcado cancelado: {e}");
                }
            }
            Request::Prepare => {
                if let Err(e) = self.game() {
                    error!("mods sin preparar: {e}");
                }
            }
            Request::Order(order) => {
                let sent = self
                    .game()
                    .and_then(|_| game_thread::run(move || mods::order(&order)));
                if let Err(e) = sent {
                    error!("no puedo atender la orden: {e}");
                }
            }
        }
    }

    /// Lo del juego, preparando los mods la primera vez.
    fn game(&mut self) -> Result<Arc<Game>, String> {
        if let Some(game) = &self.game {
            return Ok(Arc::clone(game));
        }
        let start = Instant::now();
        let engine = self.engine().ok_or("motor no encontrado")?;
        let loaded = Mods::load(&Reflection::new(engine)?)?;
        let game = loaded.game();
        game_thread::run(move || mods::install(loaded))?;
        info!("mods preparados en {} ms", start.elapsed().as_millis());
        Ok(Arc::clone(self.game.insert(game)))
    }

    /// Pide una foto nueva de los jugadores. Lo que falle queda en la propia
    /// foto, y en el log solo la primera vez.
    fn refresh(&mut self) {
        if self.failed.is_some_and(|at| at.elapsed() < RETRY) {
            return;
        }
        self.failed = None;
        if let Err(e) = self.ask_players() {
            if self.roster.fail(&e) {
                error!("no puedo mirar los jugadores: {e}");
            }
            self.failed = Some(Instant::now());
        }
    }

    /// Deja en el hilo del juego la orden de tomar la foto.
    fn ask_players(&mut self) -> Result<(), String> {
        let game = self.game()?;
        let roster = Arc::clone(&self.roster);
        game_thread::run(move || {
            // SAFETY: las órdenes de `game_thread` se ejecutan en el hilo del juego.
            match unsafe { players::read(&game) } {
                Some((list, host)) => roster.publish(list, host),
                // Normal mientras carga un mapa: no va al log.
                None => {
                    roster.fail("no llego a la lista de jugadores");
                }
            }
        })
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
