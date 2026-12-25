# Progreso

**Última actualización:** 2026-12-25
**Fase actual:** 3. Mods básicos e interfaz. Hechos: godmode, teletransporte, invocar zombis, stamina infinita, armas irrompibles, sin recarga y munición infinita. Faltan las pruebas sobre otros jugadores y godmode y teletransporte siendo invitado.
**Bloqueo:** ninguno.

## Hecho

- Investigación de di2save, del motor del juego y de las opciones en Rust.
- Documentos del proyecto, carpeta `prompts/` y `.gitignore`.
- Entorno comprobado: Rust 1.100.1 (`x86_64-pc-windows-msvc`), Build Tools 2022, git y gh.
- Anotados los requisitos nuevos (interfaz en Slint, mando, prompts en partes, graphify, estudio de di2save).
- Juego instalado y reconocido (datos en `MEMORY.md`).
- Workspace con `drl-protocol`, `drl-agent` (log y menú) y `drl-launcher` (abre el juego e inyecta). Compila en release sin avisos, también con `clippy`.
- **Comprobado en el juego (2026-12-25):** el launcher inyecta la DLL, el juego sigue respondiendo y el log dice "overlay DirectX 12 listo". Confirmado por el usuario: el menú se ve, se abre con `'`, el ratón funciona en él y la cámara no se mueve. El menú sigue al cargar otra zona, otra partida, cambiar de matazombis y en el menú principal. "Quitar el mod" funciona y la DLL sale del proceso. Se puede volver a cargar después de quitarlo (según el log).
- Grafo del código en `crates/graphify-out/`.
- Subida a GitHub (repositorio `DeadRustLand2`, rama `main`; **privado** desde el 2026-12-25 a petición del usuario).
- El menú guarda la posición de sus ventanas en `%LOCALAPPDATA%\DeadRustLand2\menu.ini`.
- `drl-ui`: pantalla de prueba en Slint (botón, interruptor con animación continua, campo de texto) dibujada por software en su propio hilo, en una ventana aparte del menú, "Panel en Slint".
- `drl-remote`: maneja el juego desde la terminal (capturas, teclas, ratón, cargar y quitar el mod) para probar sin el usuario delante. El mod acepta órdenes por un archivo de control.
- La pantalla de prueba y las medidas (`stats.rs`) se borran cuando el menú de verdad las sustituya (fase 3).
- **Comprobado en el juego (2026-12-25):**
  - Slint se ve y responde: botón, interruptor y texto con `ñ` y `á`. Medidas en `MEMORY.md`.
  - Una sola flecha, y los clics caen donde apunta: en el menú principal, en partida y en pausa.
  - Las ventanas salen donde se dejaron al volver a cargar el mod.
  - Quitar el mod (también por el archivo de control) y recargar una DLL nueva con el juego abierto.
- `drl-engine`: localiza `FNamePool` y `GUObjectArray` por la forma de sus datos y lee nombres, clases y contenedores de los objetos, validando cada puntero.
- El mod anota lo que hay en el motor al cargarse y cuando se le pide (botón del menú o `drl-remote cmd:inspect`), desde un hilo propio.
- **Comprobado en el juego (2026-12-25):** en partida y en el menú principal todos los objetos tienen nombre legible, y salen el mundo y el `PlayerController` que tocan. El botón del menú funciona, y quitar y volver a cargar el mod también. Cifras en `MEMORY.md`.
- `drl-engine` recorre la reflexión (clases, propiedades, funciones) y el mod la vuelca a `dumps/` con la orden `dump`.
- **Comprobado en el juego (2026-12-25):** en el menú principal y en partida el volcado sale entero, lista la clase del personaje con sus propiedades y la vida (2808 de 2808). El botón del menú funciona, y quitar el mod con un volcado en marcha y volver a cargarlo también.
- `ProcessEvent` localizado y enganchado; las órdenes se ejecutan en el hilo del juego (`game_thread.rs`) y el mod llama funciones (`call.rs`).
- Arreglado un cierre del juego que venía de la fase 1: 1 de cada 16 cargas fallaba y lo tiraba. Ahora la DLL tiene su propio `DllMain`.
- `drl-remote` ve y maneja las ventanas de Steam (`win:steam`), para aceptar sus avisos sin el usuario. **Sin probar** con un aviso real.
- **Comprobado en el juego (2026-12-25):**
  - `GetHealthFrac` e `IsDead` responden `1.0` y `false` con 2808 de 2808, en partida y en pausa. En el menú principal no hay personaje y lo dice.
  - 80 cargas y descargas seguidas sin fallos (pantalla de título); además 5 en el menú principal, 10 en partida y 1 en pausa.
  - Quitar el mod desde su botón, con el panel de Slint abierto.
