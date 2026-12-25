//! Invocar zombis junto a un jugador, de cualquier tipo que tenga el juego.
//! Apagarlo borra los invocados. Solo el host: los creados por un invitado no
//! existirían para nadie más.
//!
//! La lista sale de la tabla de nombres del motor, que tiene la ruta de todas
//! las clases aunque no estén cargadas, y la que haga falta se carga con las
//! funciones del propio juego.
//!
//! Los zombis se le piden al sistema de apariciones del juego, que es quien les
//! pone lo que necesitan para generarse. Crearlos a mano (`SpawnAIFromClass` o
//! `BeginDeferredActorSpawnFromClass`, con o sin el contexto de generación
//! escrito) los deja en cruz, sin animación y con la malla provisional (se probó
//! el 2026-12-25).
//!
//! El juego no avisa de cuál ha creado: se reconocen porque son nuevos, de la
//! clase pedida y están donde se pidieron.

use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use drl_engine::{Function, Object, Value};

use crate::feature::{self, Applied, Check, Ctx, Feature, Method, Pick, Reach, Subject};
use crate::game::{Game, Handle, Resolver, World};

const BY_SPAWNABLE: &str = "apariciones del juego";
const BY_TASK: &str = "tarea de aparición";
/// A qué distancia del jugador aparecen, en centímetros.
const DISTANCE: f32 = 450.0;
/// Desde dónde, en grados desde donde mira.
const SIDES: [f32; 6] = [0.0, 35.0, -35.0, 90.0, -90.0, 180.0];
/// Cuánto puede apartar el juego a uno de donde se pidió y seguir siendo ese.
const NEAR: f32 = 1500.0;
/// Cada cuánto se mira si han llegado.
const LOOK: Duration = Duration::from_millis(250);
/// Cuánto se esperan.
const ARRIVE: Duration = Duration::from_secs(10);
/// En el nombre de una clase de enemigo, lo que dice que no es un zombi.
const NOT_ZOMBIES: [&str; 4] = ["Projectile", "ActionParams", "DismemberedLimb", "EnemyTank"];

pub fn feature(resolver: &Resolver) -> Feature {
    let summon = Summon::new(resolver).map(Arc::new);
    let choices: Vec<String> = summon.as_ref().map_or_else(
        |_| Vec::new(),
        |summon| {
            let labels = summon.classes.iter().map(|(label, _)| label.clone());
            labels.collect()
        },
    );
    tracing::info!("tipos de zombi: {}", choices.len());
    let way = |name, built: Result<Way, String>| {
        let spawns = summon.clone().and_then(|summon| {
            Ok(Spawns {
                name,
                summon,
                way: Arc::new(built?),
            })
        });
        feature::method(name, spawns)
    };
    Feature {
        id: "spawn",
        label: "Invocar zombis",
        reach: Reach::Anyone,
        lasting: false,
        changes_target: false,
        host_only: true,
        choices: choices.into(),
        methods: vec![
            way(BY_SPAWNABLE, Way::spawnable(resolver)),
            way(BY_TASK, Way::task(resolver)),
        ],
    }
}

/// Lo del juego que hace falta con cualquiera de las dos formas de pedirlos.
struct Summon {
    /// Nombre corto y ruta de cada clase.
    classes: Vec<(String, String)>,
    system: Object,
    make_path: Function,
    to_reference: Function,
    load: Function,
    statics: Object,
    all_actors: Function,
    destroy: Function,
    /// Toda clase de zombi hereda de esta.
    zombie: Object,
    procedural: usize,
    data: usize,
    /// Los `SpawnParams`: cuánto ocupan y dónde va cada cosa.
    params: usize,
    position: usize,
    facing: usize,
    priority: usize,
}

/// Una clase de zombi ya cargada.
struct Kind {
    class: Object,
    /// La referencia blanda a ella, tal como la da el juego.
    reference: Vec<u8>,
}

