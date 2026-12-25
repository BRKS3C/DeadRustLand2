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
| "Continuar partida" en tipo "Individual" carga sin funciones online. Después sale la cinemática "F: Entrar en la partida", que se queda hasta pulsar `F`. Del botón "Jugar" a tener personaje, de 5 a 15 s | comprobado | 2026-12-25 |

### Arranque

Comprobado el 2026-12-25.

- Steam ejecutaba en cada arranque el instalador de Epic Online Services (`install_script.vdf`), de 44 a 120 s antes de crear el proceso. Fallaba con error 1603: su servicio pide el grupo `Everyone` por el nombre inglés, que en un Windows en español se llama `Todos` (`SetEntriesInAcl failed with error 1332`, en `ProgramData\Epic`). Al fallar, Steam no lo daba por hecho y lo repetía.
- Para saltarlo: `HKLM\SOFTWARE\WOW6432Node\Valve\Steam\Apps\934700\EOS`, valor `EpicOnlineServices` = DWORD 1 (se deshace borrándolo). El proceso aparece entonces a los 2 s.
- Sin ese servicio instalado el juego avisa de que algunas funciones online pueden no estar disponibles. Sin comprobar si afecta al cooperativo.
- `-nosplash -NoStartupMovies` no quitan los vídeos. Intro salta vídeos, avisos legales, cinemática, título y el aviso de Epic; también omite la "Caché de shaders", con riesgo de tirones.
- De cero al menú principal: unos 14 s.

### Pantallas

Se leen desde `GameEngine` (mundo) y `DIGameInstance`: `MenuManager.ActiveMenus[]` → `MenuInstance.CurrentScreen` → `MenuScreen.Name`, y los avisos en `DialogPopUpManager.ActiveDialogs`.

- Mundos: `Untitled` (arrancando), `EntryMap` (título y menú principal). En la historia, el de la zona donde se guardó (`BHhotel_P_Main`, `Hol_Hollywood_P_Main`...).
- Cargando o esperando la `F`: hay `PlayerController` (`Spectating`) pero sin `Pawn`. Con la `F` aparece el personaje al momento. Se llega por `DIGameInstance.LocalPlayers[0].PlayerController.Pawn`.
- La pantalla de muerte no es un menú: se reconoce porque la vida del personaje es 0.
- `BP_MenuInstance_FrontEnd_C`, por orden al arrancar: `Entry`, `PhotosensitivityWarning`, `AutosaveWarning`, `IntroVideo`, `Splash` (título), `UserSignIn`, `MainMenu`. "Continuar partida" es `ContinueGame`.
- Pausa: `BP_MenuInstance_InGamePauseMenu_C` en `PauseMain`. En partida sin menús no hay ninguno abierto.
- Avisos vistos (`BP_DialogPopUp...`): `_GameIntegrityError_C` (falta Epic Online Services), `Spinner_ConnectToService_C`, `Spinner_ContentEntitlementCheck_C`, `Spinner_ShaderPrecache_C`, `General_ReturnToMenu_C`.

### Tipo de partida

Comprobado el 2026-12-25.

- Es la opción `Options.MainHierarchy.Online.Game.Hosting.GameType`. Valores: `Local` ("Individual"), `HostPublic`, `HostPrivate`, `HostFriends`. El juego la recuerda entre sesiones.
- Se lee del objeto `DSFramework.Option` cuya `ReadOnlyEntry.EntryName` es `GameType`. El valor está en una lista de bytes sin reflejar (longitud de 32 bits y texto), que `drl-remote` reconoce por su forma.

### Motor (para `drl-engine`)

Comprobado en el juego el 2026-12-25 (buildid 25629748). Las direcciones no se fijan: se buscan por la forma de los datos.

