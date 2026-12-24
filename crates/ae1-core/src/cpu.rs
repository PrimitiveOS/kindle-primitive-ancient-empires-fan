//! The CPU player (`cpu.js`): it buys a unit, then for one unit at a time
//! rates every square it can reach and every action there, and plays the best.
//!
//! The quirks stay: the rating adds its terms in the order the scenario's keys
//! were written; an attack scenario keeps the previous enemy's answer damage
//! when the next enemy cannot answer; the grave search looks at the first
//! square of the wizard's path only (`every` stops on an undefined result).

use std::collections::HashMap;

use ae2_core::jsort::js_sort;

use crate::battle::{Battle, OFF};
use crate::data::{Action, BuildingKind, UnitKind};
use crate::path::Xy;

#[derive(Clone, Debug, PartialEq)]
pub enum ScenarioKind {
    None,
    Attack { enemy: u32, enemy_player: i32 },
    GetBuilding(BuildingKind),
    UpBones(Xy),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scenario {
    pub x: i32,
    pub y: i32,
    pub kind: ScenarioKind,
    pub rate: f64,
}

/// `rateCost.q`
const Q_RECEIVE: f64 = -0.5;
const Q_GIVEN: f64 = 2.0;
const Q_RESPONSE: f64 = -0.5;
const Q_PLACE_ARMOR: f64 = 0.5;
const Q_NEAREST: f64 = -1.5;
const WITH_BUILDING: f64 = 2.0;
const BIG: f64 = 100.0;
const UP_BONES: f64 = 10.0;

struct Facts<'a> {
    receive: f64,
    given: f64,
    response: f64,
    with_building: f64,
    place_armor: f64,
    nearest: (Option<BuildingKind>, f64),
    denied: bool,
    enemy_reaches: Option<bool>,
    unit: UnitKind,
    enemies: usize,
    _p: std::marker::PhantomData<&'a ()>,
}

/// `Scenario.rate`
fn rate(kind: &ScenarioKind, f: &Facts) -> f64 {
    let mut rate = 0.0;
    match kind {
        ScenarioKind::GetBuilding(b) => rate += if *b == BuildingKind::Castle { 15.0 } else { 10.0 },
        ScenarioKind::UpBones(_) => rate += UP_BONES,
        _ => {}
    }
    rate += f.receive * Q_RECEIVE;
    rate += f.given * Q_GIVEN;
    rate += f.response * Q_RESPONSE;
    let mut value = f.with_building;
    match f.enemy_reaches {
        None => value = 0.0,
        Some(false) => value /= 2.0,
        Some(true) => {}
    }
    rate += if value != 0.0 && !value.is_nan() { WITH_BUILDING } else { 0.0 };
    rate += f.place_armor * Q_PLACE_ARMOR;
    let types = f.unit.info().buildings.unwrap_or(&[]);
    let castle = types.contains(&BuildingKind::Castle);
    let (target, length) = f.nearest;
    if !types.is_empty() && !castle {
        if target == Some(BuildingKind::Castle) {
            rate += length * Q_NEAREST * 0.5;
        } else {
            rate += length * Q_NEAREST;
        }
    } else if f.enemies == 0 && !castle {
        rate += -length * Q_NEAREST * BIG;
    } else {
        rate += length * Q_NEAREST;
    }
    if f.denied {
        rate = f64::NEG_INFINITY;
    }
    rate
}

