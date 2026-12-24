//! Play a CPU-only battle and print the state snapshots the parity harness compares.
//!
//! Reads options as JSON on standard input:
//! `{ "mapPath", "jsMapKey", "seed", "difficulty", "money", "unitLimit", "maxTurns",
//!    "players": [{ "id", "teamNumber", "type", "color" }] }`
//! and prints `{ "trace": [...] }`.

use std::io::Read;

use ae2_core::battle::{BattleArgs, Difficulty, PlayerKind, PlayerSetup, Settings};
use ae2_core::rng::Mulberry32;
use ae2_core::{Battle, Color, MapDef};
use serde_json::{json, Value};

fn main() {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).expect("read options");
    let opts: Value = serde_json::from_str(&input).expect("options JSON");

    let map = MapDef::load(std::path::Path::new(opts["mapPath"].as_str().expect("mapPath"))).expect("map");
    let players = opts["players"]
        .as_array()
        .expect("players")
        .iter()
        .map(|p| PlayerSetup {
            id: p["id"].as_i64().unwrap() as i32,
            team_number: p["teamNumber"].as_i64().unwrap() as i32,
            kind: match p["type"].as_str().unwrap() {
                "player" => PlayerKind::Player,
                "cpu" => PlayerKind::Cpu,
                _ => PlayerKind::None,
            },
            color: serde_json::from_value::<Color>(p["color"].clone()).unwrap(),
        })
        .collect();
    let args = BattleArgs {
        js_map_key: opts["jsMapKey"].as_str().unwrap_or("").into(),
        money: opts["money"].as_i64().unwrap_or(500),
        unit_limit: opts["unitLimit"].as_u64().unwrap_or(25) as u32,
        players,
    };
    let difficulty: Difficulty = serde_json::from_value(opts["difficulty"].clone()).unwrap_or(Difficulty::Hard);
    let settings = Settings { difficulty, confirm_move: false, confirm_attack: false, auto_save: false };
    let seed = opts["seed"].as_u64().unwrap_or(1) as u32;
    let max_turns = opts["maxTurns"].as_u64().unwrap_or(20);

    let mut battle = Battle::new_with_trace(map, args, settings, Box::new(Mulberry32::new(seed)), true);
    let mut steps = 0u64;
    loop {
        let trace = battle.trace.as_ref().unwrap();
        if let Some(end) = trace.iter().position(|s| s["at"] == "newTurn" && s["turnCount"].as_u64().unwrap_or(0) >= max_turns) {
            battle.trace.as_mut().unwrap().truncate(end + 1);
            break;
        }
        if !battle.cpu_to_move() || steps > 1_000_000 {
            break;
        }
        let step = battle.cpu_step();
        if battle.is_end_game && matches!(step, ae2_core::CpuStep::Acted { .. }) {
            // The original still schedules the next turnUnit, which records the end state and stops.
            battle.cpu_step();
            break;
        }
        battle.events.clear();
        steps += 1;
    }
    println!("{}", json!({ "trace": battle.trace.take().unwrap() }));
}