- Nombres con `FNamePool` (RVA `0x6CF4C80`); bloques de `0x20000`, cabecera de entrada de 16 bits (`longitud << 6 | ancho`), alineadas a 2.
- `GUObjectArray.ObjObjects` por trozos: 65536 elementos por trozo, 24 bytes cada uno (RVA `0x6D28680`, la misma que da DI2-model-swap). Caben 2 162 688.
- `UObject` estándar: índice `+0x0C`, clase `+0x10`, nombre `+0x18`, exterior `+0x20`.
- Cada elemento de `GUObjectArray`: puntero, marcas `+8`, grupo `+12`, número de serie `+16`. Un actor destruido sigue en memoria, con sus datos, hasta la limpieza (cerca de un minuto), con la marca `PendingKill` (bit 29): quien lea la memoria tiene que mirarla.
- Para pasar a una función: una interfaz son dos punteros (objeto y su tabla de interfaz, 8 bytes antes de la primera propiedad de la clase) y un delegado son índice, número de serie, y nombre de la función.
- Unos 573 000 objetos y 9 600 clases en partida; 349 000 y 8 700 en el menú principal. Buscar los globales cuesta 15 ms; recorrer todos los objetos, de 0,8 a 1,5 s: no vale hacerlo en cada fotograma.
- Historia: `BP_Base_PlayerController_C`, `BP_Story_PlayerState_C`, `BP_Story_GameState_C` en el nivel persistente del mapa (`BHhotel_P_Main`). Menú principal: mapa `EntryMap`, `BP_Frontend_PlayerController_C`, `DIPlayerState`, `DIGameState`.
- Al buscar instancias hay que descartar las plantillas: `Default__*` y `*_GEN_VARIABLE`.
- Reflexión: es la de un 4.25 estándar. Los offsets se deducen al vuelo contra objetos conocidos (`Vector`, `Transform`, `Add_IntInt`...). Salen: `SuperStruct 0x40`, `Children 0x48`, `ChildProperties 0x50`, `PropertiesSize 0x58`, `UField.Next 0x28`; `FField` con clase `0x8`, siguiente `0x20`, nombre `0x28`; `FProperty` con marcas `0x40`, offset `0x4C` y tamaño `0x78`; marcas de `UFunction` en `0xB0`.

### Llamadas al juego

Comprobado en el juego el 2026-12-25.

- `UObject::ProcessEvent` está en la posición 65 de la tabla virtual (RVA `0x21D0B40`). Se reconoce porque consulta `FUNC_Native` y `FUNC_HasOutParms` en las marcas de la función, y porque `AActor` la redefine en la misma posición llamándola. Las tablas virtuales van pegadas: recorrer una se mete en la siguiente.
- El hilo del juego es el que creó la ventana de clase `UnrealWindow`. Por `ProcessEvent` pasan miles de llamadas por segundo, también en pausa; en partida, alrededor del 10 % son de otros hilos.
- Desde `GameEngine` (dura toda la sesión) se llega a los jugadores: `GameViewport` → `World` → `GameState` → `PlayerArray`. Preparar esos datos cuesta unos 150 ms (fuera del hilo del juego); leer la vida y hacer las dos llamadas, unos 60 µs.
- Desde el mod funcionan `MenuInstance.GoToScreen("ContinueGame", false, null, true)` y, en `MenuScreenContinueGame.ContinueCampaignBtnElement`, `OnMenuButtonClicked(MenuButton)`, que hace lo mismo que pulsar "Jugar".
- Windows lee lo que devuelve `DllMain` como `BOOLEAN` (un solo byte). La macro `hudhook!` no devuelve nada, y 1 de cada 16 cargas fallaba cerrando el juego (`drl_agent.dll_unloaded` en el informe de errores).

### Jugadores y vida

Leído del volcado en una partida individual (2026-12-25).

