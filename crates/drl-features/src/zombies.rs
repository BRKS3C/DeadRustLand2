//! Invocar zombis junto a un jugador, de cualquier tipo que tenga el juego.
//! Apagarlo borra los invocados. Solo el host: los creados por un invitado no
//! existirían para nadie más.
//!
//! La lista sale de la tabla de nombres del motor, que tiene la ruta de todas
//! las clases aunque no estén cargadas, y la que haga falta se carga con las
//! funciones del propio juego.
//!
//! El zombi se crea en dos pasos y, en medio, se le pone lo que el juego pone a
//! los suyos antes de arrancarlos: el contexto de generación, con la definición
//! procedural de su familia. Sin ella sale en cruz, sin animación y con la
//! malla provisional. No valen `SpawnAIFromClass`, rellenarlo después de creado
//! ni pedirlo al sistema de apariciones (`RequestSpawn`), que no crea nada (se
//! probaron el 2026-12-25).

use std::sync::Arc;
use std::time::{Duration, Instant};

use drl_engine::{Function, Object, Value};

use crate::feature::{self, Applied, Check, Ctx, Feature, Method, Pick, Reach, Subject};
use crate::game::{Game, Handle, Resolver, World};

const NAME: &str = "crear y configurar";
/// A qué distancia del jugador aparecen, en centímetros.
const DISTANCE: f32 = 450.0;
/// Desde dónde, en grados desde donde mira.
const SIDES: [f32; 6] = [0.0, 35.0, -35.0, 90.0, -90.0, 180.0];
/// Cuánto después se mira que se hayan generado.
const SETTLE: Duration = Duration::from_secs(1);
/// Nivel si no hay ningún enemigo del que copiarlo.
const LEVEL: i32 = 1;
/// En el nombre de una clase de enemigo, lo que dice que no es un zombi.
const NOT_ZOMBIES: [&str; 4] = ["Projectile", "ActionParams", "DismemberedLimb", "EnemyTank"];

pub fn feature(resolver: &Resolver) -> Feature {
    let summon = Summon::new(resolver);
    let choices: Vec<String> = summon.as_ref().map_or_else(
        |_| Vec::new(),
        |summon| {
            let labels = summon.classes.iter().map(|(label, _)| label.clone());
            labels.collect()
        },
    );
    tracing::info!("tipos de zombi: {}", choices.len());
    Feature {
        id: "spawn",
        label: "Invocar zombis",
        reach: Reach::Anyone,
        lasting: false,
        changes_target: false,
        host_only: true,
        choices: choices.into(),
        methods: vec![feature::method(
            NAME,
            summon.map(|summon| Spawns(Arc::new(summon))),
        )],
    }
}

/// Lo del juego que hace falta para invocar.
struct Summon {
    /// Nombre corto y ruta de cada clase.
    classes: Vec<(String, String)>,
    system: Object,
    make_path: Function,
    to_reference: Function,
    load: Function,
    statics: Object,
    math: Object,
    make_transform: Function,
    begin: Function,
    finish: Function,
    all_actors: Function,
    control: Function,
    destroy: Function,
    /// Toda clase de zombi hereda de esta.
    zombie: Object,
    procedural: Procedural,
}

/// Dónde está la configuración procedural de un zombi.
struct Procedural {
    component: usize,
    definition: usize,
    instance: usize,
    valid: usize,
    seed: usize,
    context_definition: usize,
    rarity: usize,
    level: usize,
}

