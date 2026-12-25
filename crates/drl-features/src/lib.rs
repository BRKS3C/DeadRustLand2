//! Los mods, uno por módulo.
//!
//! Para añadir uno: su módulo, que devuelve un `Feature`, y una línea en
//! `registry`. El menú, las órdenes y la red lo recogen solos.

mod feature;
mod game;
mod godmode;
mod manager;
mod teleport;
// Fuera del registro hasta que deje de cerrar el juego (2026-12-25).
#[allow(dead_code)]
mod zombies;

pub use feature::{Applied, Check, Ctx, Feature, Method, Pick, Reach, Subject};
pub use game::{Bit, Game, Handle, Player, Resolver, Vitals, World};
pub use manager::{ActiveInfo, Board, FeatureInfo, Mods};

/// Todos los mods, en el orden en que se enseñan.
fn registry(resolver: &Resolver) -> Vec<Feature> {
    vec![
        godmode::feature(resolver),
        teleport::bring(resolver),
        teleport::goto(resolver),
    ]
}
