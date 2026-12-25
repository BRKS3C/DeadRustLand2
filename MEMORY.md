# Memoria del proyecto

Datos y decisiones que no se deducen del código. Actualizar o borrar lo que deje de ser cierto.

## Datos del juego

Estado: "externo" = lo dice una fuente, sin comprobar por nosotros.

| Dato | Estado | Fuente |
|---|---|---|
| Versión usada: Steam, appid 934700, buildid 25629748 (2026-12-25) | comprobado | manifiesto de Steam |
| Motor Unreal **4.25** modificado | externo | [DI2-model-swap](https://github.com/Gesprosio/DI2-model-swap) |
| El proceso del juego es `DeadIsland\Binaries\Win64\DeadIsland-Win64-Shipping.exe`, sin argumentos; el `DeadIsland.exe` de la raíz solo lo lanza | comprobado | proceso en marcha |
| Dibuja con DirectX 12; también importa DX9, DX11 y OpenGL | comprobado | hudhook encuentra la cola de comandos D3D12 |
| La DLL se puede inyectar con el juego en marcha (`CreateRemoteThread` + `LoadLibraryW`) sin ser administrador, con el overlay de Steam activo | comprobado | primera carga, 2026-12-25 |
| El overlay aguanta cargar otra zona u otra partida, cambiar de matazombis y volver al menú principal; desengancharlo no cierra el juego | comprobado | pruebas del usuario, 2026-12-25 |
| Mando: importa `XINPUT1_4.dll`, `libScePad.dll` (PlayStation nativo) y carga `dinput8.dll` | comprobado | importaciones del exe |
| Candidatas a DLL proxy (importadas directamente): `dwmapi.dll`, `winmm.dll`, `dsound.dll`, `winhttp.dll` | comprobado | `dumpbin /dependents` |
| Sin anti-cheat en la carpeta del juego | comprobado | búsqueda de EasyAntiCheat y BattlEye |
| El proceso se puede inspeccionar sin ser administrador | comprobado | lectura de módulos |
| Denuvo retirado el 2025-10-23 | externo | [PCGamingWiki](https://www.pcgamingwiki.com/wiki/Dead_Island_2) |
| Usa Epic Online Services, también en Steam (carga `EOSSDK-Win64-Shipping.dll`) | comprobado | módulos del proceso |
| Equipo de pruebas: NVIDIA RTX 3060 | comprobado | |
| Slint dentro del juego se ve y responde. Panel de 600×420 a 1080p: dibujar cuesta 0,1 ms (3-4 ms entero) en su hilo y subir la textura 2,6-2,7 ms (máx. 4,2) en el hilo de render. Quieto no redibuja. Con animación continua (60 redibujos/s): 258 fps frente a 280 en el menú principal. En partida, unos 227 frente a 242 | comprobado | log, 2026-12-25 |
| En los menús el juego muestra su puntero (una flecha roja), que es un puntero de Windows propio; en partida lo oculta | comprobado | capturas, 2026-12-25 |
| "Continuar partida" en tipo "Individual" carga sin funciones online; después pide `F` para entrar | comprobado | 2026-12-25 |

### Motor (para `drl-engine`)

De DI2-model-swap. Las direcciones son de **su** versión; en la de Steam pueden cambiar, así que no se fijan.

- Nombres con `FNamePool`; bloques de `0x20000`.
- `GUObjectArray.ObjObjects` por trozos: 65536 elementos por trozo, 24 bytes cada uno (RVA de referencia `0x6D28680`).
- En este juego las listas de *listeners* de `FUObjectArray` están en `+0x90`/`+0xA0`, no en `+0xE0`/`+0xF0`.
- Enganchar `UEngine::LoadMap` hace que UE4SS 3.0.1 se cierre: evitar ese hook.
- UE4SS 3.0.1 sin parchear no funciona en este juego (su script `ue4ss/patch_ue4ss.py` lo arregla).

### Partida guardada

- Steam: `%LOCALAPPDATA%\DeadIslandSteam\Saved\SaveGames\DeadIsland2SaveGame.sav`
- Epic: `%LOCALAPPDATA%\DeadIsland\Saved\SaveGames\DeadIsland2SaveGame.sav`
- Campos de un objeto (según el manual de di2save): `EntryID` (32 hex), `Archetype` (ruta `/Game/DI2/BalancingData/...`), `Count`, `ProceduralGenerationContext` (`Seed`, `RequiredRarity`, `RequiredLevel`).
- Las armas añaden `RuntimeState`: `NumUpgrades`, `UpgradeEntry0..N`, `Durability` (0.0 = rota).
- Mejoras con nombres tipo `DA_ItemUpgradeData_IncreaseAccuracy`.

### di2save

Versión 0.12.0 (2026-05-13), de Steffen André Langnes. Gratuita pero sin código fuente ni licencia publicados. El usuario quiere estudiarla (comandos y archivos) y tener sus funciones, como las mejoras, en nuestra tool. **Ningún archivo, base de datos ni código suyo entra en el repo.** También sirve para comparar resultados sobre nuestras propias partidas.

## Decisiones

| Decisión | Por qué |
|---|---|
| Acceso al motor escrito por nosotros (`drl-engine`) | El usuario quiere todo en Rust y no encontramos un crate maduro para reflexión de UE4 en vivo |
| Overlay con [hudhook](https://github.com/veeenu/hudhook) 0.9.3 (imgui sobre DX12, licencia MIT) | Rust, soporta DX12; requiere Rust 1.85 o superior |
| Inyector propio en `drl-launcher`, no el de hudhook | El de hudhook devuelve éxito aunque `LoadLibraryW` falle |
| Interfaz en Slint, con varios modelos intercambiables, también en el menú del juego (2026-12-25) | La pide el usuario y la prueba dentro del juego salió bien |
| Dentro del juego, Slint dibuja por software en un hilo propio y el hilo del juego solo sube la textura (2026-12-25) | El dibujo no frena el juego y Slint no puede salir de su hilo. El hilo se para antes de `hudhook::eject`. Si el panel crece, el coste a vigilar es la subida de la textura |
| hudhook se toma de git, commit `a08814e`, no de crates.io (2026-12-25) | En la 0.9.3 cada `replace_texture` pierde el búfer de subida (memoria que crece sin parar). Volver a crates.io cuando salga la versión siguiente |
| `i-slint-core` como dependencia directa, con `image-decoders` y `svg` (2026-12-25) | Solo los backends de Slint las activan; sin ellas no compilan los iconos de los controles |
| Licencia gratuita de Slint: se muestra `AboutSlint` en la pantalla | Es su condición. La otra opción es GPLv3 |
| Compatible con mando (2026-12-25) | El usuario no quiere depender del teclado |
| El menú se abre con `'` (2026-12-25), buscada por el carácter que escribe | El usuario tiene un teclado reducido: no dar por hechas teclas como `Insert`, teclas F o teclado numérico |
| Prompts divididos en partes y graphify para consultar el código (2026-12-25) | Ahorrar tokens |
| Lista de objetos generada desde el juego | Sigue las actualizaciones y no depende de los CSV de di2save |
| Para ayudar a un host, la vía segura es que tenga el mod | En Unreal el host tiene la autoridad |
| El menú dibuja su puntero solo si Windows no muestra el suyo (`GetCursorInfo`) (2026-12-25) | El usuario veía dos flechas superpuestas. Comprobado en menú principal, partida y pausa |
| Las pruebas en el juego las hace Claude con `drl-remote` siempre que se pueda (2026-12-25) | El usuario no quiere tener que estar delante del PC |

## Preguntas abiertas

1. Siendo cliente, ¿quién decide el inventario, la munición y el movimiento: tu PC o el host?
2. ¿Admite un arma más mejoras que sus huecos normales, y se conservan al guardar?
3. ¿Qué llamada RPC del juego sirve para enviar órdenes entre jugadores?
4. ¿Funciona como proxy `dwmapi.dll` u otra de las candidatas?
5. ¿Qué combinaciones de mando deja libres el juego?
