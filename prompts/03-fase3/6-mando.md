# Fase 3, parte 6: mando y cierre de la fase

**Sirve para:** usar todo sin teclado.
**Borrar cuando:** el usuario haya probado con su mando que abre, navega y usa atajos.

---

Requiere la parte 5. Lee `PLANS.md` ("Mando") y la combinación elegida en `MEMORY.md`.

- Leer XInput (`XINPUT1_4.dll`). Navegar con cruceta o stick, A acepta, B vuelve, LB y RB cambian de pestaña.
- Con el menú abierto el juego no recibe nada: enganchar `XInputGetState` (MinHook de hudhook) y devolverle el mando en reposo. Al quitar el mod, desenganchar con el mismo cuidado que en `game_thread.rs`.
- PlayStation: el juego usa además `libScePad.dll`. Sin comprobar si con XInput basta (Steam Input).
- Atajos (modificador más botón), configurables desde el menú y con aviso en pantalla.
- Pruebas sin mando: acciones `pad:...` en `drl-remote` que el mod trate como pulsaciones. El mando de verdad solo lo puede probar el usuario: dale los pasos.
- **Cierre:** comprobar que cada mod se enciende y se apaga con teclado y con mando, pedir al usuario la prueba como host con un amigo y actualizar la tabla de mods de `PROGRESS.md`.
