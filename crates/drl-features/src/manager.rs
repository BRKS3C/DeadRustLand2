//! Los mods encendidos: atiende las órdenes, los mantiene en cada latido, pasa al
//! método siguiente si uno no sirve y lo deshace todo al quitar el mod. Todo
//! ocurre en el hilo del juego.

use std::sync::Arc;
use std::time::{Duration, Instant};

use drl_engine::{Object, Reflection};
use drl_protocol::{Action, Order, Target};
use tracing::{info, warn};

use crate::feature::{Applied, Check, Ctx, Feature, Pick, Reach, Subject};
use crate::game::{Game, Handle, Player, Resolver, World};

/// Cuánto se espera a un jugador que no está antes de apagarle el mod.
const ABSENT: Duration = Duration::from_secs(60);

/// Un mod, para enseñarlo.
#[derive(Clone)]
pub struct FeatureInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub reach: Reach,
    pub methods: Vec<&'static str>,
    pub choices: Arc<[String]>,
}

/// Un mod encendido sobre un jugador.
#[derive(Clone)]
pub struct ActiveInfo {
    pub id: &'static str,
    pub target: Target,
    /// El método en uso, contando desde 0.
    pub method: usize,
    pub forced: bool,
    pub state: String,
}

/// Lo que enseña el menú.
#[derive(Clone, Default)]
pub struct Board {
    pub features: Vec<FeatureInfo>,
    pub active: Vec<ActiveInfo>,
    /// El último mod que se apagó solo, y por qué.
    pub failures: Vec<(&'static str, Target, String)>,
}

struct Active {
    feature: usize,
    target: Target,
    forced: Option<usize>,
    method: usize,
    /// Cuántos métodos se han dado por malos con este personaje.
    tried: usize,
    /// El jugador, una vez visto, para no confundirlo con otro.
    who: Option<(Handle, String)>,
    /// El personaje sobre el que se trabaja.
    pawn: Option<Handle>,
    running: Option<Box<dyn Applied>>,
    /// Elecciones pedidas y aún sin atender.
    picks: Vec<Pick>,
    /// La última atendida, por si hay que repetirla con otro método.
    last_pick: Option<Pick>,
    /// El mapa en el que se hizo, para lo que se hace una vez.
    world: Option<Object>,
    /// Desde cuándo no está el jugador.
    absent: Option<Instant>,
    state: String,
}

/// Qué hacer con un mod encendido después de un latido.
enum Step {
    Keep,
    /// Apagarlo; con motivo si no lo pidió nadie.
    Drop(Option<String>),
}

pub struct Mods {
    game: Arc<Game>,
    features: Vec<Feature>,
    active: Vec<Active>,
    failures: Vec<(usize, Target, String)>,
    changed: bool,
}

impl Mods {
    /// Busca todo lo que necesitan. Tarda: fuera del hilo del juego.
    pub fn load(reflection: &Reflection) -> Result<Self, String> {
        let resolver = Resolver::new(reflection)?;
        Ok(Self {
            game: Arc::new(Game::prepare(&resolver)?),
            features: crate::registry(&resolver),
            active: Vec::new(),
            failures: Vec::new(),
            changed: true,
        })
    }

    pub fn game(&self) -> Arc<Game> {
        Arc::clone(&self.game)
    }

    /// Si hay algo nuevo que enseñar desde la última vez que se preguntó.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    pub fn board(&self) -> Board {
        Board {
            features: self
                .features
                .iter()
                .map(|feature| FeatureInfo {
                    id: feature.id,
                    label: feature.label,
                    reach: feature.reach,
                    methods: feature.methods.iter().map(|m| m.name()).collect(),
                    choices: Arc::clone(&feature.choices),
                })
                .collect(),
            active: self
                .active
                .iter()
                .map(|active| ActiveInfo {
                    id: self.features[active.feature].id,
                    target: active.target,
                    method: active.method,
                    forced: active.forced.is_some(),
                    state: active.state.clone(),
                })
                .collect(),
            failures: self
                .failures
                .iter()
                .map(|(feature, target, why)| (self.features[*feature].id, *target, why.clone()))
                .collect(),
        }
    }

