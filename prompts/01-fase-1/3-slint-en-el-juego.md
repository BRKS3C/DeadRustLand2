# Fase 1, parte 3: prueba de Slint dentro del juego

**Sirve para:** saber si el menú del juego puede hacerse en Slint.
**Borrar cuando:** la respuesta esté en `MEMORY.md`.

---

Requiere el mod cargando en el juego (ver `PROGRESS.md`). Lee la sección "Interfaz" de `PLANS.md`. Consulta la documentación actual de Slint (plataforma propia y renderizador por software) y de hudhook (texturas) antes de escribir código.

0. Primero, haz que el menú actual recuerde dónde lo dejó el usuario: `menu.rs` tiene desactivado el ini de imgui para no escribir en la carpeta del juego; guárdalo en `drl_protocol::data_dir()`. Comprueba que aguanta "Quitar el mod" y volver a cargar.
1. Crea `drl-ui` con una pantalla mínima en Slint: un botón y un interruptor.
2. Dibújala por software en una textura y muéstrala con hudhook. Reenvía ratón y teclado.
3. Mide en el juego: se ve, responde y no baja los FPS de forma notable.
4. Anota el resultado en `MEMORY.md` (y en `PLANS.md` si hay que quedarse con imgui).