/// Cómo se le piden al juego.
enum Way {
    /// `SpawnHandlerLibrary.RequestSpawn`, con un `RuntimeSpawnable` hecho aquí.
    Spawnable {
        create: Function,
        class: Object,
        class_to_spawn: usize,
        library: Object,
        request: Function,
        /// A quién "avisa" el juego al crearlo.
        notify: Function,
    },
    /// `RequestSpawnActorTask`, como los grupos de zombis del juego.
    Task {
        library: Object,
        spawn: Function,
        activate: Function,
        /// Dónde guarda un personaje su controlador.
        controller: usize,
    },
}

impl Way {
    fn spawnable(resolver: &Resolver) -> Result<Self, String> {
        const SPAWNABLE: &str = "EmergentSystem.RuntimeSpawnable";
        const LIBRARY: &str = "SpawnHandler.SpawnHandlerLibrary";
        Ok(Self::Spawnable {
            create: resolver.function("Engine.GameplayStatics", "SpawnObject")?,
            class: resolver.class(SPAWNABLE)?,
            class_to_spawn: resolver.offset(SPAWNABLE, "ClassToSpawn")?,
            library: resolver.default_object(LIBRARY)?,
            request: resolver.function(LIBRARY, "RequestSpawn")?,
            notify: resolver.function("Engine.Actor", "ForceNetUpdate")?,
        })
    }

    fn task(resolver: &Resolver) -> Result<Self, String> {
        const TASK: &str = "EmergentSystem.RequestSpawnActorTask";
        Ok(Self::Task {
            library: resolver.default_object(TASK)?,
            spawn: resolver.function(TASK, "SpawnActor")?,
            activate: resolver.function("GameplayTasks.GameplayTask", "ReadyForActivation")?,
            controller: resolver.offset("Engine.Pawn", "Controller")?,
        })
    }
}