- El menú enseña cada jugador con su vida y la refresca solo cada 250 ms mientras está abierto (`players.rs` deja una foto compartida; no se anota nada en cada refresco). Sustituye a la orden `health` y a su botón.
- `drl-remote` mantiene teclas pulsadas (`hold:shift+w,2000`).
- **Comprobado en el juego (2026-12-25), en solitario:**
  - La vida del menú es la del HUD mientras los zombis atacan (72 de 2808 en los dos) y al morir (0, "muerto"). Al reaparecer vuelve a 2808.
  - En el menú principal y mientras carga la partida sale "sin personaje"; al entrar vuelve la vida.
  - 12 vueltas de cargar, abrir el menú y quitar el mod sin fallos.
- `drl-remote start` abre el juego y lo deja en el menú principal, y `drl-remote screen` dice en qué pantalla está. `drl-engine` puede leer el juego desde fuera.
- **Comprobado en el juego (2026-12-25):** cuatro arranques desde cerrado, de 13,7 a 14,3 s (antes, más de minuto y medio); con el juego ya en el menú, 1,5 s; en partida se niega sin pulsar nada; `start load` deja el mod cargado y enganchado.
- En el PC de pruebas se marcó en el registro el instalador de Epic como hecho (ver "Arranque" en `MEMORY.md`).
- `drl-remote play`, `home` y `quit`: entrar en partida (siempre "Individual"), volver al menú principal y cerrar el juego, solo con teclado y comprobando la pantalla. `play` pulsa la `F` de "Entrar en la partida" en cuanto se puede.
- **Comprobado en el juego (2026-12-25):** `play` desde el menú en 9-11 s, también con el tipo en "Pública" y el menú en otra opción; `home` desde la partida y desde la pantalla de muerte; `quit` con y sin el mod, sin errores; `start play` de cerrado a dentro en unos 30 s. El menú del mod sigue enseñando nombre y vida.
- `drl-features`: `Feature`, `Method`, registro y los mods encendidos (latido en el hilo del juego, paso al método siguiente, método forzado, deshacer al quitar el mod). Órdenes `mod[@jugador]:acción` por el menú y por `drl-remote cmd:`. Llamadas al juego con parámetros y escritura de propiedades.
- Godmode (daño a cero, `bCanBeDamaged`, rellenar la vida) y teletransporte ("traer" e "ir junto a él").
- `drl-remote` entra en salas públicas (`play:public`, `join`), lee jugadores y enemigos desde fuera (`players`, `enemies`), va hasta un zombi (`approach`) y busca nombres del motor (`names:`).
- **Comprobado en el juego (2026-12-25), host en mi sala pública, sin nadie más:**
  - Godmode con "daño a cero": la vida no baja con varios zombis y fuego encima. Al apagarlo vuelve a bajar. Se vuelve a aplicar al cargar otra vez la partida y al reaparecer. Al quitar el mod con él puesto, el daño vuelve a x1.
  - `bCanBeDamaged` también aguanta más de 30 s con un zombi encima.
- **Comprobado (2026-12-25), invitado en salas de otros:** "ir junto a él" no funciona (el host me devuelve y el mod lo detecta y se apaga). "Traer" y godmode sobre otro solo se ven en mi pantalla.
- **Invocar zombis funciona.** Se piden al sistema de apariciones del juego, con dos métodos (ver "Zombis" en `MEMORY.md`). `drl-remote enemies` ya no cuenta los zombis destruidos.
- **Comprobado en el juego (2026-12-25), host:** en solitario y en mi sala pública sin nadie más:
  - Los dos métodos crean zombis generados en unos 250 ms; atacan (agarran, con godmode la vida no baja).
  - 1, 2, 3 y 4 a la vez; un tipo sin cargar de `Expansion02` (`Whipper_Generic`).
  - `off` y quitar el mod los borran al momento, también a 0,1 s de pedirlos. 30 borrados seguidos sin cierres.