    /// Atiende una orden.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego.
    pub unsafe fn order(&mut self, order: &Order) {
        let Some(feature) = self.features.iter().position(|f| f.id == order.feature) else {
            warn!("no hay ningún mod que se llame {}", order.feature);
            return;
        };
        let world = self.game.world();
        // Pedirlo sobre mi propio `PlayerID` es pedirlo sobre mí.
        let target = match order.target {
            Target::Player(id)
                if world
                    .as_ref()
                    .and_then(World::me)
                    .is_some_and(|me| me.id == id) =>
            {
                Target::Me
            }
            target => target,
        };
        if self.features[feature].reach == Reach::Others && target == Target::Me {
            warn!("{} es para otro jugador", order.feature);
            return;
        }
        let existing = self
            .active
            .iter()
            .position(|a| a.feature == feature && a.target == target);
        self.failures
            .retain(|(f, t, _)| (*f, *t) != (feature, target));
        self.changed = true;

        let has_choices = !self.features[feature].choices.is_empty();
        match (order.action.clone(), existing) {
            (Action::Pick { choice, count }, existing) => {
                let known = self.features[feature]
                    .choices
                    .iter()
                    .find(|known| known.eq_ignore_ascii_case(&choice));
                let Some(choice) = known.cloned() else {
                    warn!("{} no tiene la opción {choice}", order.feature);
                    return;
                };
                let index = existing.unwrap_or_else(|| {
                    self.add(feature, target, None);
                    self.active.len() - 1
                });
                self.active[index].picks.push(Pick { choice, count });
            }
            // Sin haber elegido nada no hay qué encender.
            (Action::On, None) | (Action::Toggle, None) if has_choices => {
                warn!("{} necesita pick=opción", order.feature);
            }
            (Action::On, None) | (Action::Toggle, None) => self.add(feature, target, None),
            (Action::On, Some(_)) => {}
            (Action::Off, None) => {}
            (Action::Off, Some(index)) | (Action::Toggle, Some(index)) => {
                // SAFETY: estamos en el hilo del juego.
                unsafe { self.revert(index, world.as_ref()) };
                let active = self.active.remove(index);
                info!("{}: apagado", self.describe(active.feature, active.target));
            }
            (Action::Force(method), existing) => {
                let count = self.features[feature].methods.len();
                if method.is_some_and(|method| method >= count) {
                    warn!("{} solo tiene {count} métodos", order.feature);
                    return;
                }
                match existing {
                    Some(index) => {
                        // SAFETY: estamos en el hilo del juego.
                        unsafe { self.revert(index, world.as_ref()) };
                        let active = &mut self.active[index];
                        active.forced = method;
                        active.method = method.unwrap_or(0);
                        active.tried = 0;
                    }
                    None => self.add(feature, target, method),
                }
            }
        }
        // SAFETY: estamos en el hilo del juego.
        unsafe { self.tick() };
    }

    /// Un latido: mantiene lo encendido.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego.
    pub unsafe fn tick(&mut self) {
        if self.active.is_empty() {
            return;
        }
        // Cargando no hay nada que tocar.
        let Some(world) = self.game.world() else {
            return;
        };
        let mut index = 0;
        while index < self.active.len() {
            // SAFETY: estamos en el hilo del juego y el mundo es de ahora.
            match unsafe { self.step(index, &world) } {
                Step::Keep => index += 1,
                Step::Drop(why) => {
                    let active = self.active.remove(index);
                    let name = self.describe(active.feature, active.target);
                    match why {
                        Some(why) => {
                            warn!("{name}: apagado, {why}");
                            self.failures.push((active.feature, active.target, why));
                        }
                        None => info!("{name}: apagado"),
                    }
                    self.changed = true;
                }
            }
        }
    }

    /// Deshace todo, para quitar el mod.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego.
    pub unsafe fn revert_all(&mut self) {
        let world = self.game.world();
        for index in 0..self.active.len() {
            // SAFETY: estamos en el hilo del juego.
            unsafe { self.revert(index, world.as_ref()) };
            let active = &self.active[index];
            info!("{}: deshecho", self.describe(active.feature, active.target));
        }
        self.active.clear();
        self.changed = true;
    }