- Jugadores: `GameStateBase.PlayerArray` → `PlayerState.PawnPrivate` (el personaje; por ejemplo `BP_Rogue_Female_C`, que hereda de `DIPlayerCharacter` y `DICharacter`). Nombre en `PlayerState.PlayerNamePrivate`.
- Vida: `DICharacter.HealthComponent` → `SimpleHealthComponent`, con `Health`, `MaxHealth` (ambos replicados) y `bInvincible`. `Health` baja al recibir daño y coincide con el HUD (comprobado el 2026-12-25 en solitario).
- `IsDead` y `GetHealthFrac` del componente responden al llamarlas y siguen a la vida: al morir, `true` y `0`. Útiles y sin probar: `AddGodModeReason(Name)`, `RemoveGodModeReason(Name)`, `SetHealth`, `SetMaxHealth`, `AuthorityAddHealth`; y en `DamageableComponent`: `bDead`, `Kill`, `Resurrect`.
- El HUD solo enseña la vida (arriba a la izquierda) en combate o con daño.
- El nombre de un jugador puede llevar símbolos fuera de Latin-1; la fuente por defecto de imgui los pinta como `?`. La interfaz de la fase 3 necesita una fuente que los tenga.
- Atributos del personaje (vida máxima, regeneración...): en el `PlayerState`, componente `CharacterAttributes` (`PlayerCharacterAttributesComponent`).

De DI2-model-swap, sin comprobar:

- En este juego las listas de *listeners* de `FUObjectArray` están en `+0x90`/`+0xA0`, no en `+0xE0`/`+0xF0`.
- Enganchar `UEngine::LoadMap` hace que UE4SS 3.0.1 se cierre: evitar ese hook.
- UE4SS 3.0.1 sin parchear no funciona en este juego (su script `ue4ss/patch_ue4ss.py` lo arregla).

### Godmode y teletransporte

Comprobado el 2026-12-25 siendo host.

- `AddGodModeReason(Name)` y `SimpleHealthComponent.bInvincible` **no frenan el daño**: la vida baja y el personaje muere.
- `DamageableComponent.SetGlobalDamageMultiplier(0)` (en `DICharacter.DamageComponent`) sí, también el fuego. `Actor.bCanBeDamaged = false` también.
- Como invitado manda el host: `K2_TeleportTo` sobre mi personaje se corrige en menos de 3 s. Sobre otro jugador solo cambia mi pantalla, así que releer la posición daba un falso "funciona": lo que cambie a otro se rechaza si no se es host.
- El jugador se identifica por `PlayerState.PlayerID`, que cambia al volver a entrar.
- El usuario recuerda ver llegar a un jugador traído con el mod siendo yo invitado. Era en la pantalla de este PC, que es la que engaña: no cuenta como que funciona hasta verlo en la del otro o probarlo siendo host.

### Como invitado

Comprobado el 2026-12-25 en la sala de un amigo.

- El daño lo decide el host: nada de lo que se cambie aquí lo frena. Al cambiar de zona el host, mi personaje se queda sin entrar hasta pulsar `F`.
- Las llamadas `Server*` sobre lo mío (mi stamina, mis armas, mi inventario) sí las obedece: son la vía para los mods de invitado.
- `DIPlayerCharacter.ServerRequestGoto(posición, rotación, bNoCheck)` no hace nada llamada desde un invitado.
- Llamadas al host que quedan por probar, con un amigo: `DIPlayerCharacter.ServerKill(actor)` (matar zombis siendo invitado) y `ServerRequestKnockback(objetivo, ...)` (lanzar por los aires). No se ha visto ninguna para curarse, ser invulnerable o hacer que los zombis me ignoren.

### Combate

Todo del 2026-12-25 (rogue de pruebas, nivel 29-30).

