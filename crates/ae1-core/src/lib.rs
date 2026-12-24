//! Ancient Empires (the web and Android edition by Statlex) ported to Rust.
//!
//! The game itself: unit, terrain and building tables, path finding, combat,
//! buildings, turns, the store, the seven campaign missions and the CPU player.
//! No drawing or platform code. Behaviour follows the original JavaScript
//! (`www/js/app`) line by line, including its quirks; `scripts/js-reference`
//! runs the original beside this crate to check that CPU games match.

pub mod battle;
pub mod cpu;
pub mod data;
pub mod map;
pub mod missions;
pub mod path;

pub use battle::{Battle, Color, Player, PlayerKind};
pub use data::{BuildingKind, Terrain, UnitKind};
pub use map::MapDef;
pub use path::Xy;
