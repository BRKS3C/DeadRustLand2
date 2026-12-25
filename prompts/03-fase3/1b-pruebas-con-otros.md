# Fase 3, parte 1b: godmode, teletransporte y zombis sobre otros

**Sirve para:** completar la tabla de `PROGRESS.md` con lo que solo se ve con otro jugador.
**Borrar cuando:** ningún mod tenga ❓ en "Host → amigo".

---

Lee `PROGRESS.md` y, en `SKILLS.md`, "Probar en el juego sin el usuario" y "Probar en salas públicas". No hace falta leer código.

Como invitado ya está hecho (no funcionan). Falta lo de host, que necesita que un amigo entre en mi sala:

1. `drl-remote play:public load` y espera a que entre (`players` da su ID). Pregúntame si es amigo mío.
2. `cmd:godmode@ID:on` y `off`; `cmd:bring@ID:on` una vez, fuera de combate, y `off` (tiene que volver a su sitio); `cmd:goto@ID:on` y `off`. Comprueba con `players` la posición y el daño que recibe.
3. `cmd:spawn@ID:pick=Walker_Casual,2`, comprueba con `enemies` y una captura, y `cmd:spawn@ID:off`.
4. `cmd:stamina@ID:on`, `durability@ID`, `noreload@ID` y `ammo@ID`: pídele que dé patadas, golpee y dispare; luego `off`.
5. Siendo yo invitado en la sala de un amigo: probar a repararle las armas con `DIInventoryComponent.ServerRepairItems` (ver "Combate" en `MEMORY.md`; mira antes si me cobra).
6. De paso, sin comprobar: abre el menú (`key:menu`) y mira las casillas y el estado; `drl-remote slayer:2` y `slayer:1`.