- **Stamina** (`DICharacter.StaminaComponent`, un `PlayerStaminaComponent`): saltar, esquivar y esprintar cuestan 0; la patada (`V`) cuesta 40. El modo furia la hace infinita con `bInfiniteStaminaExpressionValue` (expresión `InFuryMode`), pero como invitado el host la descuenta igual. `ServerDecrementStamina` acepta cantidades negativas: es como se le devuelve. `ServerStamina` es la cuenta del host.
- **Durabilidad:** `CurrentDurability` la calcula el host; `AddInfiniteDurabilityReason` y `DurabilityLossPerHit` (copia propia de cada arma, en `MeleeArchetypeData`) solo cambian lo local. `ServerSetCurrentDurabilityToMax` funciona como invitado.
- **Armas de fuego:** los cargadores de verdad están en `RangedWeaponModulesComponent.AmmoConfigsWithSupportedFireModes` (`Inline...` es la plantilla). `bInfiniteClip` **no hace nada**; `bInfiniteAmmoInReserve` sí, también como invitado. Poner a 0 `StandardShotHandler.AmmoConsumedPerShot` evita el gasto, también como invitado. `ServerRequestAmmoSetToValue` y `InventoryComponent.ServerAddItemByArchetype` funcionan como invitado. La cuenta de balas no está reflejada: `GetAmmoInfo`.
- **Inventario:** `DICharacter.InventoryActor` → `InventoryComponent` → `Categories` → `Slots.Slots` → `Item`. Se recorre leyendo memoria (`gear.rs`).
- Como invitado se ven las armas de los otros jugadores, con su durabilidad. Sin probar para ayudar a un amigo: `DIInventoryComponent.ServerRepairItems` (mío) con sus armas; puede cobrar dinero.

### Zombis

Todo del 2026-12-25, siendo host.

- La tabla de nombres tiene la ruta de todas las clases de enemigo (`/Game/.../Enemies/.../BP_*_C`, unas 150 tras quitar proyectiles y bases), cargadas o no; las cargadas dependen de la zona. `MakeSoftClassPath` → `Conv_SoftClassPathToSoftClassRef` → `LoadClassAsset_Blocking` carga cualquiera.
- **Se piden al sistema de apariciones del juego** y llegan generados en unos 250 ms. Dos formas que funcionan:
  - `SpawnHandlerLibrary.RequestSpawn` con un `EmergentSystem.RuntimeSpawnable` creado con `GameplayStatics.SpawnObject`, al que se le escribe `ClassToSpawn`.
  - `RequestSpawnActorTask.SpawnActor` + `ReadyForActivation`. El contexto tiene que ser dueño de tareas: vale el `AIController` de un zombi; con el personaje del jugador devuelve nulo.
- `RequestSpawn` **sin `SpawnCallback` devuelve `true` y no crea nada**. Vale un delegado a cualquier función sin parámetros (`Actor.ForceNetUpdate`).
- El juego no dice cuál ha creado: se reconocen con `GetAllActorsOfClass` (nuevos, de la clase pedida y cerca del sitio).
- Crearlos a mano (`SpawnAIFromClass` o `BeginDeferredActorSpawnFromClass`, también con el contexto de generación escrito antes de terminar) los deja en cruz, con `SK_BaseZombiePreview`, sin `ProceduralProperties` ni `AgentComponent`. No es cuestión de esperar.
- El cierre de la primera prueba vino de borrar uno de esos a 1 s de crearlo. Borrar uno ya generado con `K2_DestroyActor`, incluso a los 0,1 s de llegar, no cierra el juego (30 seguidos).
- `AgentComponent.DespawnAgent`, la retirada del propio juego, funciona pero tarda de 5 a 60 s: no vale para apagar un mod.

### Online

- Se juega online aunque el servicio de Epic Online Services no esté instalado (comprobado el 2026-12-25). "Partida rápida" mete en la sala de cualquiera. Una vez se perdió la conexión (`0x001B`) y el juego volvió solo al menú.

