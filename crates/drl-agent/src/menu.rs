//! Menú dentro del juego. Provisional hasta la interfaz en Slint.

use std::fs;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use drl_features::{Board, FeatureInfo, Reach};
use drl_protocol::{Action, Command, MAX_COUNT, MENU_KEY, Order, Target};
use hudhook::imgui::{Condition, Context, Io, ProgressBar, Ui};
use hudhook::windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use hudhook::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MAPVK_VK_TO_CHAR, MapVirtualKeyExW,
};
use hudhook::windows::Win32::UI::WindowsAndMessaging::{
    CURSOR_SHOWING, CURSORINFO, GetCursorInfo, GetWindowThreadProcessId, WM_KEYDOWN,
};
use hudhook::{BeforeWndProc, ImguiRenderLoop, MessageFilter, RenderContext};
use tracing::{info, warn};

use crate::engine_thread::{EngineThread, Request};
use crate::players::{Photo, Player, Roster};
use crate::slint_panel::SlintPanel;
use crate::stats::{Stats, View};
use crate::{game_thread, mods};

/// Cada cuánto se miran las órdenes que llegan de fuera.
const CONTROL_PERIOD: Duration = Duration::from_millis(250);
/// A partir de cuánto se avisa de que la foto de los jugadores es vieja.
const STALE: Duration = Duration::from_secs(2);

pub struct Menu {
    visible: bool,
    /// La tecla del menú se ha pulsado y aún no se ha atendido.
    toggle_pressed: AtomicBool,
    unload_requested: bool,
    show_slint: bool,
    picking: Picking,
    /// Si Windows enseñaba su puntero la última vez que se miró con el menú abierto.
    windows_cursor: Option<bool>,
    control_checked: Instant,
    slint: SlintPanel,
    stats: Stats,
    engine: EngineThread,
}

impl Default for Menu {
    fn default() -> Self {
        Self {
            visible: false,
            toggle_pressed: AtomicBool::new(false),
            unload_requested: false,
            show_slint: true,
            picking: Picking {
                choice: 0,
                count: 1,
            },
            windows_cursor: None,
            control_checked: Instant::now(),
            slint: SlintPanel::default(),
            stats: Stats::default(),
            engine: EngineThread::default(),
        }
    }
}

/// Lo elegido en la lista de un mod con opciones (tipos de zombi).
struct Picking {
    choice: usize,
    count: i32,
}

impl Menu {
    fn run(&mut self, command: Command) {
        info!("orden: {command:?}");
        match command {
            Command::ToggleMenu => self.visible = !self.visible,
            Command::Inspect => self.engine.send(Request::Inspect),
            Command::Dump => self.engine.send(Request::Dump),
            Command::Unload => {
                self.visible = false;
                // Se quita antes del próximo fotograma, con el contexto de imgui
                // a mano para guardar la posición de las ventanas.
                self.unload_requested = true;
            }
            Command::Feature(order) => self.engine.send(Request::Order(order)),
        }
    }

    /// Órdenes que llegan de fuera del juego por el archivo de control.
    fn external_commands(&mut self) {
        if self.control_checked.elapsed() < CONTROL_PERIOD {
            return;
        }
        self.control_checked = Instant::now();
        let path = drl_protocol::control_file();
        let Ok(text) = fs::read_to_string(&path) else {
            return;
        };
        // Si no se puede borrar, no se obedece: se repetiría sin parar.
        if let Err(e) = fs::remove_file(&path) {
            warn!("no pude borrar el archivo de control: {e}");
            return;
        }
        for name in text.split_whitespace() {
            match Command::from_name(name) {
                Some(command) => self.run(command),
                None => warn!("orden desconocida: {name}"),
            }
        }
    }

    /// El menú solo dibuja su puntero si Windows no está enseñando ya el suyo:
    /// si no, se ven dos flechas.
    fn needs_own_cursor(&mut self) -> bool {
        if !self.visible {
            self.windows_cursor = None;
            return false;
        }
        let shown = windows_cursor_visible();
        if self.windows_cursor != Some(shown) {
            self.windows_cursor = Some(shown);
            let state = if shown { "visible" } else { "oculto" };
            info!("puntero de Windows: {state}");
        }
        !shown
    }

    /// Traduce la entrada del jugador a órdenes. El mando se añadirá aquí.
    fn pressed(&self) -> Option<Command> {
        self.toggle_pressed
            .swap(false, Ordering::Relaxed)
            .then_some(Command::ToggleMenu)
    }
}

