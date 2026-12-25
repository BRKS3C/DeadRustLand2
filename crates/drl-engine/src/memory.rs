//! Lectura de la memoria del juego. Toda lectura pasa por aquí: la copia la hace
//! Windows, así que una dirección mala da `None` en vez de cerrar el juego.

use std::ffi::c_void;

use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::Threading::GetCurrentProcess;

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
            GetCurrentProcess(),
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
