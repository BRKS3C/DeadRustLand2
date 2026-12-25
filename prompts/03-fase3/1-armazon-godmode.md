# Fase 3, parte 1: armazón de mods y godmode

**Sirve para:** poder añadir mods y tener el primero funcionando.
**Borrar cuando:** godmode funcione y se pueda apagar, comprobado en el juego.

---

Lee `PLANS.md` ("Cómo se define un mod") y `SKILLS.md` ("Añadir un mod", "Llamar una función del juego", "Probar en el juego sin el usuario"). Código, preguntando antes al grafo: `drl-protocol`; en `drl-agent`, `game_thread.rs`, `players.rs` y `menu.rs`; en `drl-engine`, `call.rs`.

1. Crate `drl-features`: `Feature`, `Method`, registro, jugador objetivo (por su `PlayerState`, no por su posición en la lista), encender y apagar, `verify`, paso al método siguiente y forzar uno a mano.
2. Órdenes en `drl-protocol` con mod, jugador y estado. Que valgan también por el archivo de control (`drl-remote cmd:...`).
3. Latido de los mods activos en el hilo del juego. Por `ProcessEvent` pasan miles de llamadas por segundo: limitarlo (una vez por fotograma o cada pocos ms). Al morir o cambiar de mapa el personaje es otro: volver a aplicar.
4. Al quitar el mod, revertir todo en el hilo del juego **antes** de quitar el gancho (hoy `game_thread::release` vacía la cola).
5. `call.rs`: llamar con parámetros (`Float`, `Int`, `Bool`, `Name`). Escribir propiedades validando el puntero; ojo con los `Bool` que son un bit.
6. En el menú actual, una casilla por mod sacada del registro (provisional hasta la parte 5).
7. Godmode. Pistas del volcado, sin comprobar: (1) `SimpleHealthComponent.AddGodModeReason(Name)` y `RemoveGodModeReason(Name)`; (2) `bInvincible`; (3) `SetHealth(MaxHealth)` en cada latido. Como `Name` puede valer el índice de un nombre que ya exista con un número propio.

**Antes de probar:** amplía `drl-remote` para entrar en una sala pública con gente y para cambiar de matazombis (`SKILLS.md`, "Probar en salas públicas").

**Prueba:** en sala pública, con zombis pegando (ver "Para recibir daño" en `SKILLS.md`): con godmode la vida no baja y al apagarlo vuelve a bajar. Probar también volver a cargar la partida y quitar el mod con godmode puesto.
