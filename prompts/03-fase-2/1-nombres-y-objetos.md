# Fase 2, parte 1: nombres y objetos del motor

**Sirve para:** leer los nombres y los objetos de Unreal desde el mod.
**Borrar cuando:** el log muestre nombres reales de objetos del juego.

---

Lee "Datos del juego" y "Motor" de `MEMORY.md`, y "Arquitectura" y "Riesgos" de `PLANS.md`.

1. Crea `drl-engine`. Toda lectura de memoria del juego valida el puntero antes.
2. Localiza `FNamePool` y `GUObjectArray` por firma (sin offsets fijos; las direcciones de `MEMORY.md` son de otra versión y solo sirven para comparar).
3. Anota en el log cuántos objetos hay y los nombres de unos cuantos. Si algo no cuadra, se anota y se desactiva; no se cierra el juego.
4. Pruébalo con `drl-remote` (`SKILLS.md`) en el menú principal y en partida.