/// Carácter que escribe una tecla, sin modificadores, en la distribución que
/// tenga activa la ventana del juego.
fn key_char(window: HWND, virtual_key: u32) -> Option<char> {
    // SAFETY: las tres funciones solo consultan el estado del teclado.
    let code = unsafe {
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(window, None));
        MapVirtualKeyExW(virtual_key, MAPVK_VK_TO_CHAR, Some(layout))
    };
    // El bit alto marca las teclas muertas (por ejemplo, en US internacional).
    char::from_u32(code & 0x7FFF_FFFF)
}

/// El juego enseña el puntero de Windows en sus menús y lo oculta en partida.
fn windows_cursor_visible() -> bool {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: solo escribe en `info`, que declara su tamaño.
    let read = unsafe { GetCursorInfo(&mut info) }.is_ok();
    read && info.flags.0 & CURSOR_SHOWING.0 != 0 && !info.hCursor.is_invalid()
}

impl ImguiRenderLoop for Menu {
    fn initialize<'a>(&'a mut self, ctx: &mut Context, render: &'a mut dyn RenderContext) {
        // Sin esto imgui escribe `imgui.ini` en la carpeta del juego. La posición
        // de las ventanas se guarda en la carpeta del mod.
        ctx.set_ini_filename(None);
        if let Ok(layout) = fs::read_to_string(drl_protocol::menu_layout()) {
            ctx.load_ini_settings(&layout);
        }
        // Una orden que quedó sin atender no es para esta carga.
        let _ = fs::remove_file(drl_protocol::control_file());
        self.slint.initialize(ctx.io().display_size[1], render);
        info!("overlay DirectX 12 listo");
        self.engine.start();
    }

    fn before_render<'a>(&'a mut self, ctx: &mut Context, render: &'a mut dyn RenderContext) {
        self.external_commands();
        ctx.io_mut().mouse_draw_cursor = self.needs_own_cursor();

        // imgui avisa unos segundos después de mover una ventana.
        if self.unload_requested || ctx.io().want_save_ini_settings {
            save_layout(ctx);
        }
        if self.unload_requested {
            // Ningún hilo nuestro puede seguir vivo cuando la DLL salga, ni el
            // juego dentro de nuestro código. El del motor es quien engancha,
            // así que se para antes de desenganchar.
            self.slint.stop();
            self.engine.stop();
            // Los mods se deshacen en el hilo del juego, con el gancho puesto.
            if mods::shut_down() && game_thread::release() {
                hudhook::eject();
            }
            return;
        }
        let show_slint = self.visible && self.show_slint;
        self.slint.update(show_slint, render, &mut self.stats);
    }

    fn before_wnd_proc(
        &self,
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> BeforeWndProc {
        // El bit 30 indica que la tecla ya estaba pulsada (autorrepetición).
        let first_press = message == WM_KEYDOWN && lparam.0 & (1 << 30) == 0;
        if first_press && key_char(window, wparam.0 as u32) == Some(MENU_KEY) {
            self.toggle_pressed.store(true, Ordering::Relaxed);
        }
        self.slint.key_message(message, wparam.0);
        BeforeWndProc::Continue
    }

    fn render(&mut self, ui: &mut Ui) {
        let mut command = self.pressed();

        if self.visible {
            ui.window("DeadRustLand2")
                .position([40.0, 40.0], Condition::FirstUseEver)
                .always_auto_resize(true)
                .build(|| {
                    ui.text(format!("Versión {}", drl_protocol::VERSION));
                    ui.text(format!("Tecla {MENU_KEY} : abrir y cerrar el menú"));
                    ui.separator();
                    let roster = self.engine.roster();
                    if let Some(order) = draw_players(ui, roster, &mut self.picking) {
                        command = Some(Command::Feature(order));
                    }
                    ui.separator();
                    ui.checkbox("Panel de prueba en Slint", &mut self.show_slint);
                    if ui.button("Anotar objetos en el log") {
                        command = Some(Command::Inspect);
                    }
                    if ui.button("Volcar clases a dumps/") {
                        command = Some(Command::Dump);
                    }
                    if ui.button("Quitar el mod") {
                        command = Some(Command::Unload);
                    }
                });
            if self.show_slint {
                self.slint.draw(ui);
            }
        }

        if let Some(command) = command {
            self.run(command);
        }
        self.engine.roster().watch(self.visible);

        let view = match (self.visible, self.show_slint) {
            (false, _) => View::Closed,
            (true, false) => View::Menu,
            (true, true) => View::MenuAndSlint,
        };
        if let Some(summary) = self.stats.frame(view) {
            self.slint.set_status(summary);
        }
    }

    fn message_filter(&self, _: &Io) -> MessageFilter {
        // Con el menú abierto, el juego no recibe teclado ni ratón.
        if self.visible {
            MessageFilter::InputAll
        } else {
            MessageFilter::empty()
        }
    }
}

