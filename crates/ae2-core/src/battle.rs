//! The battle model: `model/battle.js` and the unit behaviour of `base-unit.js`,
//! `unit-catapult.js`, `unit-sorceress.js` and `unit-crystal.js`.
//!
//! The original keeps units in Backbone models whose change listeners have game
//! effects: moving a unit re-checks mission scripts and wisp auras, a commander
//! whose health reaches zero is marked dead, a catapult that moves becomes
//! inactive. Those effects are reproduced by the `set_*` methods below and fire
//! only when a value actually changes, as Backbone's do.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::cpu::CpuTurn;
use crate::data::*;
use crate::jsort::{assort, js_sort};
use crate::map::{path_size, Case, MapDef, MapType, MapUnit, OpenMap, TerrainGrid, Xy};
use crate::path::{available_path, diamond, PathQuery};
use crate::rng::Random;

/// `Math.round`: halves round towards positive infinity.
pub fn js_round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerKind {
    Player,
    Cpu,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub difficulty: Difficulty,
    /// Ask before a move takes effect (`confirmMove`).
    pub confirm_move: bool,
    /// Ask before an attack takes effect (`confirmAttack`).
    pub confirm_attack: bool,
    pub auto_save: bool,
}

impl Default for Settings {
    fn default() -> Self {
        // info.js defaults
        Settings { difficulty: Difficulty::Easy, confirm_move: false, confirm_attack: false, auto_save: true }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Commander {
    pub is_live: bool,
    pub name: Option<UnitType>,
    pub xp: i32,
    pub dead_count: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    pub id: i32,
    pub team_number: i32,
    pub kind: PlayerKind,
    pub color: Color,
    pub money: i64,
    pub commander: Commander,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerSetup {
    pub id: i32,
    pub team_number: i32,
    pub kind: PlayerKind,
    pub color: Color,
}

/// What the setup screens pass to a new battle.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BattleArgs {
    pub js_map_key: String,
    pub money: i64,
    pub unit_limit: u32,
    pub players: Vec<PlayerSetup>,
}

impl BattleArgs {
    /// `SkirmishSetupMapView` for missions: the player is blue against a red CPU.
    pub fn mission(js_map_key: &str, map: &MapDef) -> BattleArgs {
        BattleArgs {
            js_map_key: js_map_key.into(),
            money: 500,
            unit_limit: map.unit_limit.unwrap_or(25),
            players: vec![
                PlayerSetup { id: 0, team_number: 1, kind: PlayerKind::Player, color: Color::Blue },
                PlayerSetup { id: 1, team_number: 2, kind: PlayerKind::Cpu, color: Color::Red },
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BuildingState {
    Normal,
    Destroyed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Building {
    #[serde(rename = "type")]
    pub kind: BuildingType,
    pub x: i32,
    pub y: i32,
    pub state: BuildingState,
    pub owner_id: Option<i32>,
    pub team_number: Option<i32>,
    pub color: Option<Color>,
    pub can_be_store: bool,
}

impl Building {
    pub fn xy(&self) -> Xy {
        Xy::new(self.x, self.y)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unit {
    pub id: u32,
    #[serde(rename = "type")]
    pub kind: UnitType,
    pub x: i32,
    pub y: i32,
    pub owner_id: Option<i32>,
    pub team_number: Option<i32>,
    pub color: Color,
    pub health: i32,
    pub xp: i32,
    pub level: i32,
    pub is_active: bool,
    pub did_move: bool,
    pub did_attack: bool,
    pub poison_count: i32,
    pub under_wisp_aura: bool,
    pub got_building: bool,
    pub fixed_building: bool,
}

impl Unit {
    pub fn xy(&self) -> Xy {
        Xy::new(self.x, self.y)
    }

    pub fn stats(&self) -> &'static UnitStats {
        self.kind.stats()
    }

    pub fn is_commander(&self) -> bool {
        self.kind.is_commander()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grave {
    pub id: u32,
    pub x: i32,
    pub y: i32,
    pub current_time: i32,
}

/// What a tap on a square can do, as offered by `unit.getAvailableActions` and
/// the confirmation steps. Empty when nothing is selected.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AvailableActions {
    pub unit: Option<u32>,
    pub open_store: Option<Xy>,
    pub building_to_occupy: Option<usize>,
    pub building_to_fix: Option<usize>,
    pub graves_to_raise: Vec<Xy>,
    pub units_under_attack: Vec<Xy>,
    pub path_with_team_unit: Vec<Xy>,
    /// Squares the unit can move to.
    pub path_without_team_unit: Vec<Xy>,
    pub confirm_move: Option<Xy>,
    /// Square to return to when the move is not confirmed; any other square cancels.
    pub undo_move: Option<Xy>,
    pub confirm_attack: Option<Xy>,
    pub undo_attack: bool,
    /// Squares the unit could attack after moving (shown on long press only).
    pub attack_map_with_path: Vec<Xy>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Move { unit: u32, to: Xy },
    ConfirmMove { unit: u32, at: Xy },
    UndoMove { unit: u32, before: Xy },
    ConfirmAttack { unit: u32, at: Xy },
    UndoAttack { unit: u32 },
    Attack { unit: u32, at: Xy },
    Raise { unit: u32, at: Xy },
    FixBuilding { unit: u32, building: usize },
    OccupyBuilding { unit: u32, building: usize },
    OpenStore { at: Xy },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AfterGame {
    /// Leave to the play menu.
    BackToMenu,
    /// Restart the same battle (mission defeat).
    Restart,
}

/// Something the front end should show or animate. The battle state has already changed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    /// The between-turn notice. `earn` is hidden (`None`) for CPU players.
    TurnStarted { player_id: i32, color: Color, earn: Option<i64> },
    AutoSave,
    UnitMoved { unit: u32, from: Xy, to: Xy },
    Attack { from: Xy, to: Xy },
    HealthChanged { unit: u32, at: Xy, delta: i32 },
    UnitAppended { unit: u32, at: Xy },
    UnitRemoved { unit: u32, at: Xy },
    BuildingChanged { index: usize },
    GraveAdded { at: Xy },
    GraveRemoved { at: Xy },
    /// Show the map objective (skirmish start).
    Objective,
    /// Play a mission briefing sequence, such as `startBriefing` or `endBriefing`.
    Briefing { name: String },
    PlayerDefeated { color: Color },
    GameOver { victory: bool, then: AfterGame },
    MissionComplete { js_map_key: String, open_maps: Vec<OpenMap> },
    StoreOpened { at: Xy },
    StoreClosed,
    TooManyUnits,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MoveBack {
    pub unit: u32,
    pub saved: Unit,
}

/// One unit card in the store.
#[derive(Clone, Debug)]
pub struct StoreCard {
    pub kind: UnitType,
    pub cost: i32,
    /// False when the mission limits the store to other units.
    pub available: bool,
}

pub struct Battle {
    pub map: MapDef,
    pub terrain: TerrainGrid,
    pub args: BattleArgs,
    pub js_map_key: String,
    pub unit_limit: u32,
    pub players: Vec<Player>,
    /// Defeated players leave `players` but stay reachable while they are the active player.
    pub removed_players: Vec<Player>,
    pub active_player: Option<i32>,
    pub buildings: Vec<Building>,
    pub units: Vec<Unit>,
    pub graves: Vec<Grave>,
    pub turn_count: u32,
    pub circle_count: u32,
    pub is_end_game: bool,
    pub available_actions: AvailableActions,
    pub move_back: Option<MoveBack>,
    pub store: Option<Xy>,
    pub settings: Settings,
    pub unit_counter: u32,
    pub grave_counter: u32,
    pub events: Vec<Event>,
    pub(crate) cpu: Option<CpuTurn>,
    pub(crate) cpu_pending: bool,
    pub(crate) rng: Box<dyn Random>,
    /// Snapshots taken where the parity harness takes them, when enabled.
    pub trace: Option<Vec<Value>>,
}

impl Battle {
    /// `new BattleView(args)`: build the model, place buildings and units and start the game.
    pub fn new(map: MapDef, args: BattleArgs, settings: Settings, rng: Box<dyn Random>) -> Battle {
        Battle::new_with_trace(map, args, settings, rng, false)
    }

    pub fn new_with_trace(map: MapDef, args: BattleArgs, settings: Settings, rng: Box<dyn Random>, trace: bool) -> Battle {
        let terrain = TerrainGrid::from_map(&map);
        let mut b = Battle {
            terrain,
            js_map_key: args.js_map_key.clone(),
            unit_limit: args.unit_limit,
            players: Vec::new(),
            removed_players: Vec::new(),
            active_player: None,
            buildings: Vec::new(),
            units: Vec::new(),
            graves: Vec::new(),
            turn_count: 0,
            circle_count: 0,
            is_end_game: false,
            available_actions: AvailableActions::default(),
            move_back: None,
            store: None,
            settings,
            unit_counter: 1,
            grave_counter: 1,
            events: Vec::new(),
            cpu: None,
            cpu_pending: false,
            rng,
            trace: if trace { Some(Vec::new()) } else { None },
            map,
            args,
        };
        b.initialize();
        b.append_buildings();
        b.append_units();
        b.start_game();
        b
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    // ---------------------------------------------------------------- setup

    fn initialize(&mut self) {
        let mut money: Vec<Option<i64>> = Vec::new();
        for p in self.args.players.iter().filter(|p| p.kind != PlayerKind::None) {
            self.players.push(Player {
                id: p.id,
                team_number: p.team_number,
                kind: p.kind,
                color: p.color,
                money: 0,
                commander: Commander::default(),
            });
            money.push(None);
        }
        if let Some(list) = &self.map.money {
            for data in list {
                if let Some(i) = self.players.iter().position(|p| p.id == data.player_id) {
                    if money[i].is_none() {
                        money[i] = Some(data.money);
                    }
                }
            }
        } else {
            for m in money.iter_mut() {
                *m = Some(self.args.money);
            }
        }
        for (p, m) in self.players.iter_mut().zip(money) {
            p.money = m.unwrap_or(0);
        }
        self.clear_available_actions();
        self.auto_set_commanders_name();
    }

    fn auto_set_commanders_name(&mut self) {
        let mut list: Vec<UnitType> = UnitType::COMMANDERS.to_vec();
        assort(&mut list, self.rng.as_mut());
        for pi in 0..self.players.len() {
            let owner = self.players[pi].id;
            for unit in self.map.units.iter().filter(|u| u.owner_id == Some(owner)) {
                if let Some(t) = UnitType::from_name(&unit.kind) {
                    if let Some(pos) = list.iter().position(|c| *c == t) {
                        self.players[pi].commander.name = Some(t);
                        list.remove(pos);
                    }
                }
            }
        }
        for p in self.players.iter_mut() {
            if p.commander.name.is_none() {
                p.commander.name = list.pop();
            }
        }
    }

    fn append_buildings(&mut self) {
        for mb in self.map.buildings.clone() {
            let player = self.players.iter().find(|p| Some(p.id) == mb.owner_id);
            self.buildings.push(Building {
                kind: mb.kind,
                x: mb.x,
                y: mb.y,
                state: if mb.state == "destroyed" { BuildingState::Destroyed } else { BuildingState::Normal },
                owner_id: mb.owner_id,
                team_number: player.map(|p| p.team_number),
                color: Some(player.map_or(Color::Gray, |p| p.color)),
                can_be_store: mb.kind.stats().can_be_store,
            });
        }
    }

    fn append_units(&mut self) {
        for mu in self.map.units.clone() {
            let Some(player) = self.players.iter().find(|p| Some(p.id) == mu.owner_id) else {
                continue;
            };
            let (team, color) = (player.team_number, player.color);
            self.append_unit(NewUnit { kind: mu.kind, x: mu.x, y: mu.y, owner_id: mu.owner_id, team_number: Some(team), color });
        }
    }

    /// `model.appendUnit`. Returns the new unit's id, or `None` if the unit type is unknown.
    pub(crate) fn append_unit(&mut self, data: NewUnit) -> Option<u32> {
        let mut kind = UnitType::from_name(&data.kind);
        let is_commander = data.kind == "commander" || kind.is_some_and(UnitType::is_commander);
        let mut xp = 0;
        if is_commander {
            if let Some(p) = self.players.iter_mut().find(|p| Some(p.id) == data.owner_id) {
                if data.kind == "commander" {
                    kind = p.commander.name;
                }
                xp = p.commander.xp;
                p.commander.is_live = true;
            }
        }
        let kind = kind?;
        let id = self.unit_counter;
        self.unit_counter += 1;
        let mut unit = Unit {
            id,
            kind,
            x: data.x,
            y: data.y,
            owner_id: data.owner_id,
            team_number: data.team_number,
            color: data.color,
            health: DEFAULT_HEALTH,
            xp,
            level: 0,
            is_active: true,
            did_move: false,
            did_attack: false,
            poison_count: 0,
            under_wisp_aura: false,
            got_building: false,
            fixed_building: false,
        };
        unit.level = level_for(unit.xp);
        self.units.push(unit);
        self.events.push(Event::UnitAppended { unit: id, at: Xy::new(data.x, data.y) });
        self.auto_set_wisp_aura(None);
        Some(id)
    }

    fn start_game(&mut self) {
        self.active_player = self.players.first().map(|p| p.id);
        self.start_turn(true);
        match self.map.map_type {
            MapType::Skirmish | MapType::UserMap => self.events.push(Event::Objective),
            MapType::Mission => self.events.push(Event::Briefing { name: "startBriefing".into() }),
        }
        let ids: Vec<i32> = self.players.iter().map(|p| p.id).collect();
        for id in ids {
            self.auto_set_wisp_aura(Some(Some(id)));
        }
    }

    // ---------------------------------------------------------------- lookups

    pub fn unit_index(&self, id: u32) -> Option<usize> {
        self.units.iter().position(|u| u.id == id)
    }

    pub fn unit(&self, id: u32) -> Option<&Unit> {
        self.units.iter().find(|u| u.id == id)
    }

    /// `getUnitByXY`: the last unit on the square.
    pub fn unit_at(&self, xy: Xy) -> Option<usize> {
        self.units.iter().rposition(|u| u.x == xy.x && u.y == xy.y)
    }

    /// `getBuildingByXY`: the first building on the square.
    pub fn building_at(&self, xy: Xy) -> Option<usize> {
        self.buildings.iter().position(|b| b.x == xy.x && b.y == xy.y)
    }

    pub fn grave_at(&self, xy: Xy) -> Option<usize> {
        self.graves.iter().position(|g| g.x == xy.x && g.y == xy.y)
    }

    pub fn terrain_at(&self, xy: Xy) -> Option<TerrainType> {
        self.terrain.get(xy.x, xy.y)
    }

    /// `getArmorByXY`: building defence, or terrain defence.
    pub fn armor_at(&self, xy: Xy) -> i32 {
        if let Some(b) = self.building_at(xy) {
            let d = self.buildings[b].kind.stats().defence;
            if d != 0 {
                return d;
            }
        }
        self.terrain_at(xy).map_or(0, TerrainType::defence)
    }

    pub fn player(&self, id: i32) -> Option<&Player> {
        self.players.iter().find(|p| p.id == id)
    }

    fn player_mut(&mut self, id: i32) -> Option<&mut Player> {
        self.players.iter_mut().find(|p| p.id == id)
    }

    /// The active player, even after defeat removed it from `players`.
    pub fn active(&self) -> Option<&Player> {
        let id = self.active_player?;
        self.players.iter().chain(self.removed_players.iter()).find(|p| p.id == id)
    }

    pub(crate) fn active_mut(&mut self) -> Option<&mut Player> {
        let id = self.active_player?;
        self.players.iter_mut().chain(self.removed_players.iter_mut()).find(|p| p.id == id)
    }

    pub(crate) fn any_player_mut(&mut self, id: i32) -> Option<&mut Player> {
        self.players.iter_mut().chain(self.removed_players.iter_mut()).find(|p| p.id == id)
    }

    pub fn units_by_owner(&self, owner: i32) -> Vec<usize> {
        (0..self.units.len()).filter(|&i| self.units[i].owner_id == Some(owner)).collect()
    }

    pub fn buildings_by_owner(&self, owner: i32) -> Vec<usize> {
        (0..self.buildings.len()).filter(|&i| self.buildings[i].owner_id == Some(owner)).collect()
    }

    fn size(&self) -> (i32, i32) {
        (self.map.size.width, self.map.size.height)
    }

    // ---------------------------------------------------------------- unit queries

    fn base_path_with_team_unit(&self, ui: usize, remove_poison: bool) -> Vec<Xy> {
        let unit = &self.units[ui];
        if unit.did_move {
            return Vec::new();
        }
        let blocked: Vec<Xy> = self.units.iter().filter(|u| u.team_number != unit.team_number).map(Unit::xy).collect();
        let reduce = if unit.poison_count != 0 && !remove_poison { REDUCE_MOVE_BY_POISON } else { 0 };
        let (w, h) = self.size();
        available_path(&PathQuery {
            terrain: Some(&self.terrain),
            move_type: unit.stats().move_type,
            mov: unit.stats().mov - 1 - reduce,
            start: unit.xy(),
            width: w,
            height: h,
            blocked: &blocked,
        })
    }

    /// `getAvailablePathWithTeamUnit`: squares the unit can reach, passing its own team.
    pub fn path_with_team_unit(&self, ui: usize, remove_poison: bool) -> Vec<Xy> {
        let unit = &self.units[ui];
        match unit.kind {
            UnitType::Catapult => {
                let team = unit.team_number;
                self.base_path_with_team_unit(ui, false)
                    .into_iter()
                    .filter(|xy| {
                        let Some(bi) = self.building_at(*xy) else { return true };
                        let b = &self.buildings[bi];
                        if !b.kind.stats().can_be_destroyed || b.state == BuildingState::Destroyed || b.team_number == team {
                            return true;
                        }
                        b.team_number.is_none()
                    })
                    .collect()
            }
            UnitType::Sorceress => self
                .base_path_with_team_unit(ui, remove_poison)
                .into_iter()
                .filter(|xy| self.grave_at(*xy).is_none())
                .collect(),
            _ => self.base_path_with_team_unit(ui, remove_poison),
        }
    }

    /// `getAvailablePathFull`: reachable squares ignoring units, except `blocked`.
    pub fn path_full(&self, ui: usize, blocked: &[Xy]) -> Vec<Xy> {
        let unit = &self.units[ui];
        if unit.did_move {
            return Vec::new();
        }
        let reduce = if unit.poison_count != 0 { REDUCE_MOVE_BY_POISON } else { 0 };
        let (w, h) = self.size();
        available_path(&PathQuery {
            terrain: Some(&self.terrain),
            move_type: unit.stats().move_type,
            mov: unit.stats().mov - 1 - reduce,
            start: unit.xy(),
            width: w,
            height: h,
            blocked,
        })
    }

    pub fn attack_map(&self, ui: usize) -> Vec<Xy> {
        self.attack_map_from(ui, self.units[ui].xy())
    }

    fn attack_map_from(&self, ui: usize, xy: Xy) -> Vec<Xy> {
        let (w, h) = self.size();
        diamond(xy, self.units[ui].stats().atk_range, w, h)
    }

    /// Catapults cannot hit adjacent squares (`filterExtraXYs`).
    fn filter_extra_xys(&self, ui: usize, list: Vec<Xy>) -> Vec<Xy> {
        let u = self.units[ui].xy();
        let near = [Xy::new(u.x, u.y - 1), Xy::new(u.x - 1, u.y), Xy::new(u.x + 1, u.y), Xy::new(u.x, u.y + 1)];
        list.into_iter().filter(|xy| !near.contains(xy)).collect()
    }

    /// `getAvailableAttackMapWithPath`: squares the unit could attack after moving.
    pub fn attack_map_with_path(&self, ui: usize, remove_poison: bool) -> Vec<Xy> {
        if self.units[ui].kind == UnitType::Catapult {
            let own = self.units[ui].xy();
            return self.filter_extra_xys(ui, self.attack_map_from(ui, own));
        }
        let mut map = vec![self.units[ui].xy()];
        for xy in self.path_with_team_unit(ui, remove_poison) {
            for a in self.attack_map_from(ui, xy) {
                if !map.contains(&a) {
                    map.push(a);
                }
            }
        }
        map.remove(0);
        map
    }

    fn base_units_under_attack(&self, ui: usize) -> Vec<Xy> {
        let unit = &self.units[ui];
        if unit.did_attack {
            return Vec::new();
        }
        let map = self.attack_map(ui);
        self.units
            .iter()
            .filter(|e| e.team_number != unit.team_number)
            .map(Unit::xy)
            .filter(|xy| map.contains(xy))
            .collect()
    }

    /// `getUnitsUnderAttack`: enemy squares in range (and enemy farms for catapults).
    pub fn units_under_attack(&self, ui: usize) -> Vec<Xy> {
        if self.units[ui].kind != UnitType::Catapult {
            return self.base_units_under_attack(ui);
        }
        let team = self.units[ui].team_number;
        let mut under = self.filter_extra_xys(ui, self.base_units_under_attack(ui));
        let map = self.filter_extra_xys(ui, self.attack_map(ui));
        for b in &self.buildings {
            let xy = b.xy();
            if !map.contains(&xy)
                || !b.kind.stats().can_be_destroyed
                || b.state == BuildingState::Destroyed
                || team == b.team_number
                || b.team_number.is_none()
                || under.contains(&xy)
            {
                continue;
            }
            if let Some(o) = self.unit_at(xy) {
                if self.units[o].team_number == team {
                    continue;
                }
            }
            under.push(xy);
        }
        under
    }

    /// `getGravesToRaise`: free graves within the sorceress's reach.
    pub fn graves_to_raise(&self, ui: usize) -> Vec<Xy> {
        let range = self.units[ui].stats().raise_range;
        if range == 0 {
            return Vec::new();
        }
        let (w, h) = self.size();
        diamond(self.units[ui].xy(), range, w, h)
            .into_iter()
            .filter_map(|xy| {
                let g = self.grave_at(xy)?;
                if self.unit_at(xy).is_some() {
                    return None;
                }
                Some(Xy::new(self.graves[g].x, self.graves[g].y))
            })
            .collect()
    }

    pub fn building_to_fix(&self, ui: usize) -> Option<usize> {
        let u = &self.units[ui];
        if !u.stats().can_fix_building {
            return None;
        }
        self.buildings.iter().position(|b| b.x == u.x && b.y == u.y && b.state == BuildingState::Destroyed)
    }

    pub fn building_to_occupy(&self, ui: usize) -> Option<usize> {
        let u = &self.units[ui];
        let list = u.stats().list_occupy_building?;
        let bi = self.building_at(u.xy())?;
        let b = &self.buildings[bi];
        if b.state != BuildingState::Normal || b.owner_id == u.owner_id || !list.contains(&b.kind) {
            return None;
        }
        Some(bi)
    }

    fn can_open_store(&self, ui: usize) -> Option<Xy> {
        let u = &self.units[ui];
        let bi = self.building_at(u.xy())?;
        let b = &self.buildings[bi];
        if !b.kind.stats().can_be_store || b.owner_id != u.owner_id {
            return None;
        }
        Some(u.xy())
    }

    fn wisp_aura_map(&self, ui: usize) -> Vec<Xy> {
        let (w, h) = self.size();
        diamond(self.units[ui].xy(), self.units[ui].stats().aura_range, w, h)
    }

    /// `canStrikeBack`: adjacent defenders hit back, except catapults and crystals.
    pub fn can_strike_back(&self, defender: usize, attacker: usize) -> bool {
        let d = &self.units[defender];
        if matches!(d.kind, UnitType::Catapult | UnitType::Crystal) {
            return false;
        }
        let a = &self.units[attacker];
        (d.x - a.x).abs() + (d.y - a.y).abs() <= 1
    }

    /// `getAttackToUnit`: damage `ui` deals to `ei`. The roll is not random: it is
    /// derived from the state of every other unit on the map.
    pub fn attack_value(&self, ui: usize, ei: usize, average: bool) -> i32 {
        let unit = &self.units[ui];
        let enemy = &self.units[ei];
        let us = unit.stats();
        let es = enemy.stats();
        let unit_bonus_level = f64::from(ATK_BY_LEVEL * unit.level);
        let wisp = if unit.under_wisp_aura { f64::from(BONUS_ATK_BY_WISP_AURA) } else { 0.0 };
        let poison = if unit.poison_count != 0 { f64::from(REDUCE_ATK_POISON) } else { 0.0 };
        let unit_on_water = self.terrain_at(unit.xy()) == Some(TerrainType::Water);
        let flow_atk = if us.move_type == MoveType::Flow && unit_on_water { f64::from(BONUS_ATK_BY_WATER) } else { 0.0 };
        let vs_fly = if es.move_type == MoveType::Fly && us.bonus_atk_against_fly != 0 {
            f64::from(us.bonus_atk_against_fly)
        } else {
            0.0
        };
        let vs_skeleton = if enemy.kind == UnitType::Skeleton && us.bonus_atk_against_skeleton != 0 {
            f64::from(us.bonus_atk_against_skeleton)
        } else {
            0.0
        };
        let enemy_def = f64::from(es.def);
        let enemy_def_terrain = f64::from(self.armor_at(enemy.xy()));
        let enemy_on_water = self.terrain_at(enemy.xy()) == Some(TerrainType::Water);
        let enemy_def_level = f64::from(DEF_BY_LEVEL * enemy.level);
        let enemy_def_poison = if enemy.poison_count != 0 { f64::from(REDUCE_DEF_POISON) } else { 0.0 };
        let enemy_flow_def =
            if es.move_type == MoveType::Flow && enemy_on_water { f64::from(BONUS_DEF_BY_WATER) } else { 0.0 };
        let unit_q = f64::from(unit.health) / f64::from(DEFAULT_HEALTH);
        let (min, max) = (f64::from(us.atk_min), f64::from(us.atk_max));

        let start = if average {
            js_round((min + max) / 2.0)
        } else {
            let mut s = 0.0f64;
            for (i, item) in self.units.iter().enumerate() {
                if i == ui {
                    continue;
                }
                let st = item.stats();
                for v in [
                    st.atk_range,
                    st.def,
                    item.health,
                    item.id as i32,
                    item.level,
                    st.mov,
                    item.owner_id.unwrap_or(0),
                    item.poison_count,
                    item.team_number.unwrap_or(0),
                    item.y,
                    item.x,
                    item.xp,
                ] {
                    s += f64::from(v);
                }
                s += f64::from(st.atk_min) + f64::from(st.atk_max) + item.kind.name().len() as f64;
            }
            s *= 86.0;
            s += 36.0;
            (max - min) * ((s % 100.0) / 100.0) + min
        };

        let mut atk = (start + unit_bonus_level + flow_atk + vs_fly + vs_skeleton - poison + wisp) * unit_q
            - (enemy_def_level + enemy_flow_def - enemy_def_poison + enemy_def + enemy_def_terrain) * unit_q;
        atk = atk.max(1.0);
        atk = atk.min(f64::from(enemy.health));
        js_round(atk) as i32
    }

    /// `getAvailableActions` for the unit at index `ui`.
    pub fn unit_actions(&self, ui: usize) -> AvailableActions {
        let unit = &self.units[ui];
        if !unit.is_active {
            return AvailableActions::default();
        }
        let team_xys: Vec<Xy> = self.units.iter().filter(|u| u.team_number == unit.team_number).map(Unit::xy).collect();
        let path = self.path_with_team_unit(ui, false);
        let free: Vec<Xy> = path.iter().copied().filter(|xy| !team_xys.contains(xy)).collect();
        AvailableActions {
            unit: Some(unit.id),
            open_store: self.can_open_store(ui),
            building_to_occupy: self.building_to_occupy(ui),
            building_to_fix: self.building_to_fix(ui),
            graves_to_raise: self.graves_to_raise(ui),
            units_under_attack: self.units_under_attack(ui),
            path_with_team_unit: path,
            path_without_team_unit: free,
            ..AvailableActions::default()
        }
    }

    fn auto_set_active_state(&mut self, ui: usize) {
        let a = self.unit_actions(ui);
        let active = !a.path_with_team_unit.is_empty()
            || !a.path_without_team_unit.is_empty()
            || a.building_to_fix.is_some()
            || a.building_to_occupy.is_some()
            || !a.graves_to_raise.is_empty()
            || !a.units_under_attack.is_empty();
        self.units[ui].is_active = active;
    }

    pub fn is_units_too_much(&self) -> bool {
        let (w, h) = self.size();
        let mut max = js_round(f64::from(h * w) / 2.0) as i64;
        let n = self.players.len() as i64;
        if n > 0 {
            max += max % n;
        }
        max <= self.units.len() as i64
    }

    // ---------------------------------------------------------------- change listeners

    fn set_unit_xy(&mut self, id: u32, xy: Xy) {
        if let Some(i) = self.unit_index(id) {
            if self.units[i].x != xy.x {
                self.units[i].x = xy.x;
                self.on_unit_xy_changed();
            }
        }
        if let Some(i) = self.unit_index(id) {
            if self.units[i].y != xy.y {
                self.units[i].y = xy.y;
                self.on_unit_xy_changed();
            }
        }
    }

    fn on_unit_xy_changed(&mut self) {
        self.check_cases();
        self.auto_set_wisp_aura(None);
    }

    fn set_unit_health(&mut self, ui: usize, health: i32) {
        if self.units[ui].health == health {
            return;
        }
        self.units[ui].health = health;
        if health <= 0 && self.units[ui].is_commander() {
            if let Some(owner) = self.units[ui].owner_id {
                if let Some(p) = self.player_mut(owner) {
                    p.commander.is_live = false;
                    p.commander.dead_count += 1;
                }
            }
        }
    }

    fn set_unit_xp(&mut self, ui: usize, xp: i32) {
        if self.units[ui].xp == xp {
            return;
        }
        self.units[ui].xp = xp;
        if self.units[ui].is_commander() {
            if let Some(owner) = self.units[ui].owner_id {
                if let Some(p) = self.player_mut(owner) {
                    p.commander.xp = xp;
                }
            }
        }
    }

    fn set_unit_did_move(&mut self, ui: usize, did_move: bool) {
        if self.units[ui].did_move == did_move {
            return;
        }
        self.units[ui].did_move = did_move;
        if self.units[ui].kind == UnitType::Catapult {
            self.units[ui].is_active = !did_move;
        }
    }

    fn auto_set_level(&mut self, ui: usize) {
        self.units[ui].level = level_for(self.units[ui].xp);
    }

    /// `model.autoSetWispAura`. `player` is `Some(owner)` when the original passes
    /// `{playerId}` (an owner of `None` matches no player).
    pub(crate) fn auto_set_wisp_aura(&mut self, player: Option<Option<i32>>) {
        let Some(active) = self.active() else { return };
        let team = match player {
            None => active.team_number,
            Some(id) => match id.and_then(|id| self.player(id)) {
                Some(p) => p.team_number,
                None => return,
            },
        };
        let team_units: Vec<usize> = (0..self.units.len()).filter(|&i| self.units[i].team_number == Some(team)).collect();
        let mut aura: Vec<Xy> = Vec::new();
        for &i in &team_units {
            if self.units[i].kind == UnitType::Wisp {
                aura.extend(self.wisp_aura_map(i));
            }
        }
        for &i in &team_units {
            if self.units[i].kind != UnitType::Wisp {
                let xy = self.units[i].xy();
                self.units[i].under_wisp_aura = aura.contains(&xy);
            }
        }
    }

    // ---------------------------------------------------------------- unit actions

    /// `unit.moveTo`.
    pub(crate) fn move_to(&mut self, id: u32, to: Xy) {
        let Some(ui) = self.unit_index(id) else { return };
        let before = self.units[ui].xy();
        let is_cpu = self.active().is_some_and(|p| p.kind == PlayerKind::Cpu);
        self.move_back = Some(MoveBack { unit: id, saved: self.units[ui].clone() });
        self.events.push(Event::UnitMoved { unit: id, from: before, to });
        self.set_unit_xy(id, to);
        let Some(ui) = self.unit_index(id) else { return };
        self.set_unit_did_move(ui, true);
        let actions = if self.settings.confirm_move && !is_cpu {
            AvailableActions { unit: Some(id), confirm_move: Some(to), undo_move: Some(before), ..Default::default() }
        } else {
            self.auto_set_active_state(ui);
            self.unit_actions(ui)
        };
        self.available_actions = actions;
    }

    fn confirm_move(&mut self, id: u32) {
        let Some(ui) = self.unit_index(id) else { return };
        self.auto_set_active_state(ui);
        self.available_actions = self.unit_actions(ui);
    }

    fn undo_move_action(&mut self, id: u32, before: Xy) {
        let Some(ui) = self.unit_index(id) else { return };
        let from = self.units[ui].xy();
        self.move_back = Some(MoveBack { unit: id, saved: self.units[ui].clone() });
        self.events.push(Event::UnitMoved { unit: id, from, to: before });
        self.set_unit_xy(id, before);
        let Some(ui) = self.unit_index(id) else { return };
        self.set_unit_did_move(ui, false);
        self.available_actions = self.unit_actions(ui);
    }

    /// `unit.attackToXy`.
    pub(crate) fn attack_to_xy(&mut self, id: u32, at: Xy, confirmed: bool) {
        let is_cpu = self.active().is_some_and(|p| p.kind == PlayerKind::Cpu);
        if self.settings.confirm_attack && !confirmed && !is_cpu {
            self.available_actions =
                AvailableActions { unit: Some(id), confirm_attack: Some(at), undo_attack: true, ..Default::default() };
            return;
        }
        self.clear_available_actions();
        if let Some(ei) = self.unit_at(at) {
            let enemy = self.units[ei].id;
            self.attack_to_unit(id, enemy);
            return;
        }
        if let Some(bi) = self.building_at(at) {
            self.attack_to_building(id, bi);
        }
    }

    fn attack_to_unit(&mut self, id: u32, enemy_id: u32) {
        self.move_back = None;
        let (Some(ui), Some(ei)) = (self.unit_index(id), self.unit_index(enemy_id)) else { return };
        self.events.push(Event::Attack { from: self.units[ui].xy(), to: self.units[ei].xy() });
        self.units[ui].is_active = false;
        let atk = self.attack_value(ui, ei, false);
        self.set_unit_health(ei, self.units[ei].health - atk);
        self.set_unit_xp(ui, self.units[ui].xp + atk);
        self.events.push(Event::HealthChanged { unit: enemy_id, at: self.units[ei].xy(), delta: -atk });

        let poison_period = self.units[ui].stats().poison_period;
        if self.units[ei].health > 0 {
            if self.can_strike_back(ei, ui) {
                self.events.push(Event::Attack { from: self.units[ei].xy(), to: self.units[ui].xy() });
                let back = self.attack_value(ei, ui, false);
                self.set_unit_health(ui, self.units[ui].health - back);
                self.set_unit_xp(ei, self.units[ei].xp + back);
                self.events.push(Event::HealthChanged { unit: id, at: self.units[ui].xy(), delta: -back });
                if self.units[ui].health <= 0 {
                    self.add_grave_instead_unit(id);
                    if let Some(ei) = self.unit_index(enemy_id) {
                        self.auto_set_level(ei);
                    }
                } else {
                    self.auto_set_level(ei);
                    self.auto_set_level(ui);
                }
                if let Some(ei) = self.unit_index(enemy_id) {
                    self.units[ei].poison_count += poison_period;
                }
            } else {
                self.units[ei].poison_count += poison_period;
                self.auto_set_level(ui);
            }
        } else {
            self.add_grave_instead_unit(enemy_id);
            if let Some(ui) = self.unit_index(id) {
                self.auto_set_level(ui);
            }
        }
    }

    fn attack_to_building(&mut self, id: u32, bi: usize) {
        self.move_back = None;
        let Some(ui) = self.unit_index(id) else { return };
        self.events.push(Event::Attack { from: self.units[ui].xy(), to: self.buildings[bi].xy() });
        let b = &mut self.buildings[bi];
        b.color = None;
        b.team_number = None;
        b.owner_id = None;
        b.state = BuildingState::Destroyed;
        self.events.push(Event::BuildingChanged { index: bi });
        self.units[ui].is_active = false;
        let xp = self.units[ui].xp + self.units[ui].stats().atk_min;
        self.set_unit_xp(ui, xp);
        self.auto_set_level(ui);
    }

    pub(crate) fn raise(&mut self, id: u32, at: Xy) {
        self.move_back = None;
        let gi = self.grave_at(at);
        self.remove_grave(gi);
        self.clear_available_actions();
        let Some(ui) = self.unit_index(id) else { return };
        self.units[ui].is_active = false;
        let u = &self.units[ui];
        let data = NewUnit {
            kind: "skeleton".into(),
            x: at.x,
            y: at.y,
            owner_id: u.owner_id,
            team_number: u.team_number,
            color: u.color,
        };
        if let Some(new_id) = self.append_unit(data) {
            if let Some(ni) = self.unit_index(new_id) {
                self.units[ni].is_active = false;
            }
        }
    }

    pub(crate) fn fix_building(&mut self, id: u32, bi: usize) {
        self.move_back = None;
        if let Some(ui) = self.unit_index(id) {
            self.units[ui].is_active = false;
        }
        self.clear_available_actions();
        self.buildings[bi].state = BuildingState::Normal;
        self.events.push(Event::BuildingChanged { index: bi });
    }

    pub(crate) fn occupy_building(&mut self, id: u32, bi: usize) {
        self.move_back = None;
        let Some(ui) = self.unit_index(id) else { return };
        self.units[ui].is_active = false;
        self.clear_available_actions();
        let u = &self.units[ui];
        let (color, owner, team) = (u.color, u.owner_id, u.team_number);
        let b = &mut self.buildings[bi];
        b.color = Some(color);
        b.owner_id = owner;
        b.team_number = team;
        self.events.push(Event::BuildingChanged { index: bi });
        self.check_player_defeat();
        self.check_end_mission();
    }

    fn heal_by_building(&mut self, ui: usize, bi: usize) {
        let b = &self.buildings[bi];
        let unit = &self.units[ui];
        let delta = std::cmp::min(DEFAULT_HEALTH - unit.health, b.kind.stats().health_up);
        if delta == 0 {
            return;
        }
        let heals = b.kind.heals_anyone() || unit.team_number == b.team_number;
        if heals {
            self.set_unit_health(ui, self.units[ui].health + delta);
            let u = &self.units[ui];
            self.events.push(Event::HealthChanged { unit: u.id, at: u.xy(), delta });
        }
    }

    fn add_grave_instead_unit(&mut self, id: u32) {
        let Some(ui) = self.unit_index(id) else { return };
        let unit = self.units[ui].clone();
        let grave = Grave { id: self.grave_counter, x: unit.x, y: unit.y, current_time: 1 };
        self.grave_counter += 1;
        self.units.remove(ui);
        self.auto_set_wisp_aura(Some(unit.owner_id));
        self.events.push(Event::UnitRemoved { unit: id, at: unit.xy() });
        self.check_player_defeat();
        self.check_end_mission();
        if unit.stats().without_grave {
            return;
        }
        self.events.push(Event::GraveAdded { at: unit.xy() });
        self.graves.push(grave);
    }

    /// `graves.splice(graves.indexOf(grave), 1)`: a missing grave removes the last one.
    fn remove_grave(&mut self, gi: Option<usize>) {
        let i = match gi {
            Some(i) => i,
            None if !self.graves.is_empty() => self.graves.len() - 1,
            None => return,
        };
        let g = self.graves.remove(i);
        self.events.push(Event::GraveRemoved { at: Xy::new(g.x, g.y) });
    }

    // ---------------------------------------------------------------- input

    pub fn clear_available_actions(&mut self) {
        self.available_actions = AvailableActions::default();
    }

    /// `model.getActionByXY`.
    pub fn action_at(&self, xy: Xy) -> Option<Action> {
        let a = &self.available_actions;
        let unit = a.unit.unwrap_or(0);
        let in_map = xy.x >= 0 && xy.y >= 0 && xy.x < self.map.size.width && xy.y < self.map.size.height;
        if a.path_without_team_unit.contains(&xy) {
            return Some(Action::Move { unit, to: xy });
        }
        if a.confirm_move == Some(xy) {
            return Some(Action::ConfirmMove { unit, at: xy });
        }
        if let Some(before) = a.undo_move {
            if in_map {
                return Some(Action::UndoMove { unit, before });
            }
        }
        if a.confirm_attack == Some(xy) {
            return Some(Action::ConfirmAttack { unit, at: xy });
        }
        if a.undo_attack && in_map {
            return Some(Action::UndoAttack { unit });
        }
        if a.units_under_attack.contains(&xy) {
            return Some(Action::Attack { unit, at: xy });
        }
        if a.graves_to_raise.contains(&xy) {
            return Some(Action::Raise { unit, at: xy });
        }
        if let Some(bi) = a.building_to_fix {
            if self.buildings[bi].xy() == xy {
                return Some(Action::FixBuilding { unit, building: bi });
            }
        }
        if let Some(bi) = a.building_to_occupy {
            if self.buildings[bi].xy() == xy {
                return Some(Action::OccupyBuilding { unit, building: bi });
            }
        }
        if a.open_store == Some(xy) {
            return Some(Action::OpenStore { at: xy });
        }
        None
    }

    /// `model.click`: a tap on a map square by the active human player.
    pub fn click(&mut self, xy: Xy) {
        if let Some(action) = self.action_at(xy) {
            self.do_action(action);
            return;
        }
        let Some(active) = self.active().cloned() else { return };
        if let Some(ui) = self.unit_at(xy) {
            let building = self.building_at(xy);
            let owner = self.units[ui].owner_id;
            if self.units[ui].is_active {
                if owner == Some(active.id) {
                    self.available_actions = self.unit_actions(ui);
                } else {
                    self.clear_available_actions();
                    if let Some(bi) = building {
                        if self.buildings[bi].kind.stats().can_be_store {
                            self.try_to_open_store_by_building(bi);
                        }
                    }
                }
            } else {
                if let Some(bi) = building {
                    let b = &self.buildings[bi];
                    if owner == Some(active.id) && b.kind.stats().can_be_store && b.owner_id == Some(active.id) {
                        self.open_store(xy);
                    }
                }
                self.clear_available_actions();
            }
            return;
        }
        if let Some(bi) = self.building_at(xy) {
            self.try_to_open_store_by_building(bi);
            self.clear_available_actions();
            return;
        }
        self.clear_available_actions();
    }

    pub fn do_action(&mut self, action: Action) {
        match action {
            Action::Move { unit, to } => self.move_to(unit, to),
            Action::ConfirmMove { unit, .. } => self.confirm_move(unit),
            Action::UndoMove { unit, before } => self.undo_move_action(unit, before),
            Action::Attack { unit, at } => self.attack_to_xy(unit, at, false),
            Action::ConfirmAttack { unit, at } => self.attack_to_xy(unit, at, true),
            Action::UndoAttack { unit } => {
                if let Some(ui) = self.unit_index(unit) {
                    self.available_actions = self.unit_actions(ui);
                }
            }
            Action::Raise { unit, at } => self.raise(unit, at),
            Action::FixBuilding { unit, building } => self.fix_building(unit, building),
            Action::OccupyBuilding { unit, building } => self.occupy_building(unit, building),
            Action::OpenStore { at } => self.open_store(at),
        }
    }

    /// Long press on a unit (`detectDblClick`): show its reach without selecting it for action.
    pub fn inspect(&mut self, xy: Xy) {
        let Some(ui) = self.unit_at(xy) else { return };
        let reach = self.attack_map_with_path(ui, false);
        let own = self.active().is_some_and(|p| Some(p.id) == self.units[ui].owner_id);
        if own {
            let mut a = self.unit_actions(ui);
            a.attack_map_with_path = reach;
            self.available_actions = a;
        } else {
            self.clear_available_actions();
            self.available_actions = AvailableActions {
                path_with_team_unit: self.path_with_team_unit(ui, false),
                attack_map_with_path: reach,
                ..Default::default()
            };
        }
    }

    /// The "move back" button: undo the last move of the active human player.
    pub fn move_back(&mut self) {
        let Some(mb) = self.move_back.take() else { return };
        let Some(ui) = self.unit_index(mb.unit) else { return };
        let old = self.units[ui].clone();
        let saved = mb.saved;
        // Backbone's set(attrs) stores every attribute before any change listener runs.
        self.units[ui] = saved.clone();
        self.events.push(Event::UnitMoved { unit: mb.unit, from: old.xy(), to: saved.xy() });
        if old.x != saved.x {
            self.on_unit_xy_changed();
        }
        if old.y != saved.y {
            self.on_unit_xy_changed();
        }
        if let Some(ui) = self.unit_index(mb.unit) {
            if self.units[ui].kind == UnitType::Catapult && old.did_move != saved.did_move {
                self.units[ui].is_active = !saved.did_move;
            }
        }
        self.move_back = None;
        self.click(saved.xy());
    }

    fn open_store(&mut self, at: Xy) {
        if self.store.is_some() {
            return;
        }
        self.clear_available_actions();
        if self.is_units_too_much() {
            self.events.push(Event::TooManyUnits);
            return;
        }
        self.store = Some(at);
        self.events.push(Event::StoreOpened { at });
    }

    fn try_to_open_store_by_building(&mut self, bi: usize) {
        let Some(active) = self.active_player else { return };
        let b = &self.buildings[bi];
        if b.owner_id != Some(active) || !b.kind.stats().can_be_store {
            return;
        }
        self.open_store(b.xy());
    }

    pub fn close_store(&mut self) {
        if self.store.take().is_some() {
            self.events.push(Event::StoreClosed);
        }
    }

    /// Store cards for the active player, in the original order.
    pub fn store_cards(&self) -> Vec<StoreCard> {
        let Some(player) = self.active() else { return Vec::new() };
        let restriction = self.map.available_store_units.as_ref();
        UnitType::ALL
            .iter()
            .copied()
            .filter(|t| !t.stats().can_not_be_buy)
            .filter(|t| !t.is_commander() || Some(*t) == player.commander.name)
            .map(|t| {
                let mut cost = t.stats().cost;
                if t.is_commander() {
                    cost += player.commander.dead_count * COMMANDER_ADDED_COST;
                }
                let available = t.is_commander() || restriction.is_none_or(|r| r.iter().any(|n| n == t.name()));
                StoreCard { kind: t, cost, available }
            })
            .collect()
    }

    /// Buy a unit in the open store for the active human player.
    pub fn buy(&mut self, kind: UnitType) -> bool {
        let (Some(at), Some(player)) = (self.store, self.active_player) else { return false };
        let bought = self.buy_unit(player, kind, at);
        if bought && self.is_units_too_much() {
            self.close_store();
        }
        bought
    }

    /// `UnitStoreView.buyUnit`, shared by people and the CPU.
    pub(crate) fn buy_unit(&mut self, player_id: i32, kind: UnitType, at: Xy) -> bool {
        let Some(player) = self.players.iter().chain(self.removed_players.iter()).find(|p| p.id == player_id).cloned() else {
            return false;
        };
        let owned = self.units_by_owner(player_id).len();
        let mut cost = i64::from(kind.stats().cost);
        if kind.is_commander() {
            cost += i64::from(player.commander.dead_count * COMMANDER_ADDED_COST);
        }
        if owned >= self.unit_limit as usize || cost > player.money || (player.commander.is_live && kind.is_commander()) {
            return false;
        }
        if let Some(p) = self.any_player_mut(player_id) {
            p.money -= cost;
        }

        let (w, h) = self.size();
        let mut free: Vec<(Xy, f64)> = Vec::new();
        for x in 0..w {
            for y in 0..h {
                let xy = Xy::new(x, y);
                if self.unit_at(xy).is_none() {
                    free.push((xy, path_size(at, xy)));
                }
            }
        }
        if free.is_empty() {
            return false;
        }
        js_sort(&mut free, |a, b| a.1 - b.1);
        let first = free[0].1;
        let mut nearest: Vec<(Xy, f64)> = free.into_iter().filter(|(_, d)| (first - d).abs() < 0.00001).collect();
        assort(&mut nearest, self.rng.as_mut());
        let team = Some(player.team_number);
        let wanted: Vec<Xy> =
            self.buildings.iter().filter(|b| b.team_number != team && b.kind.is_wanted()).map(Building::xy).collect();
        let mut ranked: Vec<(Xy, f64)> = nearest
            .into_iter()
            .map(|(xy, _)| (xy, wanted.iter().fold(f64::INFINITY, |m, b| m.min(path_size(xy, *b)))))
            .collect();
        js_sort(&mut ranked, |a, b| a.1 - b.1);
        let target = ranked[0].0;
        if self.move_back.as_ref().is_some_and(|mb| mb.saved.xy() == target) {
            self.move_back = None;
        }
        self.append_unit(NewUnit {
            kind: kind.name().into(),
            x: target.x,
            y: target.y,
            owner_id: Some(player_id),
            team_number: team,
            color: player.color,
        });
        true
    }

    // ---------------------------------------------------------------- turns

    /// End the active player's turn (`model.newTurn`).
    pub fn end_turn(&mut self) {
        self.close_store();
        self.new_turn();
    }

    pub(crate) fn new_turn(&mut self) {
        self.trace_point("newTurn");
        self.cpu = None;
        self.set_active_player();
        let earn = self.grab_building_earn();
        self.start_turn(false);
        let Some(active) = self.active().cloned() else { return };
        if active.kind == PlayerKind::Cpu {
            self.events.push(Event::TurnStarted { player_id: active.id, color: active.color, earn: None });
        } else if self.has_cases_to_do() {
            self.events.push(Event::TurnStarted { player_id: active.id, color: active.color, earn: Some(earn) });
            self.check_cases();
        } else {
            self.events.push(Event::TurnStarted { player_id: active.id, color: active.color, earn: Some(earn) });
            if self.settings.auto_save {
                self.events.push(Event::AutoSave);
            }
        }
    }

    fn set_active_player(&mut self) {
        let idx = self.active_player.and_then(|id| self.players.iter().position(|p| p.id == id));
        let next = match idx {
            Some(i) if i + 1 < self.players.len() => i + 1,
            _ => 0,
        };
        self.active_player = self.players.get(next).map(|p| p.id);
    }

    fn start_turn(&mut self, start_game: bool) {
        self.move_back = None;
        self.increase_turn_counter();
        self.clear_available_actions();
        for ui in 0..self.units.len() {
            self.units[ui].is_active = true;
            self.set_unit_did_move(ui, false);
            let u = &mut self.units[ui];
            u.did_attack = false;
            u.got_building = false;
            u.fixed_building = false;
        }
        if !start_game {
            self.health_by_buildings();
            self.set_grave_state();
            for u in self.units.iter_mut() {
                if u.poison_count != 0 {
                    u.poison_count -= 1;
                }
            }
        }
        if self.active().is_some_and(|p| p.kind == PlayerKind::Cpu) {
            self.cpu_pending = true;
        }
    }

    fn increase_turn_counter(&mut self) {
        self.turn_count += 1;
        let first = self.players.first().map(|p| p.id);
        if self.active_player.is_some() && self.active_player == first {
            self.circle_count += 1;
        }
    }

    fn grab_building_earn(&mut self) -> i64 {
        let Some(id) = self.active_player else { return 0 };
        let earn: i64 = self.buildings_by_owner(id).iter().map(|&b| self.buildings[b].kind.stats().earn.unwrap_or(0)).sum();
        if let Some(p) = self.active_mut() {
            p.money += earn;
        }
        earn
    }

    fn health_by_buildings(&mut self) {
        let Some(active) = self.active_player else { return };
        for ui in 0..self.units.len() {
            if self.units[ui].owner_id != Some(active) {
                continue;
            }
            if let Some(bi) = self.building_at(self.units[ui].xy()) {
                self.heal_by_building(ui, bi);
            }
        }
    }

    fn set_grave_state(&mut self) {
        let mut stay = Vec::new();
        for mut g in std::mem::take(&mut self.graves) {
            g.current_time += 1;
            if g.current_time > GRAVE_MAX_TTL {
                self.events.push(Event::GraveRemoved { at: Xy::new(g.x, g.y) });
            } else {
                stay.push(g);
            }
        }
        self.graves = stay;
    }

    // ---------------------------------------------------------------- victory and defeat

    pub fn player_has_castle(&self, id: i32) -> bool {
        self.buildings.iter().any(|b| b.owner_id == Some(id) && b.kind == BuildingType::Castle)
    }

    pub fn player_has_commander(&self, id: i32) -> bool {
        self.players
            .iter()
            .chain(self.removed_players.iter())
            .find(|p| p.id == id)
            .is_some_and(|p| p.commander.is_live)
    }

    fn player_is_defeat(&self, p: &Player) -> bool {
        !(self.player_has_castle(p.id) || p.commander.is_live)
    }

    /// `checkPlayerDefeat`, for skirmish and user maps. Returns true when the game ended.
    fn check_player_defeat(&mut self) -> bool {
        if !matches!(self.map.map_type, MapType::Skirmish | MapType::UserMap) {
            return false;
        }
        let mut looser: Option<usize> = None;
        for (i, p) in self.players.iter().enumerate() {
            if self.player_is_defeat(p) {
                looser = Some(i);
            }
        }
        let Some(li) = looser else { return false };
        let looser = self.players.remove(li);
        self.removed_players.push(looser.clone());

        let team: Vec<usize> = (0..self.players.len()).filter(|&i| self.players[i].team_number == looser.team_number).collect();
        let all_cpu = self.players.iter().all(|p| p.kind == PlayerKind::Cpu);

        if !team.is_empty() {
            let share = looser.money.div_euclid(team.len() as i64);
            for &i in &team {
                self.players[i].money += share;
            }
            let heir = self.players[team[0]].clone();
            for bi in self.buildings_by_owner(looser.id) {
                self.buildings[bi].color = Some(heir.color);
                self.buildings[bi].owner_id = Some(heir.id);
                self.events.push(Event::BuildingChanged { index: bi });
            }
            for ui in self.units_by_owner(looser.id) {
                let u = &mut self.units[ui];
                u.color = heir.color;
                u.team_number = Some(heir.team_number);
                u.owner_id = Some(heir.id);
            }
            if all_cpu {
                self.is_end_game = true;
                self.events.push(Event::GameOver { victory: false, then: AfterGame::BackToMenu });
            } else {
                self.events.push(Event::PlayerDefeated { color: looser.color });
            }
            return false;
        }

        let mut teams: Vec<i32> = Vec::new();
        for p in &self.players {
            if !teams.contains(&p.team_number) {
                teams.push(p.team_number);
            }
        }
        if teams.len() == 1 {
            self.is_end_game = true;
            self.events.push(Event::GameOver { victory: !all_cpu, then: AfterGame::BackToMenu });
            return true;
        }

        self.events.push(Event::PlayerDefeated { color: looser.color });
        for bi in self.buildings_by_owner(looser.id) {
            let b = &mut self.buildings[bi];
            b.owner_id = None;
            b.team_number = None;
            b.color = None;
            self.events.push(Event::BuildingChanged { index: bi });
        }
        for ui in self.units_by_owner(looser.id) {
            let u = &mut self.units[ui];
            u.color = Color::Gray;
            u.team_number = None;
            u.owner_id = None;
        }
        false
    }

    /// `checkEndMission`, for missions.
    fn check_end_mission(&mut self) -> bool {
        if self.map.map_type != MapType::Mission {
            return false;
        }
        if self.check_cases() {
            return false;
        }
        let wins = self.map.win.clone().unwrap_or_default();
        let is_win = wins.iter().all(|w| self.check_detect(w, None));
        if is_win {
            self.is_end_game = true;
            self.events.push(Event::MissionComplete {
                js_map_key: self.js_map_key.clone(),
                open_maps: self.map.open_maps.clone().unwrap_or_default(),
            });
            self.events.push(Event::Briefing { name: "endBriefing".into() });
            return true;
        }
        let defeats = self.map.defeat.clone().unwrap_or_default();
        if defeats.iter().any(|d| self.check_detect(d, None)) {
            self.is_end_game = true;
            self.events.push(Event::GameOver { victory: false, then: AfterGame::Restart });
            return true;
        }
        false
    }

    // ---------------------------------------------------------------- mission scripts

    fn pending(cases: &Option<Vec<Case>>) -> Vec<usize> {
        cases.as_ref().map_or(Vec::new(), |c| (0..c.len()).filter(|&i| c[i].is_done == Some(false)).collect())
    }

    fn case(&self, list: CaseList, i: usize) -> &Case {
        match list {
            CaseList::Cases => &self.map.cases.as_ref().unwrap()[i],
            CaseList::Ordered => &self.map.ordered_cases.as_ref().unwrap()[i],
            CaseList::Unordered => &self.map.unordered_cases.as_ref().unwrap()[i],
        }
    }

    fn case_mut(&mut self, list: CaseList, i: usize) -> &mut Case {
        match list {
            CaseList::Cases => &mut self.map.cases.as_mut().unwrap()[i],
            CaseList::Ordered => &mut self.map.ordered_cases.as_mut().unwrap()[i],
            CaseList::Unordered => &mut self.map.unordered_cases.as_mut().unwrap()[i],
        }
    }

    /// `model.checkCases`: run mission events whose conditions now hold.
    fn check_cases(&mut self) -> bool {
        let unordered = Self::pending(&self.map.unordered_cases);
        let the_case = Self::pending(&self.map.cases).first().copied();
        let ordered = Self::pending(&self.map.ordered_cases).first().copied();
        for i in unordered {
            if !self.check_case(CaseList::Unordered, i) {
                continue;
            }
            self.run_case(CaseList::Unordered, i);
        }
        if let Some(i) = the_case {
            if self.check_case(CaseList::Cases, i) {
                self.run_case(CaseList::Cases, i);
                return true;
            }
        }
        if let Some(i) = ordered {
            if self.check_case(CaseList::Ordered, i) {
                self.run_case(CaseList::Ordered, i);
                return true;
            }
        }
        false
    }

    fn has_cases_to_do(&self) -> bool {
        let mut has = false;
        for i in Self::pending(&self.map.unordered_cases) {
            has = has || self.check_case(CaseList::Unordered, i);
        }
        if let Some(i) = Self::pending(&self.map.cases).first() {
            has = has || self.check_case(CaseList::Cases, *i);
        }
        has
    }

    fn run_case(&mut self, list: CaseList, i: usize) {
        let actions = self.case(list, i).actions.clone();
        for action in actions {
            match action.as_str() {
                "appendUnits" => {
                    for u in self.case(list, i).units.clone() {
                        self.append_unit_near_from(&u);
                    }
                }
                "showBriefing" => {
                    if let Some(name) = self.case(list, i).briefing_name.clone() {
                        self.events.push(Event::Briefing { name });
                    }
                }
                _ => {}
            }
            self.case_mut(list, i).is_done = Some(true);
        }
    }

    fn check_case(&self, list: CaseList, i: usize) -> bool {
        let c = self.case(list, i);
        self.check_detect(&c.detect, Some(c))
    }

    /// `model.checkState`.
    fn check_detect(&self, detect: &str, case: Option<&Case>) -> bool {
        let player_units = || self.units.iter().filter(|u| u.owner_id == Some(0));
        match detect {
            "turnCount" => case.and_then(|c| c.turn_count).is_some_and(|t| f64::from(self.turn_count) >= t),
            "allCastles" => self.buildings.iter().filter(|b| b.kind == BuildingType::Castle).all(|b| b.owner_id == Some(0)),
            "noEnemyUnit" => !self.units.iter().any(|u| u.owner_id == Some(1)),
            "commanderIsDead" => self.player(0).is_some_and(|p| !p.commander.is_live),
            "crystalIsDead" => !player_units().any(|u| u.kind == UnitType::Crystal),
            "unitOnPlace" => {
                let places = case.map_or(&[][..], |c| &c.place[..]);
                player_units().any(|u| places.iter().any(|p| u.x >= p.x1 && u.x <= p.x2 && u.y >= p.y1 && u.y <= p.y2))
            }
            "allUnorderedCasesIsDone" => Self::pending(&self.map.unordered_cases).is_empty(),
            "allOrderedCasesIsDone" => Self::pending(&self.map.ordered_cases).is_empty(),
            _ => false,
        }
    }

    fn append_unit_near_from(&mut self, data: &MapUnit) {
        let Some(player) = data.owner_id.and_then(|id| self.player(id)).cloned() else { return };
        let (w, h) = self.size();
        let target = Xy::new(data.x, data.y);
        let mut free: Vec<Xy> = Vec::new();
        for x in 0..w {
            for y in 0..h {
                let xy = Xy::new(x, y);
                if self.unit_at(xy).is_none() {
                    free.push(xy);
                }
            }
        }
        js_sort(&mut free, |a, b| path_size(target, *a) - path_size(target, *b));
        let Some(first) = free.first().copied() else { return };
        self.append_unit(NewUnit {
            kind: data.kind.clone(),
            x: first.x,
            y: first.y,
            owner_id: data.owner_id,
            team_number: Some(player.team_number),
            color: player.color,
        });
    }

    // ---------------------------------------------------------------- tracing

    pub(crate) fn trace_point(&mut self, at: &str) {
        if self.trace.is_some() {
            let snap = self.snapshot(at);
            if let Some(t) = self.trace.as_mut() {
                t.push(snap);
            }
        }
    }

    /// State in the shape the JavaScript harness records.
    pub fn snapshot(&self, at: &str) -> Value {
        json!({
            "at": at,
            "turnCount": self.turn_count,
            "circleCount": self.circle_count,
            "activePlayer": self.active_player,
            "isEndGame": self.is_end_game,
            "players": self.players.iter().map(|p| json!({
                "id": p.id, "money": p.money, "team": p.team_number,
                "commander": [p.commander.is_live, p.commander.name.map(UnitType::name), p.commander.xp, p.commander.dead_count],
            })).collect::<Vec<_>>(),
            "units": self.units.iter().map(|u| json!([
                u.id, u.kind.name(), u.x, u.y, u.owner_id, u.team_number, u.color.name(), u.health, u.xp, u.level,
                u.is_active, u.did_move, u.poison_count, u.under_wisp_aura,
            ])).collect::<Vec<_>>(),
            "buildings": self.buildings.iter().map(|b| json!([
                b.kind.name(), b.x, b.y, matches!(b.state, BuildingState::Destroyed), b.owner_id, b.team_number,
            ])).collect::<Vec<_>>(),
            "graves": self.graves.iter().map(|g| json!([g.x, g.y, g.current_time])).collect::<Vec<_>>(),
        })
    }

    pub(crate) fn rng(&mut self) -> &mut dyn Random {
        self.rng.as_mut()
    }
}

/// Everything needed to resume a battle (`getDataToSave`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveGame {
    pub map: MapDef,
    pub args: BattleArgs,
    pub players: Vec<Player>,
    pub removed_players: Vec<Player>,
    pub active_player: Option<i32>,
    pub buildings: Vec<Building>,
    pub units: Vec<Unit>,
    pub graves: Vec<Grave>,
    pub turn_count: u32,
    pub circle_count: u32,
    pub unit_counter: u32,
    pub grave_counter: u32,
    pub settings: Settings,
}

impl Battle {
    pub fn to_save(&self) -> SaveGame {
        SaveGame {
            map: self.map.clone(),
            args: self.args.clone(),
            players: self.players.clone(),
            removed_players: self.removed_players.clone(),
            active_player: self.active_player,
            buildings: self.buildings.clone(),
            units: self.units.clone(),
            graves: self.graves.clone(),
            turn_count: self.turn_count,
            circle_count: self.circle_count,
            unit_counter: self.unit_counter,
            grave_counter: self.grave_counter,
            settings: self.settings.clone(),
        }
    }

    /// Resume a saved battle where it was left. A CPU player to move starts its turn again.
    pub fn from_save(save: SaveGame, rng: Box<dyn Random>) -> Battle {
        let cpu_pending = save
            .active_player
            .and_then(|id| save.players.iter().find(|p| p.id == id))
            .is_some_and(|p| p.kind == PlayerKind::Cpu);
        Battle {
            terrain: TerrainGrid::from_map(&save.map),
            js_map_key: save.args.js_map_key.clone(),
            unit_limit: save.args.unit_limit,
            players: save.players,
            removed_players: save.removed_players,
            active_player: save.active_player,
            buildings: save.buildings,
            units: save.units,
            graves: save.graves,
            turn_count: save.turn_count,
            circle_count: save.circle_count,
            is_end_game: false,
            available_actions: AvailableActions::default(),
            move_back: None,
            store: None,
            settings: save.settings,
            unit_counter: save.unit_counter,
            grave_counter: save.grave_counter,
            events: Vec::new(),
            cpu: None,
            cpu_pending,
            rng,
            trace: None,
            map: save.map,
            args: save.args,
        }
    }

    /// A fresh copy of this battle from its setup (`restartBattle`).
    pub fn restart(&self, rng: Box<dyn Random>) -> Battle {
        Battle::new(self.map_for_restart(), self.args.clone(), self.settings.clone(), rng)
    }

    fn map_for_restart(&self) -> MapDef {
        let mut map = self.map.clone();
        for list in [&mut map.cases, &mut map.ordered_cases, &mut map.unordered_cases].into_iter().flatten() {
            for c in list.iter_mut() {
                if c.is_done.is_some() {
                    c.is_done = Some(false);
                }
            }
        }
        map
    }
}

#[derive(Clone, Copy)]
enum CaseList {
    Cases,
    Ordered,
    Unordered,
}

/// Data for `model.appendUnit`.
pub(crate) struct NewUnit {
    pub kind: String,
    pub x: i32,
    pub y: i32,
    pub owner_id: Option<i32>,
    pub team_number: Option<i32>,
    pub color: Color,
}

/// `autoSetLevel`: the highest level whose threshold the experience reaches.
pub fn level_for(xp: i32) -> i32 {
    let mut level = 0;
    for (i, point) in LEVEL_LIST.iter().enumerate() {
        if xp >= *point {
            level = i as i32;
        }
    }
    level
}
