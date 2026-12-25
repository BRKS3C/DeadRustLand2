//! Lectura de la memoria del juego. Toda lectura pasa por aquí: la copia la hace
//! Windows, así que una dirección mala da `None` en vez de cerrar el juego.
//!
//! El mod lee su propio proceso. Una herramienta de fuera puede leer el del
//! juego con `attach`, sin cargar nada dentro.

use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcess, PROCESS_VM_READ};

/// El proceso que se lee. Nulo: el propio.
static TARGET: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// A partir de ahora se lee el proceso `pid`, y solo se puede leer: las llamadas
/// al juego necesitan estar dentro de él.
pub fn attach(pid: u32) -> Result<(), String> {
    // SAFETY: solo pide permiso de lectura.
    let process = unsafe { OpenProcess(PROCESS_VM_READ, false, pid) }
        .map_err(|e| format!("no pude abrir el proceso: {e}"))?;
    let previous = TARGET.swap(process.0, Ordering::Relaxed);
    if !previous.is_null() {
        // SAFETY: lo abrió esta función y ya no se usa.
        let _ = unsafe { CloseHandle(HANDLE(previous)) };
    }
    Ok(())
}

fn target() -> HANDLE {
    let process = TARGET.load(Ordering::Relaxed);
    if process.is_null() {
        // SAFETY: devuelve un identificador fijo del propio proceso.
        unsafe { GetCurrentProcess() }
    } else {
        HANDLE(process)
    }
}

/// Si la dirección puede ser un puntero de un programa de 64 bits.
pub fn plausible(address: usize) -> bool {
    (0x1_0000..0x7FFF_FFFF_0000).contains(&address)
}

/// Llena `buffer` desde `address`. `false` si algún byte no se puede leer.
pub fn read_into(address: usize, buffer: &mut [u8]) -> bool {
    if !plausible(address) {
        return false;
    }
    let mut copied = 0;
    // SAFETY: Windows comprueba el origen; el destino es `buffer` entero.
    let read = unsafe {
        ReadProcessMemory(
            target(),
            address as *const c_void,
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            Some(&mut copied),
        )
    };
    read.is_ok() && copied == buffer.len()
}

pub fn read<const N: usize>(address: usize) -> Option<[u8; N]> {
    let mut bytes = [0; N];
    read_into(address, &mut bytes).then_some(bytes)
}

/// Un puntero guardado en `address`, si apunta a algún sitio razonable.
pub fn pointer(address: usize) -> Option<usize> {
    let value = usize::from_le_bytes(read(address)?);
    plausible(value).then_some(value)
}

pub fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

pub fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from(u16_at(bytes, offset)) | u32::from(u16_at(bytes, offset + 2)) << 16
}

pub fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from(u32_at(bytes, offset)) | u64::from(u32_at(bytes, offset + 4)) << 32
}