/// `cpu.run()`
pub fn run(b: &mut Battle) {
    if let Some(trace) = &b.trace {
        let line = b.snapshot("run");
        let mut t = trace.clone();
        t.push(line);
        b.trace = Some(t);
    }
    let pid = b.active_player().id;
    buy_units(b, pid);
    let get_building = available_get_building(b, pid);
    let get_grave = available_get_grave(b, pid);
    let enemy_actions = enemy_available_actions(b, pid);

    let mut mine: Vec<u32> = b.units.values().filter(|u| u.player_id == pid).map(|u| u.id).collect();
    if !get_building.is_empty() {
        let kind = |id: &u32| b.units[id].kind;
        let others: Vec<u32> = mine.iter().copied().filter(|i| !matches!(kind(i), UnitKind::Knight | UnitKind::Soldier)).collect();
        let soldiers: Vec<u32> = mine.iter().copied().filter(|i| kind(i) == UnitKind::Soldier).collect();
        let knights: Vec<u32> = mine.iter().copied().filter(|i| kind(i) == UnitKind::Knight).collect();
        mine = others.into_iter().chain(soldiers).chain(knights).collect();
    }
    if !get_grave.is_empty() {
        let raises = |id: &u32| b.units[id].kind.actions().contains(&Action::UpBones);
        js_sort(&mut mine, |a, _| if raises(a) { f64::NEG_INFINITY } else { f64::INFINITY });
    }
    let Some(id) = mine.iter().copied().find(|i| !b.units[i].is_end_turn()) else {
        b.schedule_cpu_end_turn();
        return;
    };

    b.events.push(crate::battle::Event::Focus(b.units[&id].xy()));
    if b.game_over_detect() {
        return;
    }
    let kind = b.units[&id].kind;
    let denied: HashMap<(i32, i32), bool> = get_building
        .iter()
        .map(|xy| {
            let bk = b.buildings[b.building_at(*xy).expect("building")].kind;
            ((xy.x, xy.y), !kind.can_occupy(bk))
        })
        .collect();
    let enemies: Vec<u32> = b.units.values().filter(|u| u.player_id != pid).map(|u| u.id).collect();
    let start = b.units[&id].xy();
    let mut path = b.available_path(id);
    path.push(start);
    let mut actions = vec![None];
    actions.extend(kind.actions().into_iter().map(Some));

    let mut scenarios: Vec<Scenario> = Vec::new();
    for xy in &path {
        for action in &actions {
            {
                let u = b.units.get_mut(&id).expect("unit");
                u.x = xy.x;
                u.y = xy.y;
            }
            let with_building = b.def_by_building(*xy);
            let place_armor = if with_building != 0.0 { with_building } else { b.def_by_terrain(id) };
            let (target, length, _) = b.nearest_no_player_building(id);
            let nearest = (target.map(|i| b.buildings[i].kind), length);
            let mut receive = 0.0;
            for e in &enemies {
                if b.units_under_attack(*e).contains(&id) {
                    receive += b.available_given_damage(*e, id, 0.0);
                }
            }
            let facts = |given: f64, response: f64| Facts {
                receive,
                given,
                response,
                with_building,
                place_armor,
                nearest,
                denied: denied.get(&(xy.x, xy.y)).copied().unwrap_or(false),
                enemy_reaches: enemy_actions.get(&(xy.x, xy.y)).copied(),
                unit: kind,
                enemies: enemies.len(),
                _p: std::marker::PhantomData,
            };
            let mut push = |kind: ScenarioKind, given: f64, response: f64| {
                let r = rate(&kind, &facts(given, response));
                scenarios.push(Scenario { x: xy.x, y: xy.y, kind, rate: r });
            };
            match action {
                None => push(ScenarioKind::None, 0.0, 0.0),
                Some(Action::Attack) => {
                    let mut response = 0.0;
                    for enemy in b.units_under_attack(id) {
                        if kind != UnitKind::Catapult || *xy == start {
                            let given = b.available_given_damage(id, enemy, 0.0);
                            if b.units_under_attack(enemy).contains(&id) {
                                response = b.available_given_damage(enemy, id, given);
                            }
                            let enemy_player = b.units[&enemy].player_id;
                            push(ScenarioKind::Attack { enemy, enemy_player }, given, response);
                        }
                    }
                }
                Some(Action::GetBuilding) => {
                    if let Some(bi) = b.building_at(*xy) {
                        let bd = &b.buildings[bi];
                        if bd.player_id != Some(pid) && kind.can_occupy(bd.kind) {
                            push(ScenarioKind::GetBuilding(bd.kind), 0.0, 0.0);
                        }
                    }
                }
                Some(Action::UpBones) => {
                    for grave in b.graves_for_up(id) {
                        push(ScenarioKind::UpBones(grave), 0.0, 0.0);
                    }
                }
                Some(Action::Move) => {}
            }
        }
    }
    {
        let u = b.units.get_mut(&id).expect("unit");
        u.x = start.x;
        u.y = start.y;
    }
    js_sort(&mut scenarios, |a, c| c.rate - a.rate);
    if let Some(best) = scenarios.into_iter().next() {
        execute(b, id, best);
    }
}

