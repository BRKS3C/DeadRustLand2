# Fase 3, parte 1b: godmode, teletransporte y zombis sobre otros

**Sirve para:** completar la tabla de `PROGRESS.md` con lo que solo se ve con otro jugador.
**Borrar cuando:** godmode, "traer", "ir junto a él" e invocar zombis no tengan ❓ como host ni como invitado.

---

Lee `PROGRESS.md` y, en `SKILLS.md`, "Probar en el juego sin el usuario" y "Probar en salas públicas". No hace falta leer código.

1. Como host (`drl-remote play:public load`, espera a que entre alguien; `players` da su ID): `cmd:godmode@ID:on` y `off`; `cmd:bring@ID:on` una vez, fuera de combate, y `off` (tiene que volver a su sitio); `cmd:goto@ID:on` y `off`. Comprueba con `players` la posición y el daño que recibe.
2. Como invitado (`join`): godmode sobre mí con zombis pegando (tiene que apagarse solo si la vida baja); `bring@ID` y `godmode@ID` tienen que rechazarse.
3. Zombis sobre otro, solo como host: `cmd:spawn@ID:pick=Walker_Casual,2`, comprueba con `enemies` y una captura, y `cmd:spawn@ID:off`. Solo encima de quien esté AFK (icono "zz") y haya dicho el usuario que está de acuerdo: pregúntale antes.
4. De paso, sin comprobar: abre el menú (`key:menu`) y mira las casillas y el estado nuevos; `drl-remote slayer:2` y `slayer:1`.
5. Si no entra nadie en mi sala con ningún matazombis, dímelo.
