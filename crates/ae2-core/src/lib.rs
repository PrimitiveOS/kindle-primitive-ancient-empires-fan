//! Ancient Empires II (web and Android edition by webbestmaster) ported to Rust.
//!
//! This crate holds the game itself: unit and terrain tables, path finding,
//! combat, buildings, turn flow, mission scripts, the CPU player and save data.
//! It has no rendering or platform code. A front end drives a [`battle::Battle`]
//! by forwarding taps on map squares, store purchases and end-turn requests,
//! steps the CPU player, and presents the [`battle::Event`]s the battle emits.
//!
//! Behaviour follows the original JavaScript (`www/js/app/model`, `cpu`) line by
//! line, including its quirks, so the same random sequence produces the same game.
//! `scripts/js-reference` runs the original code beside this crate to check that.

pub mod battle;
pub mod cpu;
pub mod data;
pub mod jsort;
pub mod map;
pub mod path;
pub mod rng;

pub use battle::{Action, Battle, BattleArgs, Difficulty, Event, PlayerKind, PlayerSetup, Settings};
pub use cpu::CpuStep;
pub use data::{BuildingType, Color, TerrainType, UnitType};
pub use map::{MapDef, MapType, Xy};
