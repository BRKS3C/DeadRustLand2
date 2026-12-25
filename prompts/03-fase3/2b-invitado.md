# Fase 3, parte 2b: godmode y teletransporte siendo invitado

**Sirve para:** que funcionen sin ser el host.
**Borrar cuando:** los dos funcionen como invitado, comprobado en el juego.

---

Lee `MEMORY.md` ("Como invitado", "Godmode y teletransporte", "Combate"), `SKILLS.md` ("Probar en salas públicas") y `crates/drl-features/src/godmode.rs` y `teleport.rs`. El host manda en el daño y la posición, pero obedece las llamadas `Server*` sobre lo mío. Ideas sin probar, por orden:

**Godmode**
- `PerksComponent.ServerAddPerkInstance(perk, nombre, duración)` sobre mi personaje: buscar `PerkDefinition` que reduzcan el daño o regeneren vida.
- `KnowledgeBaseComponent.ServerOwnerFactChanged`: decirle al host que estoy en furia (`InFuryMode`) u otro estado que proteja.
- `BP_Base_Player_C.SetPlayerInCutscene(true, mi posición)`: en una cinemática no se recibe daño (sin comprobar).
- Curarse solo: `ServerAddItemByArchetype` de botiquines y usarlos al bajar la vida.

**Teletransporte**
- `SetPlayerInCutscene(activa, destino)`: lleva una posición de destino. Apagarlo después.
- `ServerNotifyTeleportActionTeleportComplete` y `CharacterActionComponent.ServerAddCharacterActionRequest` con la acción de teletransporte del juego.

Si algo no sirve, inventa otro. Anota en `MEMORY.md` lo descartado. Sobre otros jugadores, solo con un amigo confirmado.
