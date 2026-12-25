# Fase 3, parte 3: velocidad y noclip

**Sirve para:** los mods de movimiento.
**Borrar cuando:** los dos funcionen y se puedan apagar, comprobado en el juego.

---

El armazón de mods ya existe (`crates/drl-features`). Lee `SKILLS.md` ("Añadir un mod", "Explorar el juego"). Cada mod con al menos dos métodos. Guardar los valores originales para revertir. Pistas del volcado, sin comprobar:

- **Velocidad y salto:** `Character.CharacterMovement` → `MaxWalkSpeed`, `MaxWalkSpeedCrouched`, `MaxAcceleration`, `JumpZVelocity`, `GravityScale`. Ver cuál manda al esprintar. Si el juego los reescribe: ponerlos en cada latido, o `Actor.CustomTimeDilation`.
- **Noclip:** `Actor.SetActorEnableCollision(false)` más vuelo (`Flying` = 5): `DSCharacterMovementComponent.AddMovementModeRequest(Name, 5, 0)` y `RemoveMovementModeRequest(id)`, o `CharacterMovementComponent.SetMovementMode(5, 0)`; `MaxFlySpeed` para la velocidad. `PlayerController.CheatManager` seguramente esté vacío.
- Comprobar cómo se sube y se baja volando, con teclado (y dejarlo previsto para mando).
- Al apagarlo dentro de una pared o fuera del mapa: volver al último suelo (`DSCharacterMovementComponent.GetLastWalkingFeetLocation`).

**Tienen que funcionar siendo invitado** (`CLAUDE.md`). Lo local puede no bastar: el host corrige la posición. Busca las llamadas `Server*` que acepte sobre mi personaje (ver "Combate" y "Como invitado" en `MEMORY.md`).

**Prueba:** en sala pública (`SKILLS.md`, "Probar en salas públicas"), como host y como invitado.