impl Summon {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        const SYSTEM: &str = "Engine.KismetSystemLibrary";
        const STATICS: &str = "Engine.GameplayStatics";
        const PARAMS: &str = "SpawnHandler.SpawnParams";
        const ZOMBIE: &str = "DeadIsland.DIAICharacter";
        let mut classes: Vec<(String, String)> = resolver
            .names(|name| {
                name.starts_with("/Game/")
                    && name.contains("/Enemies/")
                    && name.contains(".BP_")
                    && name.ends_with("_C")
            })
            .into_iter()
            .filter_map(|path| {
                let (_, class) = path.rsplit_once(".BP_")?;
                let label = class.strip_suffix("_C")?;
                let zombie = !label.starts_with("Base_")
                    && !NOT_ZOMBIES.iter().any(|other| label.starts_with(other));
                zombie.then(|| (label.to_owned(), path.clone()))
            })
            .collect();
        classes.sort();
        classes.dedup_by(|a, b| a.0 == b.0);
        Ok(Self {
            classes,
            system: resolver.default_object(SYSTEM)?,
            make_path: resolver.function(SYSTEM, "MakeSoftClassPath")?,
            to_reference: resolver.function(SYSTEM, "Conv_SoftClassPathToSoftClassRef")?,
            load: resolver.function(SYSTEM, "LoadClassAsset_Blocking")?,
            statics: resolver.default_object(STATICS)?,
            all_actors: resolver.function(STATICS, "GetAllActorsOfClass")?,
            destroy: resolver.function("Engine.Actor", "K2_DestroyActor")?,
            zombie: resolver.class(ZOMBIE)?,
            procedural: resolver.offset(ZOMBIE, "ProceduralPropertiesComponent")?,
            data: resolver.offset("DeadIsland.ProceduralComponent", "ProceduralProperties")?,
            params: resolver.size(PARAMS)?,
            position: resolver.offset(PARAMS, "Position")?,
            facing: resolver.offset(PARAMS, "Facing")?,
            priority: resolver.offset(PARAMS, "Priority")?,
        })
    }

    /// La clase de ese tipo, cargándola si hace falta.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego.
    unsafe fn kind(&self, game: &Game, label: &str) -> Result<Kind, String> {
        let (_, path) = self
            .classes
            .iter()
            .find(|(known, _)| known == label)
            .ok_or("no conozco ese tipo")?;
        // SAFETY: funciones estáticas sobre el objeto por defecto de su clase.
        unsafe {
            let args = [("PathString", Value::Str(path))];
            let path = game
                .call(self.system, &self.make_path, &args)
                .and_then(|reply| reply.raw("ReturnValue"))
                .ok_or("no pude preparar la ruta")?;
            let args = [("SoftClassPath", Value::Raw(&path))];
            let reference = game
                .call(self.system, &self.to_reference, &args)
                .and_then(|reply| reply.raw("ReturnValue"))
                .ok_or("no pude preparar la referencia")?;
            let args = [("AssetClass", Value::Raw(&reference))];
            let class = game
                .call(self.system, &self.load, &args)
                .and_then(|reply| reply.object("ReturnValue"))
                .ok_or_else(|| format!("el juego no puede cargar {label}"))?;
            Ok(Kind { class, reference })
        }
    }

    /// Los zombis que hay en el mapa.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con `near` vivo.
    unsafe fn enemies(&self, game: &Game, near: Object) -> Vec<Object> {
        let args = [
            ("WorldContextObject", Value::Object(Some(near))),
            ("ActorClass", Value::Object(Some(self.zombie))),
        ];
        // SAFETY: lo garantiza quien llama.
        unsafe { game.call(self.statics, &self.all_actors, &args) }
            .and_then(|reply| reply.raw("OutActors"))
            .map(|array| game.objects_in(&array))
            .unwrap_or_default()
    }

    /// Los `SpawnParams` de uno en ese sitio.
    fn params(&self, at: [f32; 3], yaw: f32) -> Vec<u8> {
        let mut bytes = vec![0; self.params];
        let mut put = |offset: usize, values: &[f32]| {
            for (i, value) in values.iter().enumerate() {
                let from = offset + i * 4;
                if let Some(slot) = bytes.get_mut(from..from + 4) {
                    slot.copy_from_slice(&value.to_le_bytes());
                }
            }
        };
        put(self.position, &at);
        put(self.facing, &[0.0, yaw, 0.0]);
        put(self.priority, &[1.0]);
        bytes
    }

    /// Pide uno al juego.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con `ctx` recién leído, `near` vivo y la clase
    /// cargada.
    unsafe fn ask(
        &self,
        ctx: &Ctx,
        way: &Way,
        near: Object,
        kind: &Kind,
        at: [f32; 3],
        yaw: f32,
    ) -> Result<(), String> {
        let game = ctx.game;
        let params = self.params(at, yaw);
        // SAFETY: lo garantiza quien llama; los objetos sobre los que se llama
        // son los por defecto de su clase o los que acaba de devolver el juego.
        unsafe {
            match way {
                Way::Spawnable {
                    create,
                    class,
                    class_to_spawn,
                    library,
                    request,
                    notify,
                } => {
                    // Sin nadie a quien avisar, el juego acepta la petición y no
                    // crea nada. La función no tiene parámetros: da igual con
                    // cuáles la llame.
                    let callback = game
                        .delegate(near, notify)
                        .ok_or("no pude preparar el aviso")?;
                    let args = [
                        ("ObjectClass", Value::Object(Some(*class))),
                        ("Outer", Value::Object(Some(ctx.world.address))),
                    ];
                    let spawnable = game
                        .call(self.statics, create, &args)
                        .and_then(|reply| reply.object("ReturnValue"))
                        .ok_or("no pude crear el pedido")?;
                    if !game.set_bytes(spawnable, *class_to_spawn, &kind.reference) {
                        return Err("no pude escribir la clase pedida".into());
                    }
                    // Una interfaz son dos punteros: al objeto y a la tabla de la
                    // interfaz dentro de él, que va justo antes de su primera
                    // propiedad.
                    let table = spawnable.0 + class_to_spawn - 8;
                    let interface = [spawnable.0 as u64, table as u64].map(u64::to_le_bytes);
                    let interface = interface.concat();
                    let args = [
                        ("WorldContext", Value::Object(Some(near))),
                        ("Spawnable", Value::Raw(&interface)),
                        ("SpawnParams", Value::Raw(&params)),
                        ("SpawnCallback", Value::Raw(&callback)),
                    ];
                    game.call(*library, request, &args)
                        .and_then(|reply| reply.bool("ReturnValue"))
                        .filter(|&accepted| accepted)
                        .map(|_| ())
                        .ok_or_else(|| "el juego rechaza la petición".into())
                }
                Way::Task {
                    library,
                    spawn,
                    activate,
                    controller,
                } => {
                    // La tarea necesita un dueño, y los controladores de IA lo son.
                    let owner = self
                        .enemies(game, near)
                        .into_iter()
                        .find_map(|enemy| game.child(enemy, *controller))
                        .ok_or("no hay ningún zombi que sirva de dueño a la tarea")?;
                    let args = [
                        ("WorldContextObject", Value::Object(Some(owner))),
                        ("SpawnHandlerParams", Value::Raw(&params)),
                        ("Class", Value::Object(Some(kind.class))),
                    ];
                    let task = game
                        .call(*library, spawn, &args)
                        .and_then(|reply| reply.object("ReturnValue"))
                        .ok_or("el juego no crea la tarea")?;
                    game.call(task, activate, &[])
                        .map(|_| ())
                        .ok_or_else(|| "no pude activar la tarea".into())
                }
            }
        }
    }

    /// Si ya tiene sus datos generados. Antes de eso no se toca.
    fn generated(&self, game: &Game, pawn: Object) -> bool {
        game.child(pawn, self.procedural)
            .and_then(|component| game.child(component, self.data))
            .is_some()
    }
}

