//! The TimSort port must order arrays exactly as V8 does, including under the
//! random and inconsistent comparators the original game uses.
//! Fixture: scripts/js-reference/sort-fixture.mjs

use ae2_core::jsort::js_sort;
use ae2_core::rng::{Mulberry32, Random};
use serde_json::Value;

#[derive(Clone)]
struct Item {
    i: u32,
    v: f64,
}

fn fnv(indices: &[u32]) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for &i in indices {
        h ^= i & 0xffff;
        h = h.wrapping_mul(0x0100_0193);
        h ^= i >> 16;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

#[test]
fn matches_v8_array_sort() {
    let fixture: Value = serde_json::from_str(include_str!("fixtures/v8-sort.json")).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() > 200);
    for case in cases {
        let mode = case["mode"].as_str().unwrap();
        let n = case["n"].as_u64().unwrap() as u32;
        let seed = case["seed"].as_u64().unwrap() as u32;
        let mut rng = Mulberry32::new(seed);
        let mut items: Vec<Item> = (0..n)
            .map(|i| {
                let r = rng.random();
                let mut v = (rng.random() * 9.0).floor();
                if r < 0.05 {
                    v = f64::NAN;
                } else if r < 0.1 {
                    v = f64::INFINITY;
                } else if r < 0.15 {
                    v = f64::NEG_INFINITY;
                }
                Item { i, v }
            })
            .collect();
        let mut calls = 0u64;
        match mode {
            "random" => js_sort(&mut items, |_, _| {
                calls += 1;
                0.5 - rng.random()
            }),
            "ternary" => js_sort(&mut items, |_, _| {
                calls += 1;
                (rng.random() * 3.0).floor() - 1.0
            }),
            "values" => js_sort(&mut items, |a, b| {
                calls += 1;
                a.v - b.v
            }),
            other => panic!("unknown mode {other}"),
        }
        let hash = fnv(&items.iter().map(|x| x.i).collect::<Vec<_>>());
        assert_eq!(calls, case["calls"].as_u64().unwrap(), "comparator calls differ: {mode} n={n}");
        assert_eq!(u64::from(hash), case["hash"].as_u64().unwrap(), "order differs: {mode} n={n}");
    }
}
