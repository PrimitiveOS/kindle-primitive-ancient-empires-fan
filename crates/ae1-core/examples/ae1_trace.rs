//! Play a CPU-only skirmish and print a snapshot at every `cpu.run` call, for
//! `scripts/js-reference/ae1-parity.mjs`.
//!
//! Usage: `ae1_trace <map.json> <seed> <max-steps>`

use ae1_core::battle::{Battle, Color, Player, PlayerKind};
use ae1_core::MapDef;
use ae2_core::rng::Mulberry32;

fn main() {
    let mut args = std::env::args().skip(1);
    let map = MapDef::load(args.next().expect("map").as_ref()).expect("map file");
    let seed: u32 = args.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    let max: f64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let players = vec![
        Player { id: 0, kind: PlayerKind::Cpu, color: Color::Blue, gold: 300, bought: Vec::new() },
        Player { id: 1, kind: PlayerKind::Cpu, color: Color::Red, gold: 300, bought: Vec::new() },
    ];
    let mut b = Battle::new(map, players, 3, Box::new(Mulberry32::new(seed)));
    b.trace = Some(Vec::new());
    b.start();
    // notifications hide at once, as in the reference: their callbacks run (story, a mission's end)
    let hide = |b: &mut Battle| {
        while !b.notes.is_empty() {
            b.hide_notification();
        }
    };
    hide(&mut b);
    while b.end.is_none() && b.step_count <= max && b.run_timer() {
        hide(&mut b);
    }
    let mut lines = b.trace.take().unwrap_or_default();
    if let Some(end) = &b.end {
        lines.push(serde_json::json!({ "end": end.winner }));
    }
    for l in lines {
        println!("{l}");
    }
}
