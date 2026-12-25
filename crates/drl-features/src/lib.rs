//! Los mods, uno por módulo.
//!
//! Para añadir uno: su módulo, que devuelve un `Feature`, y una línea en
//! `registry`. El menú, las órdenes y la red lo recogen solos.

mod ammo;
mod durability;
mod feature;
mod game;
mod gear;
mod godmode;
mod manager;
mod stamina;
mod teleport;
mod zombies;

pub use feature::{Applied, Check, Ctx, Feature, Method, Pick, Reach, Subject};
pub use game::{Bit, Game, Handle, Player, Resolver, Vitals, World};
pub use manager::{ActiveInfo, Board, FeatureInfo, Mods};

/// Todos los mods, en el orden en que se enseñan.
fn registry(resolver: &Resolver) -> Vec<Feature> {
    vec![
        godmode::feature(resolver),
        stamina::feature(resolver),
        durability::feature(resolver),
        ammo::no_reload(resolver),
        ammo::reserve(resolver),
        teleport::bring(resolver),
        teleport::goto(resolver),
        zombies::feature(resolver),
    ]
}
