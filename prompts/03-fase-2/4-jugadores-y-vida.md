# Fase 2, parte 4: jugadores y vida en el menú

**Sirve para:** cerrar la fase 2.
**Borrar cuando:** el menú muestre los jugadores con su vida real.

---

Ya hay `ProcessEvent`, cola del hilo del juego (`game_thread.rs`) y la lectura de la vida (`players.rs`, orden `drl-remote cmd:health`), que hoy solo la anota en el log. Datos en "Llamadas al juego" y "Jugadores y vida" de `MEMORY.md`.

1. Muestra en el menú la lista de jugadores y la vida de cada uno, refrescada sola: que `players.rs` deje una foto compartida en vez de escribir en el log, y que nada se anote en cada refresco.
2. Comprueba con `drl-remote` que el número cambia a la vez que la vida del juego (la barra no se ve con la vida llena: hace falta recibir daño). Con varios jugadores solo puede probarlo el usuario.
3. Anota el resultado y, al cerrar la fase, sigue "Al terminar una fase" de `CLAUDE.md`.