    fn add(&mut self, feature: usize, target: Target, forced: Option<usize>) {
        self.active.push(Active {
            feature,
            target,
            forced,
            method: forced.unwrap_or(0),
            tried: 0,
            who: None,
            pawn: None,
            running: None,
            picks: Vec::new(),
            last_pick: None,
            world: None,
            absent: None,
            state: "pedido".into(),
        });
        info!("{}: encendido", self.describe(feature, target));
    }

    fn describe(&self, feature: usize, target: Target) -> String {
        let id = self.features[feature].id;
        match target {
            Target::Me => id.to_owned(),
            Target::Player(player) => format!("{id}@{player}"),
        }
    }

    /// # Safety
    ///
    /// Solo en el hilo del juego.
    unsafe fn revert(&mut self, index: usize, world: Option<&World>) {
        if let Some(mut running) = self.active[index].running.take() {
            // SAFETY: lo garantiza quien llama.
            unsafe { running.revert(&self.game, world) };
        }
    }

    fn set_state(&mut self, index: usize, state: String) {
        if self.active[index].state != state {
            let active = &self.active[index];
            let method = self.features[active.feature].methods[active.method].name();
            let name = self.describe(active.feature, active.target);
            info!("{name}: {state} (método: {method})");
            self.active[index].state = state;
            self.changed = true;
        }
    }

    /// El método puesto no sirve: al siguiente, o se apaga si no queda ninguno.
    fn give_up(&mut self, index: usize, reason: &str) -> Step {
        let feature = &self.features[self.active[index].feature];
        let count = feature.methods.len();
        let active = &self.active[index];
        warn!(
            "{}: {} no sirve: {reason}",
            self.describe(active.feature, active.target),
            feature.methods[active.method].name(),
        );
        if active.forced.is_some() {
            return Step::Drop(Some(reason.to_owned()));
        }
        let active = &mut self.active[index];
        active.tried += 1;
        if active.tried >= count {
            return Step::Drop(Some(format!("ningún método funciona ({reason})")));
        }
        active.method = (active.method + 1) % count;
        self.changed = true;
        Step::Keep
    }

