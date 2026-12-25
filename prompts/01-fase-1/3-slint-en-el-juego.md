# Fase 1, parte 3: resultado de Slint dentro del juego

**Sirve para:** cerrar la prueba de Slint. El código ya está escrito; falta lo que solo se ve en el juego.
**Borrar cuando:** la respuesta esté en `MEMORY.md`.

---

El usuario prueba con `drl-launcher.exe` de la raíz. Pídele que abra el menú (`'`) y que:

1. Compruebe que "Panel en Slint" se ve y que responden el botón, el interruptor y el campo de texto (con tildes).
2. Compare los fps que dice el panel: menú cerrado, panel quieto y con "Animación continua" encendida.
3. Mueva las dos ventanas, pulse "Quitar el mod", vuelva a abrir `drl-launcher.exe` y mire si salen donde las dejó. El juego no debe cerrarse.

Lee el log (`%LOCALAPPDATA%\DeadRustLand2\drl-agent.log`): las líneas `medida` dan fps, tiempo de dibujo y de subida. Anota el resultado en `MEMORY.md` y `PROGRESS.md`.

- Si va bien: la fase 1 queda cerrada (borra esta carpeta y sigue "Al terminar una fase").
- Si baja los fps: mira si es la subida o el dibujo antes de descartar nada. Si no tiene arreglo, anota en `PLANS.md` que el menú del juego se queda en imgui.
