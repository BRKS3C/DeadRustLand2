# DeadRustLand2

Mod de código abierto para **Dead Island 2** (PC), escrito entero en Rust. Se usa dentro del juego, está pensado para partidas cooperativas con amigos y también permite editar la partida guardada con el juego cerrado.

## Al empezar una sesión

1. Lee `PROGRESS.md`: dónde estamos y qué toca ahora.
2. Lee `MEMORY.md`: datos del juego y decisiones ya tomadas.
3. Consulta `PLANS.md` (arquitectura y fases) y `SKILLS.md` (recetas) según la tarea.
4. Para ahorrar tokens: pregunta al grafo del código antes de abrir archivos (ver `SKILLS.md`, "Usar graphify").

## Al terminar una tarea

- Si cambió el código: actualiza el grafo (ver `SKILLS.md`).
- `PROGRESS.md`: qué se hizo, qué se comprobó en el juego y qué sigue.
- `MEMORY.md`: datos nuevos sobre el juego o decisiones, con su porqué.
- `PLANS.md`: solo si cambia el plan.
- `prompts/`: borra o corrige los prompts que ya no sirvan.
- Prueba tú en el juego con `drl-remote` (ver `SKILLS.md`); pide al usuario solo lo que no puedas comprobar así, como el mando o lo que necesite a un amigo. Las capturas son para que las mires tú y compruebes que funciona: no se las mandes al usuario.
- Deja `drl-launcher.exe`, `drl_agent.dll` y `drl-remote.exe` actualizados en la raíz del proyecto.

- Sube los cambios a GitHub (commit y push) siempre que haya cambios (ver `SKILLS.md`).

## Al acabar cada sesión

Termina **siempre** diciéndole al usuario qué tiene que hacer: si toca `/clear` y el prompt exacto para pegar (guardado en `prompts/`), y lo que solo pueda probar él, con los pasos. Si no tiene que hacer nada, díselo.

Si la conversación pasa de unos 450 000 tokens de contexto, no esperes a terminar: guarda en `prompts/` un prompt para seguir en la sesión siguiente y dáselo al usuario.

## Al terminar una fase

Borra los prompts que ya no sirvan, dile al usuario que haga `/clear` y dale el prompt siguiente para pegar.

## Reglas del proyecto

- **Todo en Rust.** Las herramientas de terceros (UE4SS, Dumper-7, FModel, di2save) sirven solo para investigar; nunca forman parte del mod.
- **Que funcione es lo primero.** Sin tests ni auditorías de seguridad. Solo tests que ayuden a que algo funcione (formato de partida, protocolo).
- **Los mods tienen que funcionar sin ser el host**, tanto los que son para mí como los que son para mis amigos, que son quienes están en las salas rápidas. Busca siempre la manera: si un método no sirve, inventa otro nuevo y pruébalo, hasta que funcione. Lo probado y descartado se anota en `MEMORY.md` para no repetirlo. Lo que solo cambia mi pantalla no cuenta como que funciona.
- **Los mods se prueban siempre en una sala de "Partida rápida" con gente**, salvo que el usuario diga que hay un amigo: entonces, con él. Con desconocidos: sobre mi personaje, cualquier mod de ayuda; sobre ellos, solo godmode y traerlos junto a mí. Zombis, trolleos, lo que cambie la partida de todos y los métodos para cambiar a otro sin ser el host, solo con un amigo que el usuario confirme en esa sesión (ver `SKILLS.md`, "Probar en salas públicas").
- **Sin copias de seguridad.** No hagas backups de la partida ni de nada al trabajar o probar.
- **Lo que sobra se borra, en el PC y en GitHub.** Cuando algo (código, documento, prompt, recurso) ya no haga falta, se borra del disco y también del repositorio en la misma sesión, con commit y push del borrado.
- **Escalable.** Añadir un mod = añadir un módulo y registrarlo, sin tocar el overlay, la red ni el acceso al motor.
- **Varios métodos por mod.** Cada mod tiene métodos alternativos, comprueba si el efecto se aplicó y, si no, pasa al siguiente.
- **Prompts en `prompts/`.** Todo prompt se guarda ahí. Cuando deja de servir se borra o se modifica en esa misma sesión.
- **Prompts siempre en partes.** Un archivo corto por parte, para cargar solo la que toque y ahorrar tokens.
- **Interfaz en Slint.** Muy moderna, bastante automática y con varios modelos intercambiables.
- **No dar nada por hecho.** Lo no comprobado en el juego se marca como "sin comprobar". Que compile no significa que funcione.

## Reglas técnicas

- Sin offsets fijos: firmas solo para los globales del motor; clases, propiedades y funciones se buscan por nombre con la reflexión de Unreal.
- Las llamadas al motor se hacen en el hilo del juego. El overlay y la red solo encolan comandos.
- Todo lo que se activa se puede desactivar y deja el juego como estaba.
- Todos los mods reciben un jugador objetivo desde el principio.
- Todo lo que se puede hacer con teclado y ratón se puede hacer con mando.
- Validar punteros antes de usarlos. Si un método falla, se anota en el log y se desactiva; no debe cerrar el juego.

## Repositorio

Es privado desde el 2026-12-25, pero se trata como si pudiera volver a ser público. No se sube: datos personales (correos, nombres de usuario, rutas locales), archivos o assets del juego, partidas `.sav`, volcados del SDK, ni código o bases de datos de di2save (es de código cerrado).

## Idioma

Con el usuario, en español. Identificadores en inglés; comentarios y documentación en español.