    /// # Safety
    ///
    /// Solo en el hilo del juego, con el mundo recién leído.
    unsafe fn step(&mut self, index: usize, world: &World) -> Step {
        let game = Arc::clone(&self.game);
        let ctx = Ctx { game: &game, world };
        let lasting = self.features[self.active[index].feature].lasting;

        let active = &mut self.active[index];
        if !lasting && *active.world.get_or_insert(world.address) != world.address {
            // Las posiciones de otro mapa no valen: no hay nada que deshacer.
            return Step::Drop(None);
        }

        let Some(player) = find(&game, world, active) else {
            if !lasting {
                // Lo que se hizo sobre él (sus zombis) no se queda suelto.
                // SAFETY: estamos en el hilo del juego.
                unsafe { self.revert(index, Some(world)) };
                return Step::Drop(Some("no está en la partida".into()));
            }
            if active.absent.get_or_insert_with(Instant::now).elapsed() > ABSENT {
                // SAFETY: estamos en el hilo del juego.
                unsafe { self.revert(index, Some(world)) };
                return Step::Drop(Some("ha salido de la partida".into()));
            }
            self.set_state(index, "no está en la partida".into());
            return Step::Keep;
        };
        active.absent = None;
        let feature = &self.features[active.feature];
        // En Unreal manda el host: lo que se cambie aquí no llega a nadie.
        if world.game_mode.is_none()
            && (feature.host_only || (feature.changes_target && !player.local))
        {
            let why = if feature.host_only {
                "solo puede el host de la partida"
            } else {
                "sobre otro jugador solo puede el host"
            };
            // SAFETY: estamos en el hilo del juego.
            unsafe { self.revert(index, Some(world)) };
            return Step::Drop(Some(why.into()));
        }
        if active.target != Target::Me
            && let Some(state) = game.handle(player.state)
        {
            active.who = Some((state, player.name.clone()));
        }

        if lasting {
            let pawn = player.pawn.and_then(|pawn| game.handle(pawn));
            if pawn != active.pawn {
                // Otro personaje: lo de antes ya no vale y se empieza de nuevo.
                active.pawn = pawn;
                active.method = active.forced.unwrap_or(0);
                active.tried = 0;
                // SAFETY: estamos en el hilo del juego.
                unsafe { self.revert(index, Some(world)) };
            }
        }

        let Some(pawn) = player.pawn else {
            if !lasting && self.active[index].running.is_none() {
                return Step::Drop(Some("no tiene personaje".into()));
            }
            self.set_state(index, "esperando al personaje".into());
            return Step::Keep;
        };
        // Una elección por latido.
        let pick = self.active[index].picks.first().cloned();
        let subject = Subject {
            player,
            pawn,
            pick: pick.as_ref(),
        };

        if subject.pick.is_some()
            && let Some(running) = &mut self.active[index].running
        {
            // SAFETY: hilo del juego, mundo y personaje de ahora.
            let repeated = unsafe { running.again(&ctx, &subject) };
            self.active[index].picks.remove(0);
            if let Err(e) = repeated {
                warn!("no pude repetirlo: {e}");
                self.set_state(index, format!("no pude: {e}"));
            }
        }

        if self.active[index].running.is_none() {
            // Forzar un método antes de elegir nada no es pedir nada.
            let waiting = &self.active[index];
            if !self.features[waiting.feature].choices.is_empty() && pick.is_none() {
                self.set_state(index, "elige un tipo".into());
                return Step::Keep;
            }
            if game.health(pawn).is_none_or(|(health, _)| health <= 0.0) {
                if !lasting {
                    return Step::Drop(Some("está muerto".into()));
                }
                self.set_state(index, "esperando al personaje".into());
                return Step::Keep;
            }
            let active = &self.active[index];
            let method = &self.features[active.feature].methods[active.method];
            // SAFETY: hilo del juego, mundo y personaje de ahora.
            match unsafe { method.apply(&ctx, &subject) } {
                Ok(running) => {
                    info!(
                        "{}: aplicado con {} ({})",
                        self.describe(active.feature, active.target),
                        method.name(),
                        if world.game_mode.is_some() {
                            "soy el host"
                        } else {
                            "soy invitado"
                        },
                    );
                    let active = &mut self.active[index];
                    active.running = Some(running);
                    if pick.is_some() {
                        active.last_pick = Some(active.picks.remove(0));
                    }
                    self.changed = true;
                }
                Err(reason) => return self.give_up(index, &reason),
            }
        }

        let Some(running) = &mut self.active[index].running else {
            return Step::Keep;
        };
        // SAFETY: hilo del juego, mundo y personaje de ahora.
        let check = unsafe {
            running.tick(&ctx, &subject);
            running.verify(&ctx, &subject)
        };
        match check {
            Check::Pending => self.set_state(index, "comprobando".into()),
            Check::Working => self.set_state(index, "activo".into()),
            Check::Failed(reason) => {
                // Forzado se queda puesto, avisando.
                if self.active[index].forced.is_some() {
                    self.set_state(index, format!("falla: {reason}"));
                } else {
                    // SAFETY: estamos en el hilo del juego.
                    unsafe { self.revert(index, Some(world)) };
                    let active = &mut self.active[index];
                    if let Some(pick) = active.last_pick.take() {
                        active.picks.insert(0, pick);
                    }
                    return self.give_up(index, reason);
                }
            }
        }
        Step::Keep
    }
}

/// El jugador de un mod: el mismo de antes, aunque cambie de sitio en la lista o
/// se le cree otro `PlayerState` al cambiar de mapa.
fn find<'a>(game: &Game, world: &'a World, active: &Active) -> Option<&'a Player> {
    match (active.target, &active.who) {
        (Target::Player(_), Some((state, name))) => world
            .players
            .iter()
            .find(|p| game.handle(p.state) == Some(*state))
            .or_else(|| world.players.iter().find(|p| !p.local && p.name == *name)),
        (target, _) => world.find(target),
    }
}
