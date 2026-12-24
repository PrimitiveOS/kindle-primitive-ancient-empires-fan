//! The CPU player (`cpu/cpu.js`).
//!
//! Each step scores every move, attack, capture, repair and raise of every
//! active unit, picks one and plays it. Reachability maps of enemy units are
//! cached for the whole turn, as in the original, even when later moves make
//! them stale; that affects choices and is kept.

use std::collections::HashMap;

use crate::battle::{Battle, Difficulty, PlayerKind};
use crate::data::{BuildingType, UnitType, DEFAULT_HEALTH};
use crate::jsort::{assort, js_sort};
use crate::map::{path_size, Xy};
use crate::path::{available_path, PathQuery};

pub struct Rates {
    several_buildings: f64,
    low_priority: f64,
    high_priority: f64,
    kill_unit: f64,
    destroy_enemy_building: f64,
    building_castle: f64,
    building_farm: f64,
    q_nearest_non_owned_building: f64,
    q_up_health: f64,
    q_available_receive_damage: f64,
    q_list_occupy_building: f64,
    on_health_up_building: f64,
}

static RATES_HARD: Rates = Rates {
    several_buildings: -20.0,
    low_priority: -1000.0,
    high_priority: 1000.0,
    kill_unit: 40.0,
    destroy_enemy_building: 40.0,
    building_castle: 100.0,
    building_farm: 0.0,
    q_nearest_non_owned_building: -1.0,
    q_up_health: 1.0,
    q_available_receive_damage: -0.1,
    q_list_occupy_building: 50.0,
    on_health_up_building: 10.0,
};

static RATES_NORMAL: Rates = Rates { on_health_up_building: 0.0, ..RATES_HARD };

static RATES_EASY: Rates = Rates {
    several_buildings: 0.0,
    low_priority: -1000.0,
    high_priority: 1000.0,
    kill_unit: 1000.0,
    destroy_enemy_building: 0.0,
    building_castle: 0.0,
    building_farm: 0.0,
    q_nearest_non_owned_building: -1.0,
    q_up_health: 0.0,
    q_available_receive_damage: 0.1,
    q_list_occupy_building: 50.0,
    on_health_up_building: 0.0,
};

type CacheKey = (UnitType, i32, i32);

/// State of one CPU turn (`new Cpu(...)`).
pub struct CpuTurn {
    pub player_id: i32,
    rates: &'static Rates,
    attack: HashMap<CacheKey, Vec<Xy>>,
    attack_with_path: HashMap<CacheKey, Vec<Xy>>,
    moves: HashMap<CacheKey, Vec<Xy>>,
    water: HashMap<(i32, i32), bool>,
}

