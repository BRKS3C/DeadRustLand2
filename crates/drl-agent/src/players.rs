//! Los jugadores de la partida y su vida, para el menú. Se leen en el hilo del
//! juego y quedan en una foto compartida.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use drl_features::{Game, Vitals};

/// Lo que se sabe de un jugador.
pub struct Player {
    /// El `PlayerID` de su `PlayerState`.
    pub id: i32,
    /// Si es el de este PC.
    pub local: bool,
    pub name: String,
    /// `None` si no tiene personaje, como en el menú principal.
    pub vitals: Option<Vitals>,
}

/// La última mirada a los jugadores.
#[derive(Default)]
pub enum Photo {
    /// Aún no se ha mirado.
    #[default]
    Pending,
    /// No se pudo, y por qué.
    Failed(String),
    Taken {
        players: Vec<Player>,
        /// Si este PC manda en la partida.
        host: bool,
        at: Instant,
    },
}

/// La foto compartida: la escriben el hilo del juego y el del motor y la lee el
/// menú.
#[derive(Default)]
pub struct Roster {
    /// Solo se refresca mientras alguien la mira.
    watched: AtomicBool,
    photo: Mutex<Photo>,
}

impl Roster {
    /// Dice si hay alguien mirando. Al dejar de mirar se tira la foto, para no
    /// enseñar una vieja la próxima vez.
    pub fn watch(&self, watched: bool) {
        if self.watched.swap(watched, Ordering::Relaxed) && !watched {
            *self.photo() = Photo::Pending;
        }
    }

    pub fn watched(&self) -> bool {
        self.watched.load(Ordering::Relaxed)
    }

    pub fn photo(&self) -> MutexGuard<'_, Photo> {
        self.photo.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn publish(&self, players: Vec<Player>, host: bool) {
        let at = Instant::now();
        *self.photo() = Photo::Taken { players, host, at };
    }

    /// Deja dicho por qué no se puede mirar. `true` si el motivo es nuevo.
    pub fn fail(&self, reason: &str) -> bool {
        let mut photo = self.photo();
        let new = !matches!(&*photo, Photo::Failed(old) if old == reason);
        *photo = Photo::Failed(reason.to_owned());
        new
    }
}

/// Los jugadores que hay ahora y si soy el host, o `None` si no se llega a la
/// lista.
///
/// # Safety
///
/// Solo en el hilo del juego.
pub unsafe fn read(game: &Game) -> Option<(Vec<Player>, bool)> {
    let world = game.world()?;
    let players = world.players.into_iter().map(|player| Player {
        id: player.id,
        local: player.local,
        name: player.name,
        // SAFETY: estamos en el hilo del juego y el personaje se acaba de
        // alcanzar desde el mundo.
        vitals: player.pawn.and_then(|pawn| unsafe { game.vitals(pawn) }),
    });
    Some((players.collect(), world.game_mode.is_some()))
}
