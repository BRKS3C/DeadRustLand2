# Progreso

**Última actualización:** 2026-12-25
**Fase actual:** 1. Carga y menú funcionando en el juego; la prueba de Slint está escrita y falta probarla en el juego.
**Bloqueo:** esperando la prueba del usuario en el juego.

## Hecho

- Investigación de di2save, del motor del juego y de las opciones en Rust.
- Documentos del proyecto, carpeta `prompts/` y `.gitignore`.
- Entorno comprobado: Rust 1.100.1 (`x86_64-pc-windows-msvc`), Build Tools 2022, git y gh.
- Anotados los requisitos nuevos (interfaz en Slint, mando, prompts en partes, graphify, estudio de di2save).
- Juego instalado y reconocido (datos en `MEMORY.md`).
- Workspace con `drl-protocol`, `drl-agent` (log y menú) y `drl-launcher` (abre el juego e inyecta). Compila en release sin avisos, también con `clippy`.
- **Comprobado en el juego (2026-12-25):** el launcher inyecta la DLL, el juego sigue respondiendo y el log dice "overlay DirectX 12 listo". Confirmado por el usuario: el menú se ve, se abre con `'`, el ratón funciona en él y la cámara no se mueve. El menú sigue al cargar otra zona, otra partida, cambiar de matazombis y en el menú principal. "Quitar el mod" funciona y la DLL sale del proceso. Se puede volver a cargar después de quitarlo (según el log).
- Grafo del código en `crates/graphify-out/`.
- Primera subida a GitHub (repositorio público `DeadRustLand2`, rama `main`).
- El menú guarda la posición de sus ventanas en `%LOCALAPPDATA%\DeadRustLand2\menu.ini` (**sin comprobar en el juego**).
- `drl-ui`: pantalla de prueba en Slint (botón, interruptor con animación continua, campo de texto) dibujada por software en su propio hilo. El menú la muestra en una ventana aparte, "Panel en Slint", con ratón y teclado, y mide fps y tiempos.
- **Comprobado fuera del juego** (ejemplo `preview` y test del hilo): se dibuja con fuentes del sistema, tildes e iconos; responden el botón, el interruptor y la escritura con `ñ` y `á`; el hilo se para.
- **Sin comprobar en el juego:** todo lo anterior de Slint, el rendimiento y que "Quitar el mod" siga funcionando con el hilo de la interfaz.

## Siguiente

1. Prueba en el juego y anotar el resultado: `prompts/01-fase-1/3-slint-en-el-juego.md`.
2. Cuando se quiera, `prompts/02-di2save/`.

## Estado de los mods

Todavía no hay ninguno implementado. Valores: ✅ funciona, ❌ no funciona, ❓ sin probar.

| Mod | Solo | Host → amigo | Cliente, host con mod | Cliente, host sin mod |
|---|---|---|---|---|
