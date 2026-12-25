# Fase 2, parte 2: reflexión y volcador

**Sirve para:** buscar clases, propiedades y funciones por nombre.
**Borrar cuando:** el volcado liste la clase del personaje con sus propiedades.

---

Requiere la parte 1. Pregunta al grafo por `drl-engine` antes de abrir archivos.

1. Recorre `UClass`, `FProperty` y `UFunction`. El motor es un 4.25 modificado: comprueba cada offset contra objetos conocidos.
2. Volcador a `dumps/` (git la ignora; nunca se sube). Se lanza con una orden nueva: añádela a `Command` y a `drl-remote`.
3. Busca en el volcado dónde están la lista de jugadores y la vida. Anótalo en `MEMORY.md`.