struct Spawns {
    name: &'static str,
    summon: Arc<Summon>,
    way: Arc<Way>,
}

impl Method for Spawns {
    fn name(&self) -> &'static str {
        self.name
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        let mut summoned = Summoned {
            summon: Arc::clone(&self.summon),
            way: Arc::clone(&self.way),
            zombies: Vec::new(),
            pending: Vec::new(),
            known: HashSet::new(),
            since: Instant::now(),
            looked: Instant::now(),
        };
        // SAFETY: lo garantiza quien llama.
        unsafe { summoned.ask(ctx, subject) }?;
        Ok(Box::new(summoned))
    }
}

/// Uno pedido que aún no se ha visto.
struct Pending {
    class: Object,
    at: [f32; 3],
}

struct Summoned {
    summon: Arc<Summon>,
    way: Arc<Way>,
    zombies: Vec<Handle>,
    pending: Vec<Pending>,
    /// Los que ya estaban antes de pedir nada, y los ya reconocidos.
    known: HashSet<Object>,
    since: Instant,
    looked: Instant,
}

impl Summoned {
    /// Pide los elegidos alrededor del jugador.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con un `ctx` recién leído.
    unsafe fn ask(&mut self, ctx: &Ctx, subject: &Subject) -> Result<(), String> {
        let pick: &Pick = subject.pick.ok_or("no se ha elegido ningún tipo")?;
        let game = ctx.game;
        let near = subject.pawn;
        // SAFETY: hilo del juego y personaje recién alcanzado.
        let (kind, anchor, facing) = unsafe {
            self.known.extend(self.summon.enemies(game, near));
            (
                self.summon.kind(game, &pick.choice)?,
                game.location(near).ok_or("no sé dónde está")?,
                game.rotation(near).ok_or("no sé hacia dónde mira")?,
            )
        };
        for number in 0..usize::from(pick.count) {
            let angle = facing[1] + SIDES[number % SIDES.len()];
            let reach = DISTANCE + 100.0 * (number / SIDES.len()) as f32;
            let (sin, cos) = angle.to_radians().sin_cos();
            let [x, y, z] = anchor;
            let at = [x + reach * cos, y + reach * sin, z + 20.0];
            // Mirando hacia el jugador.
            // SAFETY: hilo del juego, clase cargada y personaje vivo.
            unsafe {
                self.summon
                    .ask(ctx, &self.way, near, &kind, at, angle + 180.0)
            }?;
            self.pending.push(Pending {
                class: kind.class,
                at,
            });
        }
        self.since = Instant::now();
        tracing::info!("{} de {} pedidos", pick.count, pick.choice);
        Ok(())
    }