impl Procedural {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        const COMPONENT: &str = "DeadIsland.ProceduralComponent";
        const INFO: &str = "DeadIsland.PropertyInitializationInfo";
        const CONTEXT: &str = "DeadIsland.ProceduralGenerationContext";
        let info = resolver.offset(COMPONENT, "PropertyInitializationInfo")?;
        let context = info + resolver.offset(INFO, "GenerationContext")?;
        let field = |name| Ok::<_, String>(context + resolver.offset(CONTEXT, name)?);
        Ok(Self {
            component: resolver
                .offset("DeadIsland.DIAICharacter", "ProceduralPropertiesComponent")?,
            definition: resolver.offset(COMPONENT, "ProceduralPropertiesDefinition")?,
            instance: resolver.offset(COMPONENT, "ProceduralProperties")?,
            valid: info + resolver.offset(INFO, "bContextValidForGeneration")?,
            seed: field("Seed")?,
            context_definition: field("ProceduralPropertiesDefinition")?,
            rarity: field("RequiredRarity")?,
            level: field("RequiredLevel")?,
        })
    }

    /// El nivel con el que el juego generó a ese enemigo.
    fn level_of(&self, game: &Game, enemy: Object) -> Option<i32> {
        let component = game.child(enemy, self.component)?;
        game.child(component, self.context_definition)?;
        game.int(component, self.level).filter(|&level| level > 0)
    }

    /// Deja listo el contexto de un zombi que aún no ha arrancado.
    fn prepare(&self, game: &Game, pawn: Object, seed: i32, level: i32) -> Result<(), String> {
        let component = game
            .child(pawn, self.component)
            .ok_or("el zombi no tiene componente procedural")?;
        let definition = game
            .child(component, self.definition)
            .ok_or("el zombi no tiene definición procedural")?;
        let written = game.set_child(component, self.context_definition, definition)
            && game.set_int(component, self.seed, seed)
            && game.set_byte(component, self.rarity, 1)
            && game.set_int(component, self.level, level)
            && game.set_byte(component, self.valid, 1);
        written
            .then_some(())
            .ok_or_else(|| "no pude escribir el contexto".into())
    }

    /// Si ya se ha generado.
    fn done(&self, game: &Game, pawn: Object) -> bool {
        game.child(pawn, self.component)
            .and_then(|component| game.child(component, self.instance))
            .is_some()
    }
}

impl Summon {
    fn new(resolver: &Resolver) -> Result<Self, String> {
        const SYSTEM: &str = "Engine.KismetSystemLibrary";
        const STATICS: &str = "Engine.GameplayStatics";
        const MATH: &str = "Engine.KismetMathLibrary";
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
            math: resolver.default_object(MATH)?,
            make_transform: resolver.function(MATH, "MakeTransform")?,
            begin: resolver.function(STATICS, "BeginDeferredActorSpawnFromClass")?,
            finish: resolver.function(STATICS, "FinishSpawningActor")?,
            all_actors: resolver.function(STATICS, "GetAllActorsOfClass")?,
            control: resolver.function("Engine.Pawn", "SpawnDefaultController")?,
            destroy: resolver.function("Engine.Actor", "K2_DestroyActor")?,
            zombie: resolver.class("DeadIsland.DIAICharacter")?,
            procedural: Procedural::new(resolver)?,
        })
    }

    /// La clase de ese tipo, cargándola si hace falta.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego.
    unsafe fn class(&self, game: &Game, label: &str) -> Result<Object, String> {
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
            game.call(self.system, &self.load, &args)
                .and_then(|reply| reply.object("ReturnValue"))
                .ok_or_else(|| format!("el juego no puede cargar {label}"))
        }
    }

    /// El nivel de los enemigos que ya hay en el mapa.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con `near` vivo.
    unsafe fn level(&self, game: &Game, near: Object) -> i32 {
        let args = [
            ("WorldContextObject", Value::Object(Some(near))),
            ("ActorClass", Value::Object(Some(self.zombie))),
        ];
        // SAFETY: lo garantiza quien llama.
        unsafe { game.call(self.statics, &self.all_actors, &args) }
            .and_then(|reply| reply.raw("OutActors"))
            .map(|array| game.objects_in(&array))
            .unwrap_or_default()
            .into_iter()
            .find_map(|enemy| self.procedural.level_of(game, enemy))
            .unwrap_or(LEVEL)
    }

    /// Crea uno en ese sitio.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con `near` vivo y `class` cargada.
    unsafe fn spawn(
        &self,
        game: &Game,
        near: Object,
        class: Object,
        at: [f32; 3],
        yaw: f32,
        context: (i32, i32),
    ) -> Result<Handle, String> {
        let (seed, level) = context;
        // SAFETY: lo garantiza quien llama; el actor es el recién creado.
        unsafe {
            let parts = [
                ("Location", Value::Vector(at)),
                ("Rotation", Value::Vector([0.0, yaw, 0.0])),
                ("Scale", Value::Vector([1.0; 3])),
            ];
            let transform = game
                .call(self.math, &self.make_transform, &parts)
                .and_then(|reply| reply.raw("ReturnValue"))
                .ok_or("no pude preparar la posición")?;
            let args = [
                ("WorldContextObject", Value::Object(Some(near))),
                ("ActorClass", Value::Object(Some(class))),
                ("SpawnTransform", Value::Raw(&transform)),
                // Apartarlo si choca, y crearlo de todas formas.
                ("CollisionHandlingOverride", Value::Byte(2)),
            ];
            let actor = game
                .call(self.statics, &self.begin, &args)
                .and_then(|reply| reply.object("ReturnValue"))
                .ok_or("el juego no lo crea")?;
            let prepared = if game.is_a(actor, self.zombie) {
                self.procedural.prepare(game, actor, seed, level)
            } else {
                Err("no es un zombi".into())
            };
            let args = [
                ("Actor", Value::Object(Some(actor))),
                ("SpawnTransform", Value::Raw(&transform)),
            ];
            // Empezado, hay que terminarlo aunque no sirva.
            game.call(self.statics, &self.finish, &args)
                .ok_or("no pude terminar de crearlo")?;
            if let Err(e) = prepared {
                game.call(actor, &self.destroy, &[]);
                return Err(e);
            }
            game.call(actor, &self.control, &[]);
            game.handle(actor)
                .ok_or_else(|| "no pude leer el zombi".into())
        }
    }

    /// Crea los elegidos alrededor del jugador.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con un `ctx` recién leído.
    unsafe fn summon(
        &self,
        ctx: &Ctx,
        subject: &Subject,
        pick: &Pick,
    ) -> Result<Vec<Handle>, String> {
        let game = ctx.game;
        let near = subject.pawn;
        // SAFETY: hilo del juego y personaje recién alcanzado.
        let (class, anchor, facing, level) = unsafe {
            (
                self.class(game, &pick.choice)?,
                game.location(near).ok_or("no sé dónde está")?,
                game.rotation(near).ok_or("no sé hacia dónde mira")?,
                self.level(game, near),
            )
        };
        // Cada uno con su aspecto: la semilla sale del reloj.
        let start = seed();
        let mut made = Vec::new();
        for number in 0..usize::from(pick.count) {
            let angle = facing[1] + SIDES[number % SIDES.len()];
            let reach = DISTANCE + 100.0 * (number / SIDES.len()) as f32;
            let (sin, cos) = angle.to_radians().sin_cos();
            let [x, y, z] = anchor;
            let at = [x + reach * cos, y + reach * sin, z + 20.0];
            let context = (start.wrapping_add(number as i32 * 7919) & 0x7FFF, level);
            // Mirando hacia el jugador.
            // SAFETY: hilo del juego, clase cargada y personaje vivo.
            made.push(unsafe { self.spawn(game, near, class, at, angle + 180.0, context) }?);
        }
        tracing::info!("{} de {} creados, nivel {level}", made.len(), pick.choice);
        Ok(made)
    }
}

