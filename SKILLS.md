# Recetas del proyecto

Pasos para las tareas que se repiten. Las que dependen de código aún no escrito se concretan al llegar a su fase.

## Compilar y cargar el mod

1. `cargo build --release`.
2. Copia `drl-launcher.exe` y `drl_agent.dll` de `target\release` a la raíz del proyecto (van siempre juntos).
3. El usuario abre `drl-launcher.exe` desde ahí: abre el juego si hace falta y carga la DLL.
4. En el juego, la tecla `'` abre el menú.
5. Antes de copiar una versión nueva, "Quitar el mod": con la DLL cargada no se puede sobrescribir.
6. Log: `%LOCALAPPDATA%\DeadRustLand2\drl-agent.log`.

## Añadir un mod

1. Averigua qué clase, propiedad o función del juego lo controla (ver "Explorar el juego").
2. Crea `crates/drl-features/src/<mod>.rs` con una función que devuelva un `Feature`: `lasting` (se vuelve a aplicar al cambiar de personaje), `changes_target` y `host_only` (como invitado se rechaza) y `choices` (opciones entre las que elegir).
3. Escribe al menos dos métodos, del más limpio al más bruto: función del propio juego → propiedad por reflexión → hook → reescribir en cada latido.
4. `Method::apply` devuelve un `Applied` con `tick`, `verify` (mira el efecto, no la orden) y `revert`. Ver `godmode.rs`.
5. Añade su línea en `registry` (`lib.rs`). El menú y las órdenes lo recogen solos.
6. Órdenes: `drl-remote cmd:mod[@PlayerID]:on|off|toggle|auto|method=N|pick=opción[,veces]`.
7. Pruébalo (ver "Probar en salas públicas") y anótalo en `PROGRESS.md`.

## Llamar una función del juego

1. Fuera del hilo del juego, `Resolver`: `class`, `function`, `offset`, `bit`, `default_object` (para las funciones estáticas). Las clases y estructuras van como `Paquete.Nombre` (`Engine.Actor`).
2. En el hilo del juego, `game.call(objeto, &función, &[("Parámetro", Value::...)])`; devuelve un `Reply` con `bool`, `float`, `vector`, `object` y `raw` (para dárselo a otra función). Los parámetros que no se den van a cero. Las interfaces y los delegados se dan con `Value::Raw` (`game.delegate` arma uno).

## Si el juego se cierra solo

Un "Fatal error" del propio juego no sale en el Visor de eventos: su informe queda en `%LOCALAPPDATA%\DeadIsland\Saved\Crashes`.

1. El Visor de eventos (registro "Aplicación", evento 1000) dice el módulo y el desplazamiento. `drl_agent.dll_unloaded` significa que algo ejecutó código del mod ya descargado.
2. El volcado queda en `%LOCALAPPDATA%\CrashDumps` y los símbolos en `target\release\drl_agent.pdb` (la misma compilación).
3. Si es intermitente, repite `drl-remote load wait:400 unload wait:300` en bucle hasta que caiga.

## Probar en el juego sin el usuario

`drl-remote.exe` (raíz del proyecto, junto a `drl-launcher.exe`) ejecuta las acciones en orden:

```
drl-remote start play load       # de cerrado a dentro de la partida, con el mod
drl-remote start load            # abre el juego, llega al menú principal y carga el mod
drl-remote play                  # desde el menú principal, entrar en mi partida ("Individual")
drl-remote play:public           # abriendo una sala pública (soy host)
drl-remote join                  # "Partida rápida": entrar en la sala de otro (soy invitado)
drl-remote slayer:2              # cambiar de matazombis (sin comprobar)
drl-remote players               # ID, vida, daño que recibe y posición de cada jugador
drl-remote enemies               # enemigos vivos más cercanos
drl-remote approach              # ir hasta el zombi más cercano (se atasca con paredes)
drl-remote names:Walker          # nombres del motor que lo contienen
drl-remote show:PaperDollSlot    # valores de ahora de cada objeto de esa clase (o hija)
drl-remote monitor key:v wait:800 report   # stamina mínima (y la del host) mientras tanto
drl-remote home                  # volver al menú principal
drl-remote quit                  # cerrar el juego (pasa por el menú y quita el mod)
drl-remote state
drl-remote screen                # mundo, menús y avisos (no hace falta el mod)
drl-remote load wait:1500 key:menu wait:2500 shot:captura.png
drl-remote unload          # antes de copiar una drl_agent.dll nueva
drl-remote cmd:inspect     # anota en el log lo que hay en el motor
drl-remote win:steam shot:aviso.png    # ver un aviso de Steam
```

Acciones: `start`, `play`, `home`, `quit`, `screen`, `state`, `win:steam`, `win:game`, `load`, `unload`, `cmd:orden` (las de `Command::from_name`), `key:menu|esc|enter|tab|space|shift|ctrl|f...`, `hold:tecla,ms` (varias con `+`: `hold:shift+w,2000`), `text:...`, `move:x,y`, `click:x,y`, `drag:x1,y1,x2,y2`, `wheel:x,y,n`, `rel:dx,dy`, `wait:ms`, `shot:f.png` (mitad de tamaño: multiplica por 2 lo que midas) y `shot:f.png@x,y,ancho,alto` (tamaño real).

