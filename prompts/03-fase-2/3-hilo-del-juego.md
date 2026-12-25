# Fase 2, parte 3: hilo del juego y ProcessEvent

**Sirve para:** ejecutar órdenes en el hilo del juego y llamar funciones.
**Borrar cuando:** el mod llame una función del juego sin efectos secundarios y lea su resultado.

---

Requiere la parte 2. El menú corre en el hilo de render: solo encola.

1. Engancha `ProcessEvent` (no `UEngine::LoadMap`: ver `MEMORY.md`) y vacía ahí una cola de órdenes.
2. "Quitar el mod" tiene que desenganchar y esperar a que no quede ninguna llamada dentro antes de salir. Pruébalo varias veces con `drl-remote unload` y `load`, en menú y en partida.
3. Llama una función de solo lectura y anota el resultado.