- El usuario juega en Steam y sus amigos en Epic, y coinciden por "Partida rápida". Ya no tiene cuenta de Epic: no puede agregarlos ni usar salas de amigos (dicho por él, 2026-12-25).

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
| Los globales del motor se buscan por la forma de sus datos, no por bytes de código (2026-12-25) | No depende de cómo compile el juego cada versión: el primer bloque de nombres empieza por `None` y `ByteProperty`, y cada objeto guarda su propio índice |
| La memoria del juego se lee con `ReadProcessMemory` sobre el propio proceso (2026-12-25) | Un puntero malo devuelve error en vez de cerrar el juego. Si el coste molesta en algo que corra en cada fotograma, habrá que revisarlo |
| Lista de objetos generada desde el juego | Sigue las actualizaciones y no depende de los CSV de di2save |
| Para ayudar a un host, la vía segura es que tenga el mod | En Unreal el host tiene la autoridad |
| `ProcessEvent` se engancha con el MinHook de `hudhook` y las órdenes se atienden solo en la llamada más exterior del hilo del juego (2026-12-25) | No se ejecuta nada en mitad de la lógica de otra función |
| Al quitar el mod se desengancha y se espera, fotograma a fotograma, a que no quede ninguna llamada dentro (2026-12-25) | Bloquear el hilo de render podría dejar parado al juego dentro de una llamada |
| `DllMain` propio, sin la macro `hudhook!` (2026-12-25) | La suya no devuelve valor (ver "Llamadas al juego") |
| El menú dibuja su puntero solo si Windows no muestra el suyo (`GetCursorInfo`) (2026-12-25) | El usuario veía dos flechas superpuestas. Comprobado en menú principal, partida y pausa |
| El volcado incluye los valores en vivo de los jugadores (`players.txt`) (2026-12-25) | El nombre de una propiedad no dice si es la que manda; el valor ayuda a comprobarlo |
| Lo que cambie a otro jugador o la partida solo se intenta siendo host (2026-12-25) | El host tiene la autoridad y el cambio local parecía funcionar sin hacerlo |
| Cada mod se da por aplicado mirando el efecto, no la orden: vida que no baja, posición releída (2026-12-25) | Dos métodos que "quedaban puestos" no hacían nada |
| Las pruebas en el juego las hace Claude con `drl-remote` siempre que se pueda (2026-12-25) | El usuario no quiere tener que estar delante del PC |
| `drl-remote` se mueve por los menús con el teclado, no con funciones del juego llamadas desde el mod (2026-12-25) | Probadas las dos: las funciones van bien, pero exigen cargar el mod (lo que se está probando) y ahorran como mucho 1,5 s frente a los 5-15 s de carga. La `F` hay que pulsarla igual |
| `drl-remote` sabe en qué pantalla está leyendo la memoria del juego desde fuera con `drl-engine` (`attach`), sin cargar el mod (2026-12-25) | Sirve desde el primer segundo del arranque, no depende de la resolución ni del idioma y no mezcla las pruebas con la carga del mod |

| La fase 3 hace primero los mods, con el menú actual, y después los bocetos, el menú en Slint y el mando (2026-12-25) | Los mods no dependen de que el usuario elija el modelo y se pueden probar antes |
| Todo mod se intenta hasta que funcione sin ser el host, sobre mí y sobre mis amigos; no se deja para la fase 5 (2026-12-25) | Lo pide el usuario: juega como invitado en las salas rápidas de sus amigos |
| Los mods se prueban siempre en salas de "Partida rápida" con gente, salvo que el usuario diga que hay un amigo (2026-12-25) | Lo pide el usuario. Con desconocidos, sobre ellos solo godmode y traerlos; lo demás, con un amigo confirmado, porque no se puede saber quién hay en una sala rápida |

## Preguntas abiertas

1. Siendo cliente, ¿quién decide el inventario, la munición y el movimiento: tu PC o el host?
2. ¿Admite un arma más mejoras que sus huecos normales, y se conservan al guardar?
3. ¿Qué llamada RPC del juego sirve para enviar órdenes entre jugadores?
4. ¿Funciona como proxy `dwmapi.dll` u otra de las candidatas?
5. ¿Qué combinaciones de mando deja libres el juego?
