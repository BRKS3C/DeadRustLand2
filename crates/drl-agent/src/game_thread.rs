//! Órdenes que se ejecutan en el hilo del juego. El motor solo admite que se le
//! llame desde él, así que se engancha `ProcessEvent`, que ese hilo ejecuta sin
//! parar, y la cola se vacía al entrar.

use std::ffi::c_void;
use std::mem;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use drl_engine::ProcessEventFn;
use hudhook::mh::{MH_DisableHook, MH_EnableHook, MH_STATUS, MhHook};
use hudhook::windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use hudhook::windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};
use hudhook::windows::core::{PCWSTR, w};
use tracing::{error, info, warn};

use crate::mods;

/// Margen tras desenganchar, para los hilos que entraban o salían justo entonces.
const GRACE: Duration = Duration::from_millis(200);

type Job = Box<dyn FnOnce() + Send>;

static QUEUE: Mutex<Vec<Job>> = Mutex::new(Vec::new());
static PENDING: AtomicBool = AtomicBool::new(false);
/// La función enganchada y el trozo que permite seguir llamando a la original.
static TARGET: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static GAME_THREAD: AtomicU32 = AtomicU32::new(0);
/// Llamadas que ahora mismo están dentro del gancho, de cualquier hilo.
static INSIDE: AtomicUsize = AtomicUsize::new(0);
/// Cuántas lleva anidadas el hilo del juego. Solo lo toca él.
static DEPTH: AtomicUsize = AtomicUsize::new(0);
/// Para comprobar que lo enganchado es lo que se cree.
static CALLS: AtomicUsize = AtomicUsize::new(0);
static GAME_CALLS: AtomicUsize = AtomicUsize::new(0);
static LAST_FUNCTION: AtomicUsize = AtomicUsize::new(0);
/// Cuándo se quitó el gancho.
static REMOVED: Mutex<Option<Instant>> = Mutex::new(None);

/// Lo que ha pasado por el gancho.
pub struct Traffic {
    pub calls: usize,
    pub game_calls: usize,
    /// El último segundo argumento, que debe ser una `UFunction`.
    pub last_function: usize,
}

/// Engancha `ProcessEvent`. Necesita MinHook en marcha, que arranca hudhook.
pub fn install(process_event: usize) -> Result<(), String> {
    let removed = lock(&REMOVED);
    if removed.is_some() {
        return Err("el gancho ya se había quitado".into());
    }
    if TARGET.load(Ordering::SeqCst) != 0 {
        return Ok(());
    }
    let thread = game_thread_id().ok_or("no encuentro la ventana del juego")?;
    GAME_THREAD.store(thread, Ordering::SeqCst);

    let target = process_event as *mut c_void;
    // SAFETY: `target` es el principio de `ProcessEvent` y `detour` tiene su misma
    // firma. El original queda guardado antes de activar el gancho.
    unsafe {
        let hook = MhHook::new(target, detour as *mut c_void)
            .map_err(|status| format!("no pude crear el gancho: {status:?}"))?;
        ORIGINAL.store(hook.trampoline() as usize, Ordering::SeqCst);
        match MH_EnableHook(target) {
            MH_STATUS::MH_OK => {}
            status => return Err(format!("no pude activar el gancho: {status:?}")),
        }
    }
    TARGET.store(process_event, Ordering::SeqCst);
    Ok(())
}

pub fn installed() -> bool {
    TARGET.load(Ordering::SeqCst) != 0
}

pub fn traffic() -> Traffic {
    Traffic {
        calls: CALLS.load(Ordering::Relaxed),
        game_calls: GAME_CALLS.load(Ordering::Relaxed),
        last_function: LAST_FUNCTION.load(Ordering::Relaxed),
    }
}

/// Deja una orden para que la ejecute el hilo del juego.
pub fn run(job: impl FnOnce() + Send + 'static) -> Result<(), String> {
    if !installed() || lock(&REMOVED).is_some() {
        return Err("el hilo del juego no está enganchado".into());
    }
    let mut queue = lock(&QUEUE);
    queue.push(Box::new(job));
    PENDING.store(true, Ordering::Release);
    Ok(())
}

/// Quita el gancho y dice si ya no queda ninguna llamada dentro. No espera: al
/// quitar el mod se llama en cada fotograma hasta que responda `true`, porque el
/// juego puede necesitar que avancen los fotogramas para acabar esas llamadas.
pub fn release() -> bool {
    let mut removed = lock(&REMOVED);
    let since = match *removed {
        Some(since) => since,
        None => {
            let target = TARGET.load(Ordering::SeqCst);
            if target != 0 {
                // SAFETY: es la función que se enganchó en `install`.
                match unsafe { MH_DisableHook(target as *mut c_void) } {
                    MH_STATUS::MH_OK | MH_STATUS::MH_ERROR_DISABLED => {
                        info!(
                            "gancho quitado; {} llamadas dentro",
                            INSIDE.load(Ordering::SeqCst)
                        );
                    }
                    // Salir con el gancho puesto cerraría el juego.
                    status => {
                        error!("no pude quitar el gancho: {status:?}");
                        return false;
                    }
                }
            }
            lock(&QUEUE).clear();
            PENDING.store(false, Ordering::Release);
            *removed.insert(Instant::now())
        }
    };
    INSIDE.load(Ordering::SeqCst) == 0 && (!installed() || since.elapsed() >= GRACE)
}

unsafe extern "system" fn detour(object: usize, function: usize, params: *mut c_void) {
    INSIDE.fetch_add(1, Ordering::SeqCst);
    CALLS.fetch_add(1, Ordering::Relaxed);
    LAST_FUNCTION.store(function, Ordering::Relaxed);
    // SAFETY: solo consulta.
    let in_game_thread = unsafe { GetCurrentThreadId() } == GAME_THREAD.load(Ordering::Relaxed);
    if in_game_thread {
        GAME_CALLS.fetch_add(1, Ordering::Relaxed);
        // Las órdenes se atienden solo en la llamada más exterior, no en mitad
        // de la lógica de otra función.
        if DEPTH.fetch_add(1, Ordering::Relaxed) == 0 {
            if PENDING.load(Ordering::Acquire) {
                drain();
            }
            mods::beat();
        }
    }
    // SAFETY: `ORIGINAL` es la función original, con esta misma firma.
    unsafe {
        let original = mem::transmute::<usize, ProcessEventFn>(ORIGINAL.load(Ordering::Relaxed));
        original(object, function, params);
    }
    if in_game_thread {
        DEPTH.fetch_sub(1, Ordering::Relaxed);
    }
    INSIDE.fetch_sub(1, Ordering::SeqCst);
}

fn drain() {
    let jobs = {
        let mut queue = lock(&QUEUE);
        PENDING.store(false, Ordering::Release);
        mem::take(&mut *queue)
    };
    for job in jobs {
        // Un pánico que saliera de aquí cerraría el juego.
        if panic::catch_unwind(AssertUnwindSafe(job)).is_err() {
            warn!("una orden ha fallado en el hilo del juego");
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// El hilo del juego es el que crea la ventana del motor y atiende sus mensajes.
fn game_thread_id() -> Option<u32> {
    // SAFETY: solo consultas; una ventana que desaparezca da error.
    unsafe {
        let mut previous = None;
        loop {
            let window = FindWindowExW(None, previous, w!("UnrealWindow"), PCWSTR::null()).ok()?;
            let mut process = 0;
            let thread = GetWindowThreadProcessId(window, Some(&mut process));
            if process == GetCurrentProcessId() {
                return Some(thread);
            }
            previous = Some(window);
        }
    }
}