impl CpuTurn {
    fn new(player_id: i32, difficulty: Difficulty) -> CpuTurn {
        let rates = match difficulty {
            Difficulty::Easy => &RATES_EASY,
            Difficulty::Normal => &RATES_NORMAL,
            Difficulty::Hard => &RATES_HARD,
        };
        CpuTurn {
            player_id,
            rates,
            attack: HashMap::new(),
            attack_with_path: HashMap::new(),
            moves: HashMap::new(),
            water: HashMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ScAction {
    Move,
    Attack { enemy: Xy },
    FixBuilding,
    GetBuilding { building: BuildingType },
    RaiseSkeleton { grave: Xy },
}

impl ScAction {
    fn order(self) -> usize {
        match self {
            ScAction::GetBuilding { .. } => 0,
            ScAction::RaiseSkeleton { .. } => 1,
            ScAction::Attack { .. } => 2,
            ScAction::FixBuilding => 3,
            ScAction::Move => 4,
        }
    }
}

#[derive(Clone, Default)]
struct ByPosition {
    place_armor: f64,
    available_receive_damage: f64,
    available_receive_damage_with_path: f64,
    up_health: f64,
    on_health_up_building: f64,
    on_building: bool,
    on_free_building: bool,
    on_enemy_building: bool,
    on_team_building: bool,
}

#[derive(Clone)]
struct Scenario {
    xy: Xy,
    unit: u32,
    action: ScAction,
    rate: f64,
    data: ByPosition,
    is_available: bool,
    cover_building_count: f64,
    kill_unit: bool,
    is_poison_attack: bool,
    /// Unset for a catapult attacking a building, which makes later sums NaN in the original.
    available_response_damage: Option<f64>,
}

/// What one CPU step did.
#[derive(Clone, Debug, PartialEq)]
pub enum CpuStep {
    /// Not the CPU's turn, or the game is over.
    Idle,
    /// A unit acted; more steps follow this turn.
    Acted { unit: u32 },
    /// The CPU ended its turn.
    TurnEnded,
}

impl Battle {
    /// True while a CPU player is to move.
    pub fn cpu_to_move(&self) -> bool {
        !self.is_end_game && (self.cpu.is_some() || self.cpu_pending)
    }

    /// Play one CPU decision: buy units at the start of the turn, then move one unit
    /// or end the turn. Call repeatedly while [`Battle::cpu_to_move`] is true.
    pub fn cpu_step(&mut self) -> CpuStep {
        let mut cpu = match self.cpu.take() {
            Some(cpu) => cpu,
            None => {
                if !self.cpu_pending {
                    return CpuStep::Idle;
                }
                self.cpu_pending = false;
                let Some(active) = self.active().cloned() else { return CpuStep::Idle };
                if active.kind != PlayerKind::Cpu {
                    return CpuStep::Idle;
                }
                let mut cpu = CpuTurn::new(active.id, self.settings.difficulty);
                self.cpu_buy_units(&mut cpu);
                cpu
            }
        };
        let step = self.cpu_turn_unit(&mut cpu);
        if let CpuStep::Acted { .. } = step {
            self.cpu = Some(cpu);
        }
        step
    }

    // ------------------------------------------------------------ buying

    fn cpu_stores(&self, player_id: i32) -> Vec<usize> {
        (0..self.buildings.len())
            .filter(|&i| self.buildings[i].owner_id == Some(player_id) && self.buildings[i].can_be_store)
            .collect()
    }

    fn cpu_get_store(&self, player_id: i32, team: i32) -> Option<Xy> {
        let stores = self.cpu_stores(player_id);
        if stores.is_empty() {
            return None;
        }
        let enemy_commanders: Vec<Xy> = self
            .units
            .iter()
            .filter(|u| u.team_number != Some(team) && u.kind.is_commander())
            .map(|u| u.xy())
            .collect();
        let enemy_stores: Vec<Xy> = self
            .buildings
            .iter()
            .filter(|b| b.can_be_store && b.team_number != Some(team) && b.team_number.is_some())
            .map(|b| b.xy())
            .collect();
        let targets = if !enemy_commanders.is_empty() {
            enemy_commanders
        } else if !enemy_stores.is_empty() {
            enemy_stores
        } else {
            return Some(self.buildings[stores[0]].xy());
        };
        let mut pairs: Vec<(Xy, f64)> = Vec::new();
        for t in &targets {
            for &s in &stores {
                let store = self.buildings[s].xy();
                pairs.push((store, path_size(store, *t)));
            }
        }
        js_sort(&mut pairs, |a, b| a.1 - b.1);
        Some(pairs[0].0)
    }

    fn cpu_buy_units(&mut self, cpu: &mut CpuTurn) {
        let Some(player) = self.active().cloned() else { return };
        let team = player.team_number;
        let stores = self.cpu_stores(player.id);
        let Some(store) = self.cpu_get_store(player.id, team) else { return };

        if let Some(name) = player.commander.name {
            self.buy_unit(player.id, name, store);
        }

        let mut reach: Vec<Xy> = Vec::new();
        for ei in 0..self.units.len() {
            if self.units[ei].team_number == Some(team) {
                continue;
            }
            for xy in self.path_with_team_unit(ei, false) {
                if !reach.contains(&xy) {
                    reach.push(xy);
                }
            }
        }
        let cover: Vec<Xy> = reach
            .iter()
            .filter_map(|xy| stores.iter().map(|&s| self.buildings[s].xy()).find(|s| s == xy))
            .collect();
        if !cover.is_empty() {
            let money = self.active().map_or(0, |p| p.money);
            for s in cover {
                let mut choice = None;
                for t in [UnitType::Soldier, UnitType::Archer, UnitType::Golem] {
                    if i64::from(t.stats().cost) <= money {
                        choice = Some(t);
                    }
                }
                if let Some(t) = choice {
                    self.buy_unit(player.id, t, s);
                }
            }
        }

        if !self.player_has_commander(player.id) {
            return;
        }
        self.cpu_buy_next_unit(cpu, player.id, store);
    }

    fn cpu_buy_next_unit(&mut self, cpu: &mut CpuTurn, player_id: i32, store: Xy) {
        loop {
            let owned = self.units_by_owner(player_id);
            let mut other = vec![
                UnitType::Soldier,
                UnitType::Archer,
                UnitType::Catapult,
                UnitType::Sorceress,
                UnitType::Golem,
                UnitType::DireWolf,
                UnitType::Dragon,
                UnitType::Sorceress,
                UnitType::Golem,
                UnitType::DireWolf,
                UnitType::Dragon,
            ];
            if self.cpu_can_buy_water_units(cpu, store) {
                other.push(UnitType::Elemental);
                other.push(UnitType::Elemental);
            }
            let mut counts = vec![(UnitType::Soldier, 2usize), (UnitType::Archer, 2usize)];
            assort(&mut counts, self.rng());
            if self.is_units_too_much() || self.unit_limit as usize <= owned.len() {
                return;
            }
            let money = self.active().map_or(0, |p| p.money);
            let pick = counts
                .iter()
                .find(|(t, n)| owned.iter().filter(|&&u| self.units[u].kind == *t).count() < *n)
                .map(|(t, _)| *t);
            if let Some(t) = pick {
                if i64::from(t.stats().cost) <= money {
                    if !self.buy_unit(player_id, t, store) {
                        return;
                    }
                    continue;
                }
            }
            assort(&mut other, self.rng());
            let t = other[0];
            if i64::from(t.stats().cost) <= money {
                if !self.buy_unit(player_id, t, store) {
                    return;
                }
                continue;
            }
            return;
        }
    }

    /// `detectCanButWaterUnits`: is there water within an elemental's reach of the store?
    fn cpu_can_buy_water_units(&self, cpu: &mut CpuTurn, store: Xy) -> bool {
        if let Some(v) = cpu.water.get(&(store.x, store.y)) {
            return *v;
        }
        let stats = UnitType::Elemental.stats();
        let path = available_path(&PathQuery {
            terrain: Some(&self.terrain),
            move_type: stats.move_type,
            mov: stats.mov,
            start: store,
            width: self.map.size.width,
            height: self.map.size.height,
            blocked: &[],
        });
        let water = path.iter().any(|xy| self.map.tile_name(xy.x, xy.y).unwrap_or("").starts_with("water-"));
        cpu.water.insert((store.x, store.y), water);
        water
    }

    // ------------------------------------------------------------ choosing a move

    fn cpu_turn_unit(&mut self, cpu: &mut CpuTurn) -> CpuStep {
        self.trace_point("turnUnit");
        if self.is_end_game {
            return CpuStep::Idle;
        }
        let rates = cpu.rates;
        let player_id = cpu.player_id;

        let mut scs: Vec<Scenario> = Vec::new();
        for ui in self.units_by_owner(player_id) {
            if !self.units[ui].is_active {
                continue;
            }
            for xy in self.cpu_unit_xys(ui) {
                self.cpu_scenarios_at(ui, xy, &mut scs);
            }
        }
        for sc in scs.iter_mut() {
            self.cpu_set_auto_rate(cpu, sc);
        }

        let (low, high): (Vec<usize>, Vec<usize>) = (0..scs.len()).partition(|&i| scs[i].action == ScAction::Move);
        for &l in &low {
            for &h in &high {
                let same = scs[h].xy == scs[l].xy;
                match scs[h].action {
                    ScAction::FixBuilding | ScAction::GetBuilding { .. } => {
                        if same {
                            scs[l].rate = rates.low_priority;
                        }
                    }
                    ScAction::RaiseSkeleton { grave } => {
                        if same || grave == scs[l].xy {
                            scs[l].rate = rates.low_priority;
                        }
                    }
                    ScAction::Attack { .. } => {
                        if scs[h].rate == rates.low_priority && same {
                            scs[l].rate = if self.building_at(scs[l].xy).is_some() {
                                rates.high_priority
                            } else {
                                rates.low_priority
                            };
                        }
                    }
                    ScAction::Move => {}
                }
            }
        }

        for sc in scs.iter_mut() {
            let other_on_xy = self.unit_at(sc.xy).is_some_and(|u| self.units[u].id != sc.unit);
            sc.is_available = !other_on_xy;
            if let ScAction::RaiseSkeleton { grave } = sc.action {
                let other_on_grave = self.unit_at(grave).is_some_and(|u| self.units[u].id != sc.unit);
                if other_on_xy || other_on_grave {
                    sc.is_available = false;
                }
            }
        }

        self.cpu_detect_cover_building(cpu, &mut scs);

        let mut scs: Vec<Scenario> =
            scs.into_iter().filter(|sc| sc.is_available && sc.rate != rates.low_priority).collect();
        cpu_rate_building_work(rates, &mut scs);

        if scs.is_empty() {
            self.new_turn();
            return CpuStep::TurnEnded;
        }

        let mut order: Vec<usize> = (0..scs.len()).collect();
        let mut cover: Vec<usize> = order.iter().copied().filter(|&i| scs[i].cover_building_count > 0.0).collect();
        if !cover.is_empty() {
            js_sort(&mut cover, |&a, &b| scs[b].cover_building_count - scs[a].cover_building_count);
            let top = scs[cover[0]].cover_building_count;
            order = cover.into_iter().filter(|&i| scs[i].cover_building_count == top).collect();
        }

        for kind in 0..5 {
            let mut filtered: Vec<usize> = order.iter().copied().filter(|&i| scs[i].action.order() == kind).collect();
            if filtered.is_empty() {
                continue;
            }
            match kind {
                0 => {
                    for &i in &filtered {
                        if let ScAction::GetBuilding { building } = scs[i].action {
                            let add = match building {
                                BuildingType::Castle => rates.building_castle,
                                BuildingType::Farm => rates.building_farm,
                                _ => f64::NAN,
                            };
                            scs[i].rate += add;
                        }
                    }
                    js_sort(&mut filtered, |&a, &b| scs[b].rate - scs[a].rate);
                }
                1 => {
                    for &i in &filtered {
                        let d = &scs[i].data;
                        if d.available_receive_damage != 0.0 {
                            let add = d.place_armor
                                + d.on_health_up_building
                                + d.available_receive_damage * rates.q_available_receive_damage;
                            scs[i].rate += add;
                        }
                    }
                    js_sort(&mut filtered, |&a, &b| scs[b].rate - scs[a].rate);
                }
                2 => {
                    let poison: Vec<usize> = filtered.iter().copied().filter(|&i| scs[i].is_poison_attack).collect();
                    if !poison.is_empty() {
                        filtered = poison;
                    } else {
                        let no_strike_back: Vec<usize> = filtered
                            .iter()
                            .copied()
                            .filter(|&i| scs[i].available_response_damage.is_none_or(|d| d == 0.0 || d.is_nan()))
                            .collect();
                        if !no_strike_back.is_empty() {
                            filtered = no_strike_back;
                        }
                    }
                    for &i in &filtered {
                        let d = &scs[i].data;
                        if d.available_receive_damage != 0.0 {
                            let response = scs[i].available_response_damage.unwrap_or(f64::NAN);
                            let add = d.place_armor
                                + d.on_health_up_building
                                + d.available_receive_damage * rates.q_available_receive_damage
                                - response;
                            scs[i].rate += add;
                        }
                    }
                    js_sort(&mut filtered, |&a, &b| scs[b].rate - scs[a].rate);
                    if scs[filtered[0]].kill_unit {
                        let mut kills: Vec<usize> = filtered.iter().copied().filter(|&i| scs[i].kill_unit).collect();
                        let value = |i: usize| -> f64 {
                            let ScAction::Attack { enemy } = scs[i].action else { return 0.0 };
                            self.unit_at(enemy).map_or(f64::NAN, |e| {
                                f64::from(self.units[e].stats().cost) + f64::from(self.units[e].health)
                            })
                        };
                        js_sort(&mut kills, |&a, &b| value(b) - value(a));
                        filtered = kills;
                    }
                }
                3 => {
                    js_sort(&mut filtered, |&a, &b| scs[b].rate - scs[a].rate);
                }
                _ => {
                    for &i in &filtered {
                        let d = &scs[i].data;
                        if d.available_receive_damage != 0.0 {
                            let add = d.place_armor
                                + d.on_health_up_building
                                + d.available_receive_damage * rates.q_available_receive_damage;
                            scs[i].rate += add;
                        }
                    }
                    let difficulty = self.settings.difficulty;
                    let careful = difficulty != Difficulty::Easy
                        && (self.player_has_castle(player_id)
                            || self.player_has_commander(player_id)
                            || difficulty == Difficulty::Hard
                            || (difficulty == Difficulty::Normal && self.rng().random() > 0.5));
                    let occupy_len = |i: usize| -> f64 {
                        let len = self
                            .unit(scs[i].unit)
                            .and_then(|u| u.stats().list_occupy_building)
                            .map_or(0, |l| l.len());
                        len as f64 * rates.q_list_occupy_building
                    };
                    let by_rate_and_occupy = |a: &usize, b: &usize| (scs[*b].rate + occupy_len(*a)) - (scs[*a].rate + occupy_len(*b));
                    if careful {
                        let healthy: Vec<usize> = filtered
                            .iter()
                            .copied()
                            .filter(|&i| {
                                let Some(u) = self.unit(scs[i].unit) else { return false };
                                let on_hub = scs[i].data.on_health_up_building != 0.0;
                                if u.is_commander() {
                                    u.health > 80 || (u.health > 60 && on_hub)
                                } else {
                                    u.health > 40 || on_hub
                                }
                            })
                            .collect();
                        if !healthy.is_empty() {
                            filtered = healthy;
                            js_sort(&mut filtered, by_rate_and_occupy);
                        } else {
                            let safe: Vec<usize> = filtered
                                .iter()
                                .copied()
                                .filter(|&i| scs[i].data.available_receive_damage_with_path == 0.0)
                                .collect();
                            if !safe.is_empty() {
                                for &i in &safe {
                                    scs[i].rate = self.cpu_rate_move_to_health_up(rates, scs[i].xy);
                                }
                                filtered = safe;
                                js_sort(&mut filtered, |&a, &b| scs[b].rate - scs[a].rate);
                            } else {
                                js_sort(&mut filtered, |&a, &b| {
                                    scs[a].data.available_receive_damage_with_path
                                        - scs[b].data.available_receive_damage_with_path
                                });
                            }
                        }
                    } else {
                        js_sort(&mut filtered, by_rate_and_occupy);
                    }
                }
            }
            let chosen = scs[filtered[0]].clone();
            self.cpu_run_scenario(&chosen);
            return CpuStep::Acted { unit: chosen.unit };
        }
        CpuStep::Idle
    }

    /// `getAvailableUnitXYs`: reachable squares that are free or held by an active unit, then the unit's own square.
    fn cpu_unit_xys(&self, ui: usize) -> Vec<Xy> {
        let mut xys: Vec<Xy> = self
            .path_with_team_unit(ui, false)
            .into_iter()
            .filter(|xy| self.unit_at(*xy).is_none_or(|o| self.units[o].is_active))
            .collect();
        xys.push(self.units[ui].xy());
        xys
    }

    /// `getUnitScenariosByXY`: what the unit could do if it stood on `xy`.
    fn cpu_scenarios_at(&mut self, ui: usize, xy: Xy, out: &mut Vec<Scenario>) {
        let home = self.units[ui].xy();
        let id = self.units[ui].id;
        self.units[ui].x = xy.x;
        self.units[ui].y = xy.y;
        let new = |action| Scenario {
            xy,
            unit: id,
            action,
            rate: 0.0,
            data: ByPosition::default(),
            is_available: true,
            cover_building_count: 0.0,
            kill_unit: false,
            is_poison_attack: false,
            available_response_damage: None,
        };
        out.push(new(ScAction::Move));
        let stats = self.units[ui].stats();
        if !(stats.can_not_action_after_move && home != xy) {
            for enemy in self.units_under_attack(ui) {
                out.push(new(ScAction::Attack { enemy }));
            }
        }
        if self.building_to_fix(ui).is_some() {
            out.push(new(ScAction::FixBuilding));
        }
        if let Some(bi) = self.building_to_occupy(ui) {
            if self.buildings[bi].team_number != self.units[ui].team_number {
                out.push(new(ScAction::GetBuilding { building: self.buildings[bi].kind }));
            }
        }
        for grave in self.graves_to_raise(ui) {
            out.push(new(ScAction::RaiseSkeleton { grave }));
        }
        self.units[ui].x = home.x;
        self.units[ui].y = home.y;
    }

    fn cpu_set_auto_rate(&mut self, cpu: &mut CpuTurn, sc: &mut Scenario) {
        self.cpu_insert_data_by_position(cpu, sc);
        let rates = cpu.rates;
        sc.rate = match sc.action {
            ScAction::Move => self.cpu_rate_move(rates, sc),
            ScAction::Attack { enemy } => self.cpu_rate_attack(rates, sc, enemy),
            ScAction::FixBuilding | ScAction::GetBuilding { .. } | ScAction::RaiseSkeleton { .. } => {
                let home = self.unit(sc.unit).map_or(sc.xy, |u| u.xy());
                rates.high_priority - path_size(sc.xy, home)
            }
        };
    }

    fn cpu_insert_data_by_position(&mut self, cpu: &mut CpuTurn, sc: &mut Scenario) {
        let Some(ui) = self.unit_index(sc.unit) else { return };
        let home = self.units[ui].xy();
        self.units[ui].x = sc.xy.x;
        self.units[ui].y = sc.xy.y;
        let team = self.units[ui].team_number;
        let mut ard = 0.0;
        let mut ard_with_path = 0.0;
        for ei in 0..self.units.len() {
            if self.units[ei].team_number == team {
                continue;
            }
            let e = &self.units[ei];
            let key = (e.kind, e.x, e.y);
            cpu.attack.entry(key).or_insert_with(|| self.attack_map(ei));
            if cpu.attack[&key].contains(&sc.xy) {
                ard += f64::from(self.attack_value(ei, ui, true));
            }
            cpu.attack_with_path.entry(key).or_insert_with(|| self.attack_map_with_path(ei, true));
            if cpu.attack_with_path[&key].contains(&sc.xy) {
                ard_with_path += f64::from(self.attack_value(ei, ui, true));
            }
        }
        let mut d = ByPosition {
            place_armor: f64::from(self.armor_at(sc.xy)),
            available_receive_damage: ard,
            available_receive_damage_with_path: ard_with_path,
            ..ByPosition::default()
        };
        if let Some(bi) = self.building_at(sc.xy) {
            let b = &self.buildings[bi];
            let u = &self.units[ui];
            d.on_building = true;
            if b.owner_id == u.owner_id || b.kind.heals_anyone() || b.team_number == u.team_number {
                let up = std::cmp::min(b.kind.stats().health_up, DEFAULT_HEALTH - u.health);
                d.up_health = f64::from(up);
                d.on_health_up_building = cpu.rates.on_health_up_building;
            }
            match b.team_number {
                None => d.on_free_building = true,
                Some(t) if Some(t) != u.team_number => d.on_enemy_building = true,
                Some(_) => d.on_team_building = true,
            }
        }
        self.units[ui].x = home.x;
        self.units[ui].y = home.y;
        sc.data = d;
    }

    fn cpu_rate_move(&self, rates: &Rates, sc: &Scenario) -> f64 {
        let Some(player) = self.active() else { return 0.0 };
        let has_castle = self.player_has_castle(player.id);
        let has_commander = player.commander.is_live;
        let Some(unit) = self.unit(sc.unit) else { return 0.0 };
        let team = unit.team_number;
        let wanted_list: &[BuildingType] =
            unit.stats().list_occupy_building.unwrap_or(&[BuildingType::Castle, BuildingType::Farm]);
        let wanted: Vec<usize> = (0..self.buildings.len())
            .filter(|&i| self.buildings[i].team_number != team && wanted_list.contains(&self.buildings[i].kind))
            .collect();
        let mut length = f64::INFINITY;
        if wanted.is_empty() || (!has_castle && !has_commander) {
            for e in self.units.iter().filter(|e| e.team_number != team) {
                length = length.min(path_size(e.xy(), sc.xy));
            }
        } else {
            for &bi in &wanted {
                let b = &self.buildings[bi];
                if let Some(t) = self.unit_at(b.xy()) {
                    let tu = &self.units[t];
                    if tu.team_number == team && tu.kind.can_occupy(b.kind) {
                        continue;
                    }
                }
                length = length.min(path_size(b.xy(), sc.xy));
            }
        }
        length * rates.q_nearest_non_owned_building + sc.data.up_health * rates.q_up_health
    }

    fn cpu_rate_move_to_health_up(&self, rates: &Rates, xy: Xy) -> f64 {
        let team = self.active().map(|p| p.team_number);
        let mut length = f64::INFINITY;
        for b in self.buildings.iter().filter(|b| b.kind.heals_anyone() || b.team_number == team) {
            length = length.min(path_size(b.xy(), xy));
        }
        length * rates.q_nearest_non_owned_building
    }

    fn cpu_rate_attack(&mut self, rates: &Rates, sc: &mut Scenario, target: Xy) -> f64 {
        let Some(ui) = self.unit_index(sc.unit) else { return rates.low_priority };
        sc.is_poison_attack = self.units[ui].stats().poison_period != 0;
        let enemy = self.unit_at(target);
        if enemy.is_none() && self.building_at(target).is_some() && self.units[ui].stats().can_destroy_building {
            return rates.destroy_enemy_building;
        }
        let Some(ei) = enemy else { return rates.low_priority };
        let home = self.units[ui].xy();
        self.units[ui].x = sc.xy.x;
        self.units[ui].y = sc.xy.y;

        let enemy_health = self.units[ei].health;
        let given = self.attack_value(ui, ei, true);
        let mut response = 0;
        if given < enemy_health && self.can_strike_back(ei, ui) {
            self.units[ei].health = enemy_health - given;
            response = self.attack_value(ei, ui, true);
            self.units[ei].health = enemy_health;
        }
        let mut rate = if given >= enemy_health {
            sc.kill_unit = true;
            rates.kill_unit
        } else if response < self.units[ui].health - 20 {
            f64::from(given)
        } else {
            rates.low_priority
        };
        if rate != rates.low_priority {
            let d = &sc.data;
            rate += if d.on_building { 1.0 } else { 0.0 };
            rate += if d.on_free_building { 5.0 } else { 0.0 };
            rate += if d.on_enemy_building { 5.0 } else { 0.0 };
            rate += if d.on_team_building { 10.0 } else { 0.0 };
        }
        sc.available_response_damage = Some(f64::from(response));
        self.units[ui].x = home.x;
        self.units[ui].y = home.y;
        rate
    }

    /// `detectScenarioCanCoverBuilding`: how many buildings an enemy could take
    /// this turn are protected by each scenario's blocking position.
    fn cpu_detect_cover_building(&self, cpu: &mut CpuTurn, scs: &mut [Scenario]) {
        let Some(team) = self.active().map(|p| p.team_number) else { return };
        let enemies: Vec<usize> = (0..self.units.len()).filter(|&i| self.units[i].team_number != Some(team)).collect();
        let team_units: Vec<usize> = (0..self.units.len()).filter(|&i| self.units[i].team_number == Some(team)).collect();

        let full = self.cpu_enemy_reachable_buildings(cpu, &enemies, None, &[]);
        for &tu in &team_units {
            let id = self.units[tu].id;
            let others: Vec<Xy> = team_units.iter().filter(|&&o| o != tu).map(|&o| self.units[o].xy()).collect();
            for sc in scs.iter_mut().filter(|sc| sc.unit == id) {
                let mut blocked = others.clone();
                blocked.push(sc.xy);
                if let ScAction::RaiseSkeleton { grave } = sc.action {
                    blocked.push(grave);
                }
                let mut kills = Vec::new();
                if let ScAction::Attack { enemy } = sc.action {
                    if sc.kill_unit {
                        kills.push(enemy);
                    }
                }
                let by = self.cpu_enemy_reachable_buildings(cpu, &enemies, Some(&blocked), &kills);
                sc.cover_building_count = full.len() as f64 - by.len() as f64;
            }
        }
    }

    fn cpu_enemy_reachable_buildings(
        &self,
        cpu: &mut CpuTurn,
        enemies: &[usize],
        blocked: Option<&[Xy]>,
        kills: &[Xy],
    ) -> Vec<Xy> {
        let mut found: Vec<Xy> = Vec::new();
        for &ei in enemies {
            let e = &self.units[ei];
            let key = (e.kind, e.x, e.y);
            if kills.contains(&e.xy()) {
                continue;
            }
            let Some(list) = e.stats().list_occupy_building.filter(|l| !l.is_empty()) else { continue };
            let moves = match blocked {
                Some(bl) => match cpu.moves.get(&key) {
                    Some(cached) if !cached.iter().any(|xy| bl.contains(xy)) => cached.clone(),
                    _ => self.path_full(ei, bl),
                },
                None => {
                    cpu.moves.entry(key).or_insert_with(|| self.path_full(ei, &[])).clone()
                }
            };
            for xy in moves {
                let Some(bi) = self.building_at(xy) else { continue };
                let b = &self.buildings[bi];
                if !list.contains(&b.kind) || b.team_number == e.team_number {
                    continue;
                }
                if !found.contains(&xy) {
                    found.push(xy);
                }
            }
        }
        found
    }

    // ------------------------------------------------------------ acting

    fn cpu_run_scenario(&mut self, sc: &Scenario) {
        let Some(ui) = self.unit_index(sc.unit) else { return };
        if self.units[ui].xy() != sc.xy {
            self.move_to(sc.unit, sc.xy);
        }
        match sc.action {
            ScAction::Move => {
                if let Some(ui) = self.unit_index(sc.unit) {
                    self.units[ui].is_active = false;
                }
            }
            ScAction::Attack { enemy } => self.attack_to_xy(sc.unit, enemy, false),
            ScAction::FixBuilding => {
                if let Some(bi) = self.building_at(sc.xy) {
                    self.fix_building(sc.unit, bi);
                }
            }
            ScAction::GetBuilding { .. } => {
                if let Some(bi) = self.building_at(sc.xy) {
                    self.occupy_building(sc.unit, bi);
                }
            }
            ScAction::RaiseSkeleton { grave } => self.raise(sc.unit, grave),
        }
    }
}

/// `setAutoRateBuildingWork`: units that could take or repair several buildings rate each lower.
fn cpu_rate_building_work(rates: &Rates, scs: &mut [Scenario]) {
    let mut units: Vec<(u32, f64, f64)> = Vec::new();
    for sc in scs.iter() {
        let i = match units.iter().position(|u| u.0 == sc.unit) {
            Some(i) => i,
            None => {
                units.push((sc.unit, 0.0, 0.0));
                units.len() - 1
            }
        };
        match sc.action {
            ScAction::FixBuilding => units[i].1 += 1.0,
            ScAction::GetBuilding { .. } => units[i].2 += 1.0,
            _ => {}
        }
    }
    for sc in scs.iter_mut() {
        let Some(u) = units.iter().find(|u| u.0 == sc.unit) else { continue };
        match sc.action {
            ScAction::FixBuilding => sc.rate += rates.several_buildings * u.1,
            ScAction::GetBuilding { .. } => sc.rate += rates.several_buildings * u.2,
            _ => {}
        }
    }
}
