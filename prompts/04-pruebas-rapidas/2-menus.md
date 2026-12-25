# Pruebas rápidas, parte 2: moverse por los menús

**Sirve para:** entrar y salir de partida sin mirar capturas en cada paso.
**Borrar cuando:** `drl-remote` entre en partida y vuelva al menú principal con una orden cada cosa, y las rutas estén en `SKILLS.md`.

---

Lee "Probar en el juego sin el usuario" en `SKILLS.md`. `drl-remote start` ya deja el juego en el menú principal, y `drl-remote screen` dice en qué pantalla se está (`crates/drl-remote/src/ui.rs`; los nombres, en "Pantallas" de `MEMORY.md`).

Lo ya visto (1920x1080, posiciones reales):

- Entrar en partida desde el menú principal, comprobado: "Continuar partida" `click:244,254` (pantalla `ContinueGame`) → mirar que el tipo sea "Individual" → "Jugar" `click:140,254` → esperar unos 45 s (mundo `BHhotel_P_Main`, sin menús) → `key:f`.
- En los menús hay puntero y se puede pulsar; en partida está oculto.
- Pausa: `key:esc` (`BP_MenuInstance_InGamePauseMenu_C` en `PauseMain`). "Continuar" en `click:176,254`; "Volver al menú principal" en `click:292,824`, y su confirmación (aviso `BP_DialogPopUpGeneral_ReturnToMenu_C`) se acepta con `key:enter`.
- Pantalla de muerte: `key:enter` reaparece.

1. Recorre menú principal y pausa anotando cada ruta, también solo con teclado (no depende de la resolución).
2. Añade a `drl-remote` las acciones de entrar en partida (siempre "Individual"), volver al menú y cerrar el juego, comprobando con `ui.rs` en qué pantalla se está antes y después.
3. Prueba si es más rápido y fiable que el mod llame a las funciones del juego (ya hay `ProcessEvent`; `MenuInstance.GoToScreen`) que pulsar en los menús.
4. Apunta las recetas en `SKILLS.md`.