    /// Reconoce los que hayan llegado.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con `near` vivo.
    unsafe fn collect(&mut self, game: &Game, near: Object) {
        // SAFETY: lo garantiza quien llama.
        for enemy in unsafe { self.summon.enemies(game, near) } {
            if self.known.contains(&enemy) {
                continue;
            }
            let Some(at) = game.position(enemy) else {
                continue;
            };
            let fits = |p: &Pending| {
                let far = (0..3).map(|i| (p.at[i] - at[i]).powi(2)).sum::<f32>();
                game.is_a(enemy, p.class) && far < NEAR * NEAR
            };
            if let Some(index) = self.pending.iter().position(fits)
                && let Some(handle) = game.handle(enemy)
            {
                self.pending.remove(index);
                self.known.insert(enemy);
                self.zombies.push(handle);
                let generated = self.summon.generated(game, enemy);
                tracing::info!("zombi llegado; generado: {generated}");
            }
        }
    }
}

impl Applied for Summoned {
    unsafe fn verify(&mut self, ctx: &Ctx, subject: &Subject) -> Check {
        if self.pending.is_empty() {
            return Check::Working;
        }
        if self.looked.elapsed() >= LOOK {
            self.looked = Instant::now();
            // SAFETY: hilo del juego y personaje de ahora.
            unsafe { self.collect(ctx.game, subject.pawn) };
        }
        if self.pending.is_empty() {
            Check::Working
        } else if self.since.elapsed() < ARRIVE {
            Check::Pending
        } else if self.zombies.is_empty() {
            Check::Failed("el juego no los ha creado")
        } else {
            tracing::warn!("{} no han llegado", self.pending.len());
            self.pending.clear();
            Check::Working
        }
    }

    unsafe fn again(&mut self, ctx: &Ctx, subject: &Subject) -> Result<(), String> {
        // SAFETY: lo garantiza quien llama.
        unsafe { self.ask(ctx, subject) }
    }

    unsafe fn revert(&mut self, game: &Game, world: Option<&World>) {
        // Los recién pedidos quizá ya estén y aún no se hayan reconocido.
        if let Some(world) = world
            && !self.pending.is_empty()
        {
            // SAFETY: hilo del juego y mundo recién leído.
            unsafe { self.collect(game, world.address) };
        }
        let mut removed = 0;
        let mut left = 0;
        for zombie in self.zombies.drain(..) {
            if !game.alive(zombie) {
                continue;
            }
            // Borrar uno a medio generar cerró el juego una vez. Se usa
            // `K2_DestroyActor` porque `AgentComponent.DespawnAgent`, la retirada
            // del propio juego, tarda de segundos a un minuto.
            // SAFETY: hilo del juego y el zombi sigue vivo como objeto.
            if self.summon.generated(game, zombie.object)
                && unsafe { game.call(zombie.object, &self.summon.destroy, &[]) }.is_some()
            {
                removed += 1;
            } else {
                left += 1;
            }
        }
        tracing::info!("zombis borrados: {removed}, sin tocar: {left}");
    }
}