fn seed() -> i32 {
    let since = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
    since.subsec_nanos() as i32 / 1000
}

struct Spawns(Arc<Summon>);

impl Method for Spawns {
    fn name(&self) -> &'static str {
        NAME
    }

    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String> {
        let pick = subject.pick.ok_or("no se ha elegido ningún tipo")?;
        // SAFETY: lo garantiza quien llama.
        let zombies = unsafe { self.0.summon(ctx, subject, pick) }?;
        Ok(Box::new(Summoned {
            summon: Arc::clone(&self.0),
            zombies,
            since: Instant::now(),
            seen: false,
        }))
    }
}

struct Summoned {
    summon: Arc<Summon>,
    zombies: Vec<Handle>,
    since: Instant,
    /// Si llegaron a generarse: después pueden matarlos, y no es un fallo.
    seen: bool,
}

impl Applied for Summoned {
    unsafe fn verify(&mut self, ctx: &Ctx, _: &Subject) -> Check {
        if self.seen {
            return Check::Working;
        }
        if self.since.elapsed() < SETTLE {
            return Check::Pending;
        }
        let procedural = &self.summon.procedural;
        let generated = self
            .zombies
            .iter()
            .any(|&z| ctx.game.alive(z) && procedural.done(ctx.game, z.object));
        if generated {
            self.seen = true;
            Check::Working
        } else {
            Check::Failed("se han quedado sin generar")
        }
    }

    unsafe fn again(&mut self, ctx: &Ctx, subject: &Subject) -> Result<(), String> {
        let pick = subject.pick.ok_or("no se ha elegido ningún tipo")?;
        // SAFETY: lo garantiza quien llama.
        let more = unsafe { self.summon.summon(ctx, subject, pick) }?;
        self.zombies.extend(more);
        Ok(())
    }

    unsafe fn revert(&mut self, game: &Game, _: Option<&World>) {
        let mut removed = 0;
        for zombie in self.zombies.drain(..) {
            if game.alive(zombie) {
                // SAFETY: hilo del juego y el zombi sigue vivo como objeto.
                if unsafe { game.call(zombie.object, &self.summon.destroy, &[]) }.is_some() {
                    removed += 1;
                }
            }
        }
        tracing::info!("zombis borrados: {removed}");
    }
}
