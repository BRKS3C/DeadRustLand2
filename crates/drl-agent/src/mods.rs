//! Los mods dentro del juego. Se preparan en el hilo del motor, viven en el del
//! juego, que les da un latido desde el gancho, y dejan una foto para el menú.

use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use drl_features::{Board, Mods};
use drl_protocol::Order;
use tracing::{error, warn};

use crate::game_thread;

/// Entre latido y latido: como mucho, uno por fotograma más o menos.
const BEAT: Duration = Duration::from_millis(10);
/// Lo que se espera al hilo del juego para deshacer los mods antes de salir.
const REVERT_WAIT: Duration = Duration::from_secs(3);

struct Running {
    mods: Mods,
    beat: Instant,
}

/// Solo lo toca el hilo del juego.
static MODS: Mutex<Option<Running>> = Mutex::new(None);
static BOARD: Mutex<Option<Board>> = Mutex::new(None);
/// Cuándo se pidió deshacerlo todo.
static CLOSING: Mutex<Option<Instant>> = Mutex::new(None);
static REVERTED: AtomicBool = AtomicBool::new(false);

/// Deja los mods listos. En el hilo del juego.
pub fn install(mut mods: Mods) {
    publish(&mut mods);
    *lock(&MODS) = Some(Running {
        mods,
        beat: Instant::now(),
    });
}

/// Atiende una orden. En el hilo del juego.
pub fn order(order: &Order) {
    if let Some(running) = &mut *lock(&MODS) {
        // SAFETY: las órdenes de `game_thread` se ejecutan en el hilo del juego.
        unsafe { running.mods.order(order) };
        publish(&mut running.mods);
    }
}

/// Un latido. Lo llama el gancho, desde el hilo del juego y fuera de cualquier
/// otra función suya.
pub fn beat() {
    let Ok(mut guard) = MODS.try_lock() else {
        return;
    };
    let Some(running) = guard.as_mut() else {
        return;
    };
    if running.beat.elapsed() < BEAT {
        return;
    }
    running.beat = Instant::now();
    let tick = panic::catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: estamos en el hilo del juego.
        unsafe { running.mods.tick() };
        publish(&mut running.mods);
    }));
    if tick.is_err() {
        error!("los mods han fallado: se desactivan");
        *guard = None;
    }
}

/// Lo que enseña el menú.
pub fn board() -> Option<Board> {
    lock(&BOARD).clone()
}

/// Deshace los mods en el hilo del juego, antes de quitar el gancho. No espera:
/// se llama en cada fotograma hasta que responda `true`.
pub fn shut_down() -> bool {
    if !game_thread::installed() {
        return true;
    }
    let mut closing = lock(&CLOSING);
    let since = match *closing {
        Some(since) => since,
        None => {
            let queued = game_thread::run(|| {
                if let Some(mut running) = lock(&MODS).take() {
                    // SAFETY: esta orden se ejecuta en el hilo del juego.
                    unsafe { running.mods.revert_all() };
                }
                REVERTED.store(true, Ordering::SeqCst);
            });
            // Sin cola no hay nada que esperar.
            if queued.is_err() {
                return true;
            }
            *closing.insert(Instant::now())
        }
    };
    if REVERTED.load(Ordering::SeqCst) {
        return true;
    }
    let late = since.elapsed() > REVERT_WAIT;
    if late {
        warn!("el hilo del juego no responde: salgo sin deshacer los mods");
    }
    late
}

fn publish(mods: &mut Mods) {
    if mods.take_changed() {
        *lock(&BOARD) = Some(mods.board());
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