- `start` tarda unos 14 s con el juego cerrado y 1,5 s si ya está en el menú. Salta vídeos, título y avisos con Intro mirando en qué pantalla está, y en partida no pulsa nada. Si no llega, dice en qué pantallas estuvo.
- `load` con el juego cerrado lo abre pero no salta nada: usa `start load`.
- Entrar y salir de partida: usa `play`, `home` y `quit`, no capturas y clics. `play` entra siempre en "Individual" y lo comprueba antes de pulsar "Jugar". Si avisa de que el tipo era otro, devuélvelo al acabar (ver abajo).
- Si el juego tarda un minuto o más en aparecer, mira `logs/console_log.txt` de Steam: la fase `RunningInstallScript` larga es el instalador de Epic (ver "Arranque" en `MEMORY.md`).
- Requiere la sesión de Windows desbloqueada. Toma el teclado y el ratón.
- Si algo no avanza, mira `state`: lista las ventanas de Steam a la vista. Acepta tú sus avisos (el usuario no suele estar): `win:steam`, captura, léelo y pulsa. Antes de pulsar, lee qué pide: nada que cueste dinero sin preguntarle. Un conflicto de partida en Steam Cloud se resuelve sin preguntar (le da igual).
- Una ventana de administrador (`state` lo dice) no admite entrada de `drl-remote`: solo puede aceptarla el usuario.
- Si algo bloquea las pruebas y el usuario no está, no esperes: crea lo que haga falta (una acción de `drl-remote`, un script) y apúntalo aquí. Lo que cueste dinero y quitar protecciones del PC se le preguntan; mientras, sigue con otra cosa.
- Haz una captura antes de pulsar nada y otra después: el juego puede no estar donde lo dejaste.
- La partida sigue mientras el menú del mod está abierto, y los zombis atacan. Antes de dejarla o de repetir pruebas largas, pausa con `key:esc`.
- Para recibir daño: con un arma de fuego, tres disparos (`click:960,540`) atraen a los de alrededor; o `approach`. La partida aparece donde se guardó. En la calle (Hollywood Boulevard) basta con quedarse quieto unos minutos; desde el vestíbulo del hotel Halperin, sal por la puerta iluminada y sigue recto. Al morir, `key:enter` reaparece.
- Girar: `rel:600,0` es media vuelta.
- Combate: `1` arma de fuego, `2` cuerpo a cuerpo, `r` recargar, `v` patada (gasta 40 de stamina). El cargador y la reserva se ven en `shot:f.png@1650,920,270,160`. La durabilidad, en `show:MeleeWeaponItemActor` (las mías son las del inventario `BPC_Player_Inventory_C` propio).
- En las zonas seguras no hay armas ni patadas. Como invitado los zombis matan rápido (godmode no sirve): `hold:f,5000` acepta la muerte y `key:enter` reaparece. Los avisos del juego (tutoriales, fin de historia) se cierran con `key:esc` o `key:enter`.
- Capturas fuera del repositorio. Son para que tú compruebes en directo que lo probado funciona: no se las mandes al usuario salvo que las pida.
- No toques nada que cambie ajustes o partida más allá de lo que la prueba pida, y al acabar deja el juego en el menú. "Individual" vale para comprobar lo que no sea un mod; los mods, en salas públicas (abajo).
- Compilar: copia también `target\release\drl-remote.exe` a la raíz.

### La `F` al entrar en partida

Al cargar sale la cinemática "F: Entrar en la partida" y no se va sola. **Púlsala en cuanto se pueda; no la dejes puesta** (pedido por el usuario el 2026-12-25). `play` pulsa `F` cada poco desde que carga el mundo hasta que hay personaje. Si entras a mano, no esperes un rato largo para luego mirar: manda `key:f` cada segundo.

### Rutas de los menús con teclado

No dependen de la resolución. Ninguna lista da la vuelta: pulsar flechas de sobra lleva al extremo. Comprobadas el 2026-12-25.

| De → a | Teclas |
|---|---|
| Menú principal → "Continuar partida" | `up` ×8, `enter` |
| Poner "Individual" (con "Jugar" seleccionado) | `down`, `left` hasta "Individual", `up` |
| "Jugar" → dentro de la partida | `enter`, y `f` cuando cargue |
| Partida → menú principal | `esc`, `down` ×8 ("Volver al menú principal"), `enter`, `enter` |
| Pantalla de muerte → partida | `enter` (`esc` no hace nada) |

Devolver el tipo de partida a "Pública", con "Continuar partida" seleccionada en el menú principal: `key:enter wait:1500 key:down key:right wait:500 key:up key:esc`.

## Ver una pantalla de Slint sin el juego

`cargo run -p drl-ui --example preview -- salida.bmp [escala] [acciones...]`

Acciones: `x,y` pulsa en ese píxel y `text:hola` escribe. El BMP va fuera del repositorio.

