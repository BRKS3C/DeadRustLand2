# Pruebas rápidas, parte 1: arrancar sin intros

**Sirve para:** tener el juego listo para probar cuanto antes y sin el usuario.
**Borrar cuando:** una sola orden de `drl-remote` deje el juego en el menú principal saltándose las intros.

---

Lee "Probar en el juego sin el usuario" en `SKILLS.md`. El código está en `crates/drl-remote/` (`load` ya abre el juego por Steam si está cerrado).

1. Cronometra cada tramo desde `steam://rungameid/934700` hasta el menú principal: vídeos, pantalla de título (`INTRO CONTINUAR`, se pasa con `key:enter`) y avisos.
2. Quita las intros. Candidatos, **sin comprobar**: argumentos de arranque (`-nosplash`, `-NoStartupMovies`), opciones de `MoviePlayer` en `%LOCALAPPDATA%\DeadIsland\Saved\Config\WindowsNoEditor\Engine.ini`, pulsar teclas mientras duran. Si hay que cambiar un ajuste, que se pueda deshacer, y no borres archivos del juego.
3. Añade a `drl-remote` una acción que abra el juego, pase intros y título y acabe en el menú principal. Que espere mirando en qué pantalla está, no un tiempo fijo: con el mod cargado, el nombre del mundo lo dice (`EntryMap` es el menú principal; ver `MEMORY.md`).
4. Mira `state` por si Steam pide algo (`win:steam`).

Visto el 2026-12-25: tras el título puede salir "Caché de shaders" (sobre todo después de un cierre del juego; `key:enter` la omite, con riesgo de tirones).
