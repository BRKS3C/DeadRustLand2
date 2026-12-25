# Fase 3, parte 1a: terminar el mod de invocar zombis

**Sirve para:** invocar cualquier zombi del juego, sobre mí o sobre otro jugador, y borrarlo, sin que el juego se cierre.
**Borrar cuando:** invoque, ataque y se borre, comprobado en el juego.

---

Lee `PROGRESS.md` y, en `MEMORY.md`, "Zombis": ahí está todo lo que ya se probó, no lo repitas. Código: `crates/drl-features/src/zombies.rs`. Está fuera del registro: en `lib.rs`, quita el `allow(dead_code)` y añade `zombies::feature(resolver)`.

Estado: crea la clase en dos pasos y escribe el contexto procedural antes de `FinishSpawningActor`. Al cabo de 1 s no había datos generados, el mod borró el zombi y el juego se cerró ("Fatal error").

1. Primero sin borrar nada: `cmd:spawn:method=1 cmd:spawn:pick=Walker_Casual`, espera 15 s, captura y `cmd:dump`. En `dumps/zombies.txt`, compara con un zombi del juego: contexto, `ProceduralProperties`, `SkeletalMesh`, `AnimScriptInstance`. El mío es el de número más bajo de su clase.
2. Si se genera y solo tarda: más margen en `verify`, y no borrar nunca un zombi recién creado (tampoco al apagar ni al quitar el mod: esperar a que esté generado).
3. Si no se genera: mirar `RequestSpawnActorTask.BeginSpawningActor` y `FinishSpawningActor`, `ProceduralGenerationContextOverride` y el resto de diferencias del volcado.
4. Cuando funcione: que ataque (con godmode), varios a la vez, `cmd:spawn:off` los borra, un tipo sin cargar (uno de `Expansion02`) y quitar el mod con zombis puestos.
5. Sobre otro jugador, solo siendo host (`drl-remote play:public`): `cmd:spawn@ID:pick=...`, pocos, y bórralos después.

Quiero poder probarlo encima de otros en salas públicas: el 2026-12-25 quienes estaban en línea eran conocidos míos, AFK, que habían dejado el juego abierto para eso. Si ha pasado tiempo, pregúntame antes.