- **Comprobado (2026-12-25), invitado en la sala de un amigo:**
  - Godmode sobre mí **no funciona** con ningún método: con "daño a cero" y `bCanBeDamaged` la vida baja, y "rellenar la vida" no deja fijarla. El mod lo detecta y se apaga solo.
  - "Ir junto a él" tampoco: `ServerRequestGoto` no me mueve, ni con `bNoCheck`. Se quitó ese método.
  - Arreglado un falso "funciona" del teletransporte cuando ya se salía a menos de 3 m del destino.
- **Mods de combate**, con métodos propios para cuando se es invitado (ver "Combate" en `MEMORY.md`). `drl-remote show:Clase` mira cualquier objeto en vivo y `monitor`/`report` mide la stamina.
- **Comprobado en el juego (2026-12-25), en solitario:**
  - Stamina: con los tres métodos, dos patadas no la bajan de 105 (sin mod, 65).
  - Armas irrompibles: con los tres métodos, el bastón no se gasta al golpear (sin mod sí). Al apagar "irrompible del juego" vuelve a gastarse.
  - Sin recarga (revólver): con los dos métodos el cargador no se vacía; al apagar, 4 pasa a 3.
  - Munición infinita: con los dos métodos, disparar y recargar no baja la reserva (sin mod, 27 pasa a 26).
  - Quitar el mod con los cuatro puestos deja el juego como estaba.
  - El menú del mod enseña los mods nuevos; la casilla, la lista de método y el estado responden.
- **Comprobado en el juego (2026-12-25), invitado en una sala rápida, solo sobre mí:**
  - Stamina: seis patadas sin mod la dejan en 26; con "devolvérsela al host" nunca pasa de gastar una (65) y vuelve al momento. "Modo furia" no sirve como invitado.
  - Armas irrompibles: "reparar en el host" devuelve el bastón gastado a su máximo. "Irrompible del juego" no sirve como invitado.
  - Sin recarga: "balas sin coste" no gasta; con "rellenar el cargador" ocho disparos con un cargador de 6 no obligan a recargar (el HUD marca una bala menos).
  - Munición infinita: con los dos métodos, disparar y recargar deja la reserva igual (sin mod, 30 pasa a 29).
  - En automático, cada mod va directo al método que sirve como invitado.
- **Sin comprobar:**
  - Stamina, durabilidad y munición sobre otro jugador (como host, o como invitado, que aún no tiene método).
  - Armas irrompibles "sin desgaste" siendo invitado.
  - Invocar zombis sobre otro jugador (`spawn@ID`), y lo que ve un invitado de los zombis invocados.
  - El rechazo "sobre otro jugador solo puede el host" como invitado (se añadió después de la prueba).
  - Godmode y teletransporte sobre otro siendo host (hace falta que un amigo entre en mi sala).
  - El método "rellenar la vida" y `drl-remote slayer:N`.

## Siguiente

1. `prompts/03-fase3/2b-invitado.md`: godmode y teletransporte siendo invitado.
2. `prompts/03-fase3/3-mods-movimiento.md` y siguientes.
3. `prompts/03-fase3/1b-pruebas-con-otros.md`, cuando haya alguien en mi sala.
4. Cuando se quiera, `prompts/02-di2save/`.

## Estado de los mods

Valores: ✅ funciona, ❌ no funciona, ❓ sin probar.

| Mod | Solo | Host → amigo | Cliente, host con mod | Cliente, host sin mod |
|---|---|---|---|---|
| Godmode | ✅ | ❓ | ❓ | ❌ |
| Traer junto a mí | no aplica | ❓ | ❓ | ❌ |
| Ir junto a él | no aplica | ❓ | ❓ | ❌ |
| Invocar zombis (solo host) | ✅ | ❓ | ❓ | ❌ |
| Stamina infinita | ✅ | ❓ | ❓ | ✅ sobre mí |
| Armas irrompibles | ✅ | ❓ | ❓ | ✅ sobre mí |
| Sin recarga | ✅ | ❓ | ❓ | ✅ sobre mí |
| Munición infinita | ✅ | ❓ | ❓ | ✅ sobre mí |