/// `Scenario.execute`: show the path, then move, then act.
fn execute(b: &mut Battle, id: u32, scenario: Scenario) {
    if b.game_over_detect() {
        return;
    }
    let path = b.available_path(id);
    b.highlight.path = path;
    b.highlight.path_color = Some(b.units[&id].color);
    b.highlight.unit = Some(id);
    b.schedule_cpu_move(id, scenario);
}

pub(crate) fn after_show_path(b: &mut Battle, id: u32, scenario: Scenario) {
    let mut move_delay = 0.0;
    if let Some(u) = b.units.get(&id) {
        if u.x != scenario.x || u.y != scenario.y {
            let to = Xy::new(scenario.x, scenario.y);
            // moveTo
            if !u.was_move() && b.available_path(id).contains(&to) {
                let u = b.units.get_mut(&id).expect("unit");
                let from = u.xy();
                u.flags[0] = Some(true);
                u.x = to.x;
                u.y = to.y;
                b.events.push(crate::battle::Event::Moved(id, from, to));
            }
            b.highlight.path.clear();
            b.highlight.graves.clear();
            b.highlight.attack.clear();
            b.events.push(crate::battle::Event::Focus(to));
            move_delay = b.timers.moving;
        }
    }
    b.schedule_cpu_act(id, scenario, move_delay);
}

pub(crate) fn act(b: &mut Battle, id: u32, scenario: Scenario, move_delay: f64) {
    if b.units.contains_key(&id) {
        match scenario.kind {
            ScenarioKind::None => {}
            ScenarioKind::Attack { enemy, enemy_player } => {
                if b.units.get(&enemy).is_some_and(|e| e.player_id == enemy_player) {
                    b.attack_unit(id, enemy);
                }
                b.highlight.attack.clear();
            }
            ScenarioKind::GetBuilding(_) => {
                b.get_building(id);
                b.highlight.get_building = None;
            }
            ScenarioKind::UpBones(grave) => b.up_bones(id, grave),
        }
        if let Some(u) = b.units.get_mut(&id) {
            u.set_end_turn();
        }
        b.wisp_action();
        b.ended.insert(id);
    }
    let action_delay = b.timers.action;
    b.schedule_cpu_run(move_delay + action_delay);
}

/// `getAvailableGetBuilding`: buildings some unit of the player could take this turn.
fn available_get_building(b: &mut Battle, pid: i32) -> Vec<Xy> {
    let mine: Vec<u32> = b.units.values().filter(|u| u.player_id == pid).map(|u| u.id).collect();
    let mut can: Vec<u32> = mine.iter().copied().filter(|i| b.units[i].kind.info().buildings.is_some()).collect();
    let saved: Vec<(u32, i32, i32)> = mine.iter().map(|i| (*i, b.units[i].x, b.units[i].y)).collect();
    for id in &mine {
        let u = b.units.get_mut(id).expect("unit");
        if !u.is_end_turn() {
            u.x = OFF;
            u.y = OFF;
        }
    }
    let types = |id: &u32| b.units[id].kind.info().buildings.map_or(0, <[BuildingKind]>::len) as f64;
    js_sort(&mut can, |a, _| types(a));
    let mut found: Vec<Xy> = Vec::new();
    for id in &can {
        let (_, x, y) = saved.iter().find(|s| s.0 == *id).copied().expect("saved");
        {
            let u = b.units.get_mut(id).expect("unit");
            u.x = x;
            u.y = y;
        }
        let kind = b.units[id].kind;
        for xy in b.available_path(*id) {
            if let Some(bi) = b.building_at(xy) {
                let bd = &b.buildings[bi];
                if bd.player_id != Some(pid) && kind.can_occupy(bd.kind) && !found.contains(&xy) {
                    found.push(xy);
                }
            }
        }
    }
    for (id, x, y) in saved {
        let u = b.units.get_mut(&id).expect("unit");
        u.x = x;
        u.y = y;
    }
    found
}