/// La lista de jugadores, con la vida y los mods de cada uno. Devuelve lo que se
/// haya pedido.
fn draw_players(ui: &Ui, roster: &Roster, picking: &mut Picking) -> Option<Order> {
    let board = mods::board();
    let mut order = None;
    ui.text("Jugadores");
    match &*roster.photo() {
        Photo::Pending => ui.text_disabled("buscando..."),
        Photo::Failed(reason) => ui.text_disabled(reason),
        Photo::Taken { players, host, at } => {
            ui.text_disabled(if *host {
                "Mandas tú (host o solo)"
            } else {
                "Manda otro (eres invitado)"
            });
            for player in players {
                ui.separator();
                let _id = ui.push_id_int(player.id);
                draw_player(ui, player);
                if let Some(board) = &board {
                    order = draw_mods(ui, player, board, picking).or(order);
                }
            }
            let age = at.elapsed();
            if age > STALE {
                ui.text_disabled(format!("sin actualizar desde hace {} s", age.as_secs()));
            }
        }
    }
    order
}

fn draw_player(ui: &Ui, player: &Player) {
    let you = if player.local { " (tú)" } else { "" };
    ui.text(format!("{}{you}", player.name));
    let Some(vitals) = &player.vitals else {
        ui.text_disabled("sin personaje");
        return;
    };
    let dead = if vitals.dead { " - muerto" } else { "" };
    let text = format!(
        "{:.0} / {:.0} ({:.0} %){dead}",
        vitals.health.ceil(),
        vitals.max_health,
        vitals.fraction * 100.0,
    );
    ProgressBar::new(vitals.fraction)
        .size([260.0, 0.0])
        .overlay_text(text)
        .build(ui);
}

/// Una casilla por mod y, con él puesto, su estado y el método.
fn draw_mods(ui: &Ui, player: &Player, board: &Board, picking: &mut Picking) -> Option<Order> {
    let target = if player.local {
        Target::Me
    } else {
        Target::Player(player.id)
    };
    let fits = |feature: &&FeatureInfo| !(player.local && feature.reach == Reach::Others);
    let mut order = None;
    for feature in board.features.iter().filter(fits) {
        let ask = |action| Order {
            feature: feature.id.to_owned(),
            target,
            action,
        };
        let active = board
            .active
            .iter()
            .find(|a| a.id == feature.id && a.target == target);
        let _id = ui.push_id(feature.id);
        if feature.choices.is_empty() {
            let mut on = active.is_some();
            if ui.checkbox(feature.label, &mut on) {
                order = Some(ask(if on { Action::On } else { Action::Off }));
            }
        } else {
            ui.text(feature.label);
            ui.set_next_item_width(260.0);
            picking.choice = picking.choice.min(feature.choices.len() - 1);
            ui.combo_simple_string("##choice", &mut picking.choice, &feature.choices);
            ui.set_next_item_width(120.0);
            ui.slider("##count", 1, i32::from(MAX_COUNT), &mut picking.count);
            ui.same_line();
            if ui.button("Invocar") {
                order = Some(ask(Action::Pick {
                    choice: feature.choices[picking.choice].clone(),
                    count: picking.count as u8,
                }));
            }
            if active.is_some() {
                ui.same_line();
                if ui.button("Borrar") {
                    order = Some(ask(Action::Off));
                }
            }
        }
        let failure = board
            .failures
            .iter()
            .find(|(id, who, _)| *id == feature.id && *who == target);
        if let Some((_, _, why)) = failure {
            ui.text_disabled(why);
        }
        let Some(active) = active else {
            continue;
        };
        // La primera opción deja que elija solo.
        let mut items = vec![format!("auto: {}", feature.methods[active.method])];
        items.extend(feature.methods.iter().map(|name| (*name).to_owned()));
        let mut chosen = if active.forced { active.method + 1 } else { 0 };
        ui.set_next_item_width(260.0);
        if ui.combo_simple_string("##method", &mut chosen, &items) {
            order = Some(ask(Action::Force(chosen.checked_sub(1))));
        }
        ui.text_disabled(&active.state);
    }
    order
}

fn save_layout(ctx: &mut Context) {
    let mut layout = String::new();
    ctx.save_ini_settings(&mut layout);
    ctx.io_mut().want_save_ini_settings = false;
    if let Err(e) = fs::write(drl_protocol::menu_layout(), layout) {
        warn!("no pude guardar la posición del menú: {e}");
    }
}