## Explorar el juego (desde la fase 2)

- Con nuestro volcador: `drl-remote cmd:dump` (o el botón del menú) escribe en `dumps/`, junto a la DLL (git la ignora). Tarda unos 3 s.
  - `classes.txt`: clases y estructuras con propiedades (offset, tipo, `[Net]`, `[SaveGame]`) y funciones (parámetros, `[Server]`, `[Client]`, `[Multicast]`).
  - `players.txt`: valores actuales de los jugadores y de sus componentes. Hay que estar en partida.
  - Cada línea empieza por `Clase.miembro`: busca con Grep, no los leas enteros.
- Como referencia externa: Dumper-7, o UE4SS parcheado (ver `MEMORY.md`).
- Para mirar assets: FModel.

## Probar en salas públicas

Pedido por el usuario (2026-12-25): los mods se prueban **siempre** en salas de "Partida rápida" con gente, salvo que diga que hay un amigo.

1. `drl-remote join` (entro como invitado). Lo de host se prueba abriendo yo sala (`drl-remote play:public` y esperar) o con un amigo.
2. Si con un matazombis no aparece gente, prueba con el otro (el usuario tiene dos activos). Si no aparece nadie con ninguno, en solitario, anótalo como "sin probar en público" y díselo.
3. Cada mod se prueba con la gente y tiene que funcionar sin ser el host, sobre mí y sobre mis amigos. Si un método no sirve, inventa otro y pruébalo, hasta que funcione (llamadas `Server*` del juego, lo que el juego deje decidir a mi PC, combinaciones de las dos...). Anota en `MEMORY.md` lo que ya no hay que repetir.
4. **Con desconocidos:** sobre mi personaje, cualquier mod de ayuda. Sobre ellos, solo godmode y traerlos junto a mí: una vez, fuera de combate y dejándolo como estaba (godmode apagado, devuelto a su sitio).
5. **Solo con un amigo que el usuario confirme en esa sesión:** zombis, trolleos, hordas, matar zombis, cámara lenta, y los métodos para cambiar a otro jugador o su partida sin ser el host. Si hay alguien en la sala y el usuario aún no ha dicho quién es, pregúntaselo.
6. Los nombres de otros jugadores no van a los documentos ni al repositorio.
7. Al acabar, apaga el mod y sal al menú. Con gente en la sala, no cuentes con que la pausa detenga el juego (sin comprobar).

Lo que ha contado el usuario (2026-12-25):

- Sus amigos juegan desde Epic y él desde Steam; ya no tiene cuenta de Epic, así que **no puede agregarlos**: no hay sala "Solo amigos" posible y se encuentran por "Partida rápida".
- Dice que quienes salen ahí son amigos suyos que dejan el juego abierto para las pruebas y que no les importa. Como "Partida rápida" mete con cualquiera, el punto 5 necesita que lo confirme en esa sesión para la persona que esté en la sala. Una confirmación basta para toda la sesión con esa persona.

## Probar en cooperativo

Casos: en solitario, host sobre sí mismo, host sobre un amigo, cliente con mod en el host, cliente sin mod en el host.

Un caso cuenta como ✅ solo si el efecto se ve en la pantalla del jugador afectado. Después, desactiva el mod y comprueba que todo vuelve a la normalidad.

## Cuando el juego se actualiza

1. Anota el buildid nuevo en `MEMORY.md` (está en `steamapps/appmanifest_934700.acf`).
2. Arranca con el mod y mira en el log qué firma o nombre falla.
3. Arréglalo sin fijar offsets.
4. Repite las pruebas de los mods afectados.

## Tocar la partida guardada

1. Con el juego cerrado.
2. Ten presente Steam Cloud: puede restaurar la versión anterior.

## Guardar un prompt

1. Carpeta `prompts/NN-nombre/` con un archivo corto por parte (`1-...md`, `2-...md`). Cada parte se entiende sola y dice qué leer.
2. Cada parte lleva "Sirve para" y "Borrar cuando" arriba.
3. Añádelo a la tabla de `prompts/README.md`.
4. Cuando una parte deje de servir, bórrala o corrígela y actualiza la tabla.

## Usar graphify

- Crear o actualizar tras cambiar código: `graphify update crates` (solo código, sin gastar modelo).
- Antes de abrir archivos: `graphify query "<pregunta>" --graph crates/graphify-out/graph.json`.
- No le pases los documentos: eso sí gasta tokens.
- `crates/graphify-out/` no se sube (ya está en `.gitignore`).

## Subir a GitHub (tras cada cambio)

1. Si cambió el código: `cargo fmt`, `cargo clippy` y `cargo build --release`.
2. `git status`: sin partidas, volcados, logs, binarios, rutas locales, nombres de usuario ni correos.
3. `git commit` y `git push`.

El repositorio es privado (desde el 2026-12-25) y la rama es `main`. El autor de los commits sale de la configuración **local** (correo `noreply` de GitHub): en un clon nuevo hay que volver a ponerlo antes del primer commit.