/// `getAvailableGetGrave`
fn available_get_grave(b: &mut Battle, pid: i32) -> Vec<Xy> {
    let wizards: Vec<u32> = b
        .units
        .values()
        .filter(|u| u.player_id == pid && u.kind.actions().contains(&Action::UpBones))
        .map(|u| u.id)
        .collect();
    let mut found = Vec::new();
    for id in wizards {
        let start = b.units[&id].xy();
        let mut squares = b.available_path(id);
        squares.push(start);
        // `.every(fn)` with a callback that returns nothing stops after the first square
        if let Some(first) = squares.first().copied() {
            {
                let u = b.units.get_mut(&id).expect("unit");
                u.x = first.x;
                u.y = first.y;
            }
            found.extend(b.graves_for_up(id));
        }
        let u = b.units.get_mut(&id).expect("unit");
        u.x = start.x;
        u.y = start.y;
    }
    found
}

/// `getEnemyAvailableActions`: squares enemies can reach; `true` where they could take the building.
fn enemy_available_actions(b: &Battle, pid: i32) -> HashMap<(i32, i32), bool> {
    let mut map = HashMap::new();
    for e in b.units.values().filter(|u| u.player_id != pid) {
        for xy in b.available_path(e.id) {
            let takes = b.building_at(xy).is_some_and(|bi| e.kind.can_occupy(b.buildings[bi].kind));
            map.insert((xy.x, xy.y), takes);
        }
    }
    map
}

/// `buyUnits`: keep the army near 3 soldiers : 2 archers : 1 wizard : 1 catapult.
fn buy_units(b: &mut Battle, pid: i32) {
    const LIST: [(UnitKind, f64); 4] =
        [(UnitKind::Soldier, 3.0 / 7.0), (UnitKind::Archer, 2.0 / 7.0), (UnitKind::Wizard, 1.0 / 7.0), (UnitKind::Catapult, 1.0 / 7.0)];
    let mut points = [0.0f64; 4];
    let mut all = 0.0;
    let mut enemies = 0;
    for u in b.units.values() {
        if u.player_id == pid {
            if let Some(i) = LIST.iter().position(|(k, _)| *k == u.kind) {
                points[i] += u.health;
                all += u.health;
            }
        } else {
            enemies += 1;
        }
    }
    let mut kind = LIST
        .iter()
        .enumerate()
        .find(|(i, (_, percent))| {
            // NaN (no units yet) is never enough, as in the original
            let enough = (points[*i] / all) / percent > 0.93;
            !enough
        })
        .map_or(UnitKind::Archer, |(_, (k, _))| *k);
    let mut castles: Vec<Xy> =
        b.buildings.iter().filter(|bd| bd.kind == BuildingKind::Castle && bd.player_id == Some(pid)).map(|bd| bd.xy()).collect();
    let rng = &mut b.rng;
    js_sort(&mut castles, |_, _| rng.random() - 0.5);
    let Some(castle) = castles.first().copied() else { return };
    if enemies == 0 {
        kind = UnitKind::Knight;
    }
    if b.players[b.active].gold >= kind.info().cost {
        b.buy_cpu(kind, castle);
    }
}
