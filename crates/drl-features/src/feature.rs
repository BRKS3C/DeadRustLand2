//! Qué es un mod: una lista de métodos, del más limpio al más bruto. Cada método
//! aplica el efecto, comprueba si sirve y sabe deshacerlo.

use std::sync::Arc;

use drl_engine::Object;

use crate::game::{Game, Player, World};

/// A quién se puede aplicar un mod.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Anyone,
    /// Solo sobre otro jugador.
    Others,
}

pub struct Feature {
    /// El nombre con el que se piden las órdenes.
    pub id: &'static str,
    /// El nombre que se enseña.
    pub label: &'static str,
    pub reach: Reach,
    /// Se queda puesto y se vuelve a aplicar al cambiar de personaje. Si no, es
    /// algo que se hace una vez y se puede deshacer.
    pub lasting: bool,
    /// Cambia algo del jugador objetivo: sobre otro solo puede el host.
    pub changes_target: bool,
    /// Cambia la partida: solo puede el host, también sobre uno mismo.
    pub host_only: bool,
    /// Opciones entre las que hay que elegir (tipos de zombi). Sin ellas, el
    /// mod se enciende y se apaga sin más.
    pub choices: Arc<[String]>,
    /// En orden de preferencia.
    pub methods: Vec<Box<dyn Method>>,
}

/// Lo que ve un método al trabajar.
pub struct Ctx<'a> {
    pub game: &'a Game,
    pub world: &'a World,
}

/// Sobre quién se aplica, con su personaje de ahora.
pub struct Subject<'a> {
    pub player: &'a Player,
    pub pawn: Object,
    /// La opción elegida y cuántas veces, en los mods que las tienen.
    pub pick: Option<&'a Pick>,
}

/// Lo que se ha elegido.
#[derive(Debug, Clone)]
pub struct Pick {
    pub choice: String,
    pub count: u8,
}

/// Si el efecto de un método se está notando.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// Aún no se sabe.
    Pending,
    Working,
    /// No sirve, y por qué: se pasa al método siguiente.
    Failed(&'static str),
}

pub trait Method: Send {
    fn name(&self) -> &'static str;

    /// Aplica el efecto y devuelve lo necesario para mantenerlo y deshacerlo.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con un `ctx` recién leído.
    unsafe fn apply(&self, ctx: &Ctx, subject: &Subject) -> Result<Box<dyn Applied>, String>;
}

/// Un método puesto sobre un jugador.
pub trait Applied: Send {
    /// En cada latido, para lo que haya que repetir.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con un `ctx` recién leído.
    unsafe fn tick(&mut self, _: &Ctx, _: &Subject) {}

    /// Si sigue sirviendo. Se llama después de cada `tick`.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con un `ctx` recién leído.
    unsafe fn verify(&mut self, ctx: &Ctx, subject: &Subject) -> Check;

    /// Se ha vuelto a pedir con otra elección: se suma a lo ya hecho.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego, con un `ctx` recién leído.
    unsafe fn again(&mut self, _: &Ctx, _: &Subject) -> Result<(), String> {
        Ok(())
    }

    /// Deja el juego como estaba. Lo que ya no exista se deja estar; `world`
    /// falta si el juego está cargando.
    ///
    /// # Safety
    ///
    /// Solo en el hilo del juego.
    unsafe fn revert(&mut self, game: &Game, world: Option<&World>);
}

/// Un método que no se pudo preparar: sigue en la lista, para que los números no
/// cambien, y dice por qué no sirve.
struct Missing {
    name: &'static str,
    reason: String,
}

impl Method for Missing {
    fn name(&self) -> &'static str {
        self.name
    }

    unsafe fn apply(&self, _: &Ctx, _: &Subject) -> Result<Box<dyn Applied>, String> {
        Err(self.reason.clone())
    }
}

/// El método ya preparado, o uno que explica por qué no se pudo.
pub fn method(name: &'static str, built: Result<impl Method + 'static, String>) -> Box<dyn Method> {
    match built {
        Ok(method) => Box::new(method),
        Err(reason) => {
            tracing::warn!("método {name:?} no disponible: {reason}");
            Box::new(Missing { name, reason })
        }
    }
}
