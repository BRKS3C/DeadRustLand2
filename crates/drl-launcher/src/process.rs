//! Buscar el proceso del juego y cargar una DLL dentro.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, WAIT_OBJECT_0};
use windows::Win32::System::Diagnostics::Debug::WriteProcessMemory;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW, PROCESSENTRY32W,
    Process32FirstW, Process32NextW, TH32CS_SNAPMODULE, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx, VirtualFreeEx,
};
use windows::Win32::System::Threading::{
    CreateRemoteThread, OpenProcess, PROCESS_CREATE_THREAD, PROCESS_QUERY_INFORMATION,
    PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
};
use windows::core::{BOOL, Owned, s, w};

/// Cadena UTF-16 terminada en cero de un array fijo de Windows.
fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// Identificador del primer proceso cuyo ejecutable se llame `name`.
pub fn find(name: &str) -> Option<u32> {
    // SAFETY: la instantánea se cierra al salir y `entry` declara su tamaño.
    unsafe {
        let snapshot = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(*snapshot, &mut entry);
        while next.is_ok() {
            if from_wide(&entry.szExeFile).eq_ignore_ascii_case(name) {
                return Some(entry.th32ProcessID);
            }
            next = Process32NextW(*snapshot, &mut entry);
        }
        None
    }
}

/// Indica si el proceso tiene cargada la DLL `name`.
pub fn has_module(pid: u32, name: &str) -> windows::core::Result<bool> {
    Ok(module_base(pid, name)?.is_some())
}

/// Dónde empieza el módulo `name` (una DLL o el propio ejecutable) del proceso.
pub fn module_base(pid: u32, name: &str) -> windows::core::Result<Option<usize>> {
    // SAFETY: igual que en `find`.
    unsafe {
        let snapshot = Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid)?);
        let mut entry = MODULEENTRY32W {
            dwSize: size_of::<MODULEENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Module32FirstW(*snapshot, &mut entry);
        while next.is_ok() {
            if from_wide(&entry.szModule).eq_ignore_ascii_case(name) {
                return Ok(Some(entry.modBaseAddr as usize));
            }
            next = Module32NextW(*snapshot, &mut entry);
        }
        Ok(None)
    }
}

/// Indica si el proceso ya muestra una ventana.
pub fn has_window(pid: u32) -> bool {
    main_window(pid).is_some()
}

/// La primera ventana visible del proceso.
pub fn main_window(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        found: Option<HWND>,
    }

    unsafe extern "system" fn visit(window: HWND, param: LPARAM) -> BOOL {
        // SAFETY: `param` apunta al `Search` que vive mientras dura `EnumWindows`.
        unsafe {
            let search = &mut *(param.0 as *mut Search);
            let mut owner = 0;
            GetWindowThreadProcessId(window, Some(&mut owner));
            if owner == search.pid && IsWindowVisible(window).as_bool() {
                search.found = Some(window);
                return false.into(); // deja de enumerar
            }
        }
        true.into()
    }

    let mut search = Search { pid, found: None };
    // Devuelve error cuando `visit` corta la enumeración; no importa.
    // SAFETY: el puntero a `search` es válido durante toda la llamada.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(&mut search as *mut Search as isize)) };
    search.found
}

/// Hace que el proceso cargue la DLL con `LoadLibraryW`.
pub fn inject(pid: u32, dll: &Path) -> Result<(), String> {
    let path: Vec<u16> = dll.as_os_str().encode_wide().chain([0]).collect();
    let bytes = size_of_val(path.as_slice());

    // SAFETY: la memoria remota se reserva con el tamaño que se escribe y solo se
    // libera cuando el hilo que la lee ha terminado.
    unsafe {
        let process = OpenProcess(
            PROCESS_CREATE_THREAD
                | PROCESS_QUERY_INFORMATION
                | PROCESS_VM_OPERATION
                | PROCESS_VM_READ
                | PROCESS_VM_WRITE,
            false,
            pid,
        )
        .map(|handle| Owned::new(handle))
        .map_err(|e| {
            format!("Windows no deja abrir el juego ({e}). Si el juego va como administrador, ejecuta el launcher igual.")
        })?;

        let load_library = GetModuleHandleW(w!("kernel32.dll"))
            .ok()
            .and_then(|kernel| GetProcAddress(kernel, s!("LoadLibraryW")))
            .ok_or("No se encontró LoadLibraryW.")?;

        let remote = VirtualAllocEx(
            *process,
            None,
            bytes,
            MEM_RESERVE | MEM_COMMIT,
            PAGE_READWRITE,
        );
        if remote.is_null() {
            return Err("No se pudo reservar memoria en el juego.".into());
        }

        let free = || {
            let _ = VirtualFreeEx(*process, remote, 0, MEM_RELEASE);
        };

        if let Err(e) = WriteProcessMemory(*process, remote, path.as_ptr().cast(), bytes, None) {
            free();
            return Err(format!("No se pudo escribir en el juego: {e}"));
        }

        // `LoadLibraryW` recibe un puntero y devuelve un valor: la misma forma
        // que la función de entrada de un hilo.
        let start = std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            unsafe extern "system" fn(*mut c_void) -> u32,
        >(load_library);

        let thread = match CreateRemoteThread(*process, None, 0, Some(start), Some(remote), 0, None)
        {
            Ok(handle) => Owned::new(handle),
            Err(e) => {
                free();
                return Err(format!("No se pudo crear el hilo en el juego: {e}"));
            }
        };

        if WaitForSingleObject(*thread, 30_000) != WAIT_OBJECT_0 {
            // El hilo aún puede leer la ruta, así que no se libera.
            return Err("El juego no respondió a tiempo al cargar la DLL.".into());
        }
        free();
    }
    Ok(())
}
