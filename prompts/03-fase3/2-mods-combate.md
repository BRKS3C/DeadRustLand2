# Fase 3, parte 2: stamina, durabilidad y munición

**Sirve para:** los mods de combate.
**Borrar cuando:** los cuatro funcionen y se puedan apagar, comprobado en el juego.

---

El armazón de mods ya existe (`crates/drl-features`). Lee `SKILLS.md` ("Añadir un mod", "Explorar el juego"). Cada mod con al menos dos métodos. Pistas del volcado (`dumps/`, busca con Grep), sin comprobar:

- **Stamina infinita:** `DICharacter.StaminaComponent`. El juego ya la da en furia: `PlayerStaminaComponent.bInfiniteStaminaExpressionValue` (expresión `InFuryMode`). Otros métodos: `Stamina = MaxStamina` en cada latido (mirar también `ServerStamina`); coste 0 en `DIPlayerCharacter` (`JumpStaminaCost`, `DodgeStaminaCost`, `SprintStaminaCostPerSec`).
- **Armas irrompibles:** `MeleeWeaponItemActor.AddInfiniteDurabilityReason(Name)` y `RemoveInfiniteDurabilityReason(Name)`; `CurrentDurability` y `ServerSetCurrentDurabilityToMax()`; `MeleeWeaponArchetype.DurabilityLossPerHit` (lo comparten todas las armas de ese tipo: restaurarlo).
- **Munición infinita y sin recarga:** `ClipAmmoHandlerBase.bInfiniteAmmoInReserve` y `bInfiniteClip`; `ServerRequestAmmoSetToValue(Int)`.
- **Llegar al arma:** `DICharacter.PaperDollComponent`. En un arma de fuego, `RangedWeaponModulesComponent` → `InlineAmmoConfigsWithSupportedFireModes[].AmmoHandler`. Reaplicar al cambiar de arma.

**Prueba:** en una sala de "Partida rápida" (`SKILLS.md`, "Probar en salas públicas"), como invitado y como host.

Si la partida de pruebas no tiene a mano un arma de fuego, dilo y deja la munición como "sin comprobar".
