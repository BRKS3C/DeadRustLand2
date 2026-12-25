# Fase 3, parte 5: el menú en Slint

**Sirve para:** sustituir el menú provisional por los modelos elegidos.
**Borrar cuando:** el menú elegido maneje todos los mods dentro del juego.

---

Requiere la parte 4 (lo elegido está en `MEMORY.md`). Lee `PLANS.md` ("Interfaz") y las medidas de Slint en `MEMORY.md`. Código: `drl-ui` y, en `drl-agent`, `slint_panel.rs` y `menu.rs`.

- Las pantallas solo emiten `Command` y leen estado, y se generan desde el registro de mods: un mod nuevo aparece solo.
- Modelos intercambiables desde el propio menú; recordar el elegido y la posición de la ventana.
- Elegir a quién se aplica cada mod: a uno, a varios o a todos.
- En cada mod, qué método está activo y la opción de forzar otro.
- Fuente que pinte los símbolos de los nombres de jugador.
- `AboutSlint` a la vista (condición de la licencia).
- Borrar lo que se sustituya: panel de prueba, `stats.rs` y el menú de imgui.
- Si el panel crece, medir el coste de subir la textura.
