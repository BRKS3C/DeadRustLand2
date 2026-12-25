# Plan de DeadRustLand2

## Objetivo

Un mod en Rust que, con el juego abierto, haga todo lo que hace [di2save](https://steffenl.com/projects/dead-island-2-save-editor) con el juego cerrado, más ayudas y trolleos para jugar con amigos.

## Arquitectura

```
crates/
  drl-protocol/   Comandos y respuestas. Lo comparten overlay, panel externo y red.
  drl-engine/     Unreal 4.25: firmas, FNamePool, GUObjectArray, reflexión, ProcessEvent, hooks.
  drl-features/   Los mods, uno por módulo.
  drl-ui/         Interfaz en Slint, compartida por el agente y el launcher.
  drl-agent/      DLL que se carga en el juego: overlay, cola del hilo del juego, red.
  drl-save/       Leer y editar partidas con el juego cerrado.
  drl-launcher/   .exe: encuentra el juego, carga el mod y sirve de panel externo.
prompts/          Prompts del proyecto.
```

```
 Overlay en el juego ─┐
 Panel externo ───────┼─> Comando ─> cola ─> hilo del juego ─> mod ─> método ─> motor
 Amigo por red ───────┘
```

Todo entra como el mismo `Comando`. Por eso un mod nuevo funciona a la vez en el menú, en el panel y en remoto.

### Cómo se define un mod

```rust
trait Feature {
    fn id(&self) -> &'static str;
    fn methods(&mut self) -> &mut [Box<dyn Method>]; // en orden de preferencia
}

trait Method {
    fn apply(&mut self, ctx: &mut Ctx, target: PlayerId) -> Result<()>;
    fn verify(&self, ctx: &Ctx, target: PlayerId) -> bool;
    fn tick(&mut self, ctx: &mut Ctx, target: PlayerId) {}
    fn revert(&mut self, ctx: &mut Ctx, target: PlayerId);
}
```

Es un boceto; se ajusta en la fase 3. El menú muestra qué método está activo y deja forzar otro a mano.

Ejemplo, godmode: (1) marcar el personaje como que no puede recibir daño; (2) bloquear con un hook la función de daño; (3) rellenar la vida en cada tick.

### Formas de cargar el mod

1. **DLL proxy** junto al ejecutable del juego: se copia una vez y carga solo. Es lo cómodo para los amigos.
2. **Inyector** en `drl-launcher`: con el juego ya abierto.

## Interfaz

Con **Slint**. Muy moderna y bastante automática.

- **Varios modelos** intercambiables desde el propio programa. Se proponen con bocetos antes de construir el menú de los mods (al empezar la fase 3). Las pantallas solo emiten `Comando` y leen estado, así que cambiar de modelo no toca la lógica.
- **Automática** (propuesta): encuentra sola el juego y la partida, carga el mod y copia la partida antes de tocarla.
- **Recuerda la posición:** la ventana del menú sale donde la dejó el usuario, también al volver a cargar el mod.
- **Dentro del juego** (sin comprobar): Slint no dibuja sobre el DX12 del juego por sí solo. Se probará a dibujarlo por software en una textura, mostrarla con hudhook y reenviarle ratón, teclado y mando. Si no va, el menú del juego se queda en imgui y Slint solo en el programa.
- **Licencia:** la [royalty-free de Slint](https://slint.dev/agreements/slint-royalty-free-license.pdf) es gratis en escritorio si se muestra que se usa Slint (widget `AboutSlint` o insignia). La otra opción gratuita es GPLv3.

## Mando

- Abrir y cerrar el menú: combinación de botones mantenida, elegida tras comprobar que el juego no la usa.
- Navegar: cruceta o stick, A acepta, B vuelve, LB/RB cambian de pestaña.
- Atajos: un botón modificador mantenido más otro, configurables desde el menú, con aviso en pantalla.
- Con el menú abierto, el juego no recibe las pulsaciones.
- Teclado y mando lanzan las mismas acciones; nada va atado a una tecla.
- Sin comprobar: que leer XInput baste, también con mandos de PlayStation a través de Steam Input.

## Cooperativo: qué se puede prometer

En Unreal manda el PC del host. Eso marca el límite:

| Situación | Alcance | Cómo |
|---|---|---|
| Tú eres el host | Sobre ti y sobre tus amigos, sin que instalen nada | Lo que dependa del PC del cliente (su movimiento, su inventario) hay que comprobarlo mod por mod |
| Tu amigo es host **y tiene el mod** | Todo | Le envías órdenes y se ejecutan en su PC. Él te acepta una vez |
| Tu amigo es host **sin el mod** | Solo lo que el juego deje decidir a tu PC. **Sin garantías** | Se investiga mod por mod en la fase 5 |

Para que funcione siempre aunque el host sea otro, la vía segura es que tenga el mod.

En cada mod se elige a quién se aplica: a ti, a un amigo, a varios o a todos.

Para enviar órdenes entre PCs, dos vías:

1. **Por la propia conexión del juego** (aprovechando una llamada RPC). No hay que abrir puertos. Sin comprobar.
2. **Conexión directa** en LAN o VPN (Tailscale, Radmin VPN).

Ambas usan un código de sala, para que solo quien tú quieras pueda mandarte cosas.

## Fases

| # | Fase | Contenido | Hecho cuando |
|---|---|---|---|
| 0 | Planificación | Investigación y documentos | ✅ |
| 1 | Cargar el mod | Workspace, DLL, inyector, log, overlay DX12, prueba de Slint | Una tecla abre el menú dentro del juego y sigue ahí al cargar un nivel |
| 2 | Hablar con el motor | Firmas, nombres, objetos, reflexión, ProcessEvent, cola del hilo del juego, volcador | El menú muestra la lista de jugadores y su vida real |
| 3 | Mods básicos e interfaz | Godmode, noclip, munición, sin recarga, stamina, durabilidad, velocidad; modelos de interfaz y mando | Funcionan en solitario y como host, con teclado y con mando, y se pueden apagar |
| 4 | Objetos y progreso en vivo | Lo de di2save, sin cerrar el juego | Un arma con las mejoras elegidas aparece en el inventario o en el suelo y sigue tras reiniciar |
| 5 | Cooperativo | Elegir jugador, permisos, envío de órdenes | Ayudas a un amigo que es host |
| 6 | Trolleo | Lista de abajo | Se ven en la pantalla del amigo |
| 7 | Editor con el juego cerrado | `drl-save` | Desempaquetar y empaquetar sin cambios da una partida que carga igual; las ediciones se ven en el juego |
| 8 | Publicar | README, licencia, releases, guía para amigos | Un amigo lo instala siguiendo solo la guía |

La fase 7 no depende de la 3 a la 6: se puede adelantar en cuanto haya una partida guardada.

## Paridad con di2save

| Función | En vivo (fase 4) | Juego cerrado (fase 7) |
|---|---|---|
| Ver perfiles (slayers) y NG+ | ☐ | ☐ |
| XP y nivel máximos | ☐ | ☐ |
| Añadir objetos: tipo, rareza, nivel, seed, cantidad | ☐ | ☐ |
| Clonar, ver y borrar objetos | ☐ | ☐ |
| Editar cantidad, seed, rareza, nivel, durabilidad | ☐ | ☐ |
| Añadir y quitar mejoras de arma (mods y perks) | ☐ | ☐ |
| Stash normal y de NG+ | ☐ | ☐ |
| Desbloquear planos | ☐ | ☐ |
| Desbloquear curveballs | ☐ | ☐ |
| Habilidades y coleccionables (los anuncia su portada; su manual no los documenta) | ☐ | ☐ |
| Lista de objetos y mejoras conocidos | ☐ sacada del propio juego | ☐ |
| Desempaquetar y empaquetar el `.sav` | no aplica | ☐ |
| **Extra:** soltar objetos en el suelo | ☐ | no aplica |

La fase 7 hace siempre copia de seguridad antes de escribir.

### Estudio de di2save (antes de las fases 4 y 7)

Con `prompts/02-di2save/`: leer su manual (comandos y opciones), descargarlo fuera del repo, mirar qué trae y cómo está organizado, y replicar sus funciones (mejoras de armas, etc.) en nuestra tool.

Se replican las **funciones**, no sus archivos: es de código cerrado y sin licencia, y este repo es público. Los datos se sacan del juego; sus listas solo sirven para comprobar que no nos falta nada.

## Catálogo de mods

**Ayudas:** godmode, noclip y vuelo, munición infinita, sin recarga, stamina infinita, armas irrompibles, furia infinita, curveballs sin espera, velocidad y salto, multiplicador de daño, teletransporte, revivir, matar zombis cercanos, dinero e ingredientes.

**Trolleo:** lanzar por los aires, teletransportar, invocar una horda encima, congelar, gravedad lunar, cambiar de tamaño, cámara lenta a un jugador.

Los trolleos son reversibles por defecto y no tocan la partida guardada.

## GitHub

Todo cambio se sube a GitHub en cuanto está hecho (commit y push), al repositorio público. No se sube nada de la lista "Repositorio público" de `CLAUDE.md`, ni los `.exe`/`.dll` (irán en las releases, fase 8).

## Riesgos

- Una actualización del juego puede romper firmas. Por eso casi todo se busca por nombre.
- El juego usa un Unreal 4.25 modificado: no vale asumir los offsets estándar.
- Windows Defender puede marcar el inyector o la DLL como falso positivo.
- El formato de la partida no está documentado; hay que descifrarlo con partidas propias.

## Decisiones pendientes

- Licencia del repositorio (propuesta: MIT).
- Combinación de mando para abrir el menú.
- Modelo de interfaz por defecto.
