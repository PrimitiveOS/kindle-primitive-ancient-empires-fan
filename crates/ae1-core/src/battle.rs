//! The battle: `battle-controller.js`, the units (`base-unit.js` and its
//! subclasses) and the store's buying (`store-view.js`).
//!
//! The original runs its animations on `setTimeout`, and game state changes
//! inside those callbacks (an attack lands after its animation, the CPU moves
//! after showing its path). Those callbacks are kept here as a queue of timers
//! with their delays, run in the order the browser would run them; the front
//! end decides how long to wait before running the next one.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use ae2_core::jsort::js_sort;
use ae2_core::rng::Random;
use serde::{Deserialize, Serialize};

use crate::data::{
    timers, Action, BuildingKind, Terrain, Timers, UnitKind, AURA_ATTACK, DEFAULT_HEALTH, GRAVE_TURNS, LEVEL_ATTACK_BONUS,
    LEVEL_UP, POISON_DEF, WATER_FLOW_DEFENCE,
};
use crate::map::MapDef;
use crate::missions;
use crate::path::{self, Xy};

/// The x and y of a unit the CPU lifts off the map for a moment (`-Infinity`).
pub const OFF: i32 = i32::MIN;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Color {
    #[serde(rename = "blue")]
    Blue,
    #[serde(rename = "red")]
    Red,
}

impl Color {
    pub fn name(self) -> &'static str {
        match self {
            Color::Blue => "blue",
            Color::Red => "red",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayerKind {
    #[serde(rename = "human")]
    Human,
    #[serde(rename = "cpu")]
    Cpu,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Player {
    pub id: i32,
    pub kind: PlayerKind,
    pub color: Color,
    pub gold: i64,
    /// `boughtList`: units bought in the store (mission 2 counts them).
    pub bought: Vec<UnitKind>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Unit {
    pub id: u32,
    pub kind: UnitKind,
    pub x: i32,
    pub y: i32,
    pub player_id: i32,
    pub color: Color,
    pub health: f64,
    pub level: u32,
    pub damage_given: f64,
    pub damage_received: f64,
    /// `wasMove`, `wasAttack`, `wasGetBuilding`, `wasUpBones`; `None` until first set.
    pub flags: [Option<bool>; 3],
    pub was_poisoned: bool,
    pub under_wisp_aura: bool,
    pub not_create_grave: bool,
    pub life_after_dead: u32,
    /// The health the view shows (`.js-health`), for the change marks.
    pub shown_health: f64,
}

impl Unit {
    fn new(id: u32, kind: UnitKind, x: i32, y: i32, player_id: i32, color: Color) -> Unit {
        Unit {
            id,
            kind,
            x,
            y,
            player_id,
            color,
            health: DEFAULT_HEALTH,
            level: 0,
            damage_given: 0.0,
            damage_received: 0.0,
            flags: [None; 3],
            was_poisoned: false,
            under_wisp_aura: false,
            not_create_grave: kind.info().not_create_grave,
            life_after_dead: 0,
            shown_health: DEFAULT_HEALTH,
        }
    }

    pub fn xy(&self) -> Xy {
        Xy::new(self.x, self.y)
    }

    /// How many flags `defaultList` has: move and attack, and the unit's own action.
    fn flag_count(&self) -> usize {
        if self.kind.info().extra_action.is_some() {
            3
        } else {
            2
        }
    }

    pub fn was_move(&self) -> bool {
        self.flags[0] == Some(true)
    }
    pub fn was_attack(&self) -> bool {
        self.flags[1] == Some(true)
    }
    pub fn was_extra(&self) -> bool {
        self.flags[2] == Some(true)
    }

    /// `setEndTurn`
    pub fn set_end_turn(&mut self) {
        for i in 0..self.flag_count() {
            self.flags[i] = Some(true);
        }
    }

    /// `isEndTurn`: every flag set (an unset flag counts as not done).
    pub fn is_end_turn(&self) -> bool {
        (0..self.flag_count()).all(|i| self.flags[i] == Some(true))
    }

    /// `setDefaultProperties`
    fn set_default_properties(&mut self) {
        for i in 0..self.flag_count() {
            self.flags[i] = Some(false);
        }
        self.was_poisoned = false;
        self.under_wisp_aura = false;
    }

    /// `setLevel`
    fn set_level(&mut self) {
        let attacks = self.damage_given / self.kind.info().atk;
        let mut level = 0;
        for (i, point) in LEVEL_UP.iter().enumerate() {
            if *point > attacks {
                break;
            }
            level = i as u32 + 1;
        }
        self.level = level;
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Building {
    pub kind: BuildingKind,
    pub x: i32,
    pub y: i32,
    pub player_id: Option<i32>,
    pub color: Option<Color>,
}

impl Building {
    pub fn xy(&self) -> Xy {
        Xy::new(self.x, self.y)
    }
}

/// Text the front end looks up in the language table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Text {
    /// A top-level key (`youWin`, `thanks`, `objective`).
    Key(&'static str),
    /// `missions.<map>.<key>`
    Mission(&'static str, &'static str),
    /// `X <missions.<map>.<key>>` in red: a lost mission's reason.
    Failed(&'static str, &'static str),
    /// `<color>Turn`
    Turn(Color),
    /// `<color>Win`
    Win(Color),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoteKind {
    /// A banner at the edge of the screen; it hides after 7 seconds.
    Banner,
    /// A box in the middle; it hides after 21 seconds.
    Alert,
    /// The turn banner (`n-turn`).
    Turn(Color),
}

/// What happens when a notification hides (`onHide`).
#[derive(Clone, Debug, PartialEq)]
pub enum OnHide {
    /// The mission's opening story (`map.notification`), shown once.
    MissionIntro,
    EndGame(EndGame),
    /// Leave the battle (`quitMission`).
    Quit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub kind: NoteKind,
    pub header: Option<Text>,
    pub text: Option<Text>,
    /// A portrait, `img/face/<name>.png`; `right` puts it on the right.
    pub face: Option<(&'static str, bool)>,
    pub on_hide: Option<OnHide>,
}

impl Note {
    pub fn banner(text: Text, face: &'static str, right: bool) -> Note {
        Note { kind: NoteKind::Banner, header: None, text: Some(text), face: Some((face, right)), on_hide: None }
    }
    pub fn alert(header: Option<Text>, text: Text) -> Note {
        Note { kind: NoteKind::Alert, header, text: Some(text), face: None, on_hide: None }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EndGame {
    pub message: Text,
    pub winner: Option<i32>,
    pub next_mission: Option<u32>,
}

/// Things the front end shows that are not state.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `goToXY`: bring a square into view.
    Focus(Xy),
    /// `showAttackAnimation`: a skull flies from one square to the other.
    Attack(Xy, Xy),
    /// `moveUnit`: a unit glides from one square to the other.
    Moved(u32, Xy, Xy),
    /// The health shown on a unit changed by this much (`.delta-health`).
    Health(Xy, f64),
    /// `pushNewMission`
    OpenMission(&'static str),
    /// The battle should end (`quitMission`).
    Quit,
}

/// A `setTimeout` callback of the original.
#[derive(Clone, Debug)]
enum Timer {
    /// `attackUnit`: the attack lands.
    Hit { active: u32, passive: u32 },
    /// The answer of the attacked unit lands.
    Counter { active: u32, passive: u32 },
    /// `endAction` and `wispAction` after a human attack.
    EndAction,
    /// A CPU scenario after its path was shown: move.
    CpuMove { unit: u32, scenario: crate::cpu::Scenario },
    /// The CPU scenario's action, after the move.
    CpuAct { unit: u32, scenario: crate::cpu::Scenario, move_delay: f64 },
    /// `cpu.run()` again.
    CpuRun,
    /// `view.endTurn({ force: true })`
    CpuEndTurn,
}

#[derive(Clone, Debug)]
struct Pending {
    at: f64,
    seq: u64,
    timer: Timer,
}

/// What the view shows around the selected unit.
#[derive(Clone, Debug, Default)]
pub struct Highlight {
    /// `highlightPath`: the squares and the colour of their owner.
    pub path: Vec<Xy>,
    pub path_color: Option<Color>,
    /// `highlightUnit`
    pub unit: Option<u32>,
    /// `showUnitsUnderAttack`
    pub attack: Vec<Xy>,
    /// `showGravesForUp`
    pub graves: Vec<Xy>,
    /// `showGetBuilding`
    pub get_building: Option<Xy>,
    /// `showGoToStore`: tap the castle again to open the store.
    pub go_to_store: Option<Xy>,
}

/// The status bar's armour and damage (`showUnitInfo`, `showPlaceInfo`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Info {
    pub armor: f64,
    /// `None` shows `X`.
    pub damage: Option<f64>,
}

pub struct Battle {
    pub map: MapDef,
    terrain: HashMap<(i32, i32), Terrain>,
    pub players: Vec<Player>,
    pub units: BTreeMap<u32, Unit>,
    /// `unitsRIP`
    pub graves: BTreeMap<u32, Unit>,
    pub buildings: Vec<Building>,
    unit_counter: u32,
    pub active: usize,
    started: bool,
    pub step_count: f64,
    pub focused: Option<u32>,
    /// `unitAvailableActions`, in insertion order.
    pub actions: Vec<(Xy, Action)>,
    /// The castle whose store is open.
    pub store: Option<Xy>,
    pub highlight: Highlight,
    pub info: Info,
    /// `showEndUnitTurn`: units drawn see-through until the turn ends.
    pub ended: BTreeSet<u32>,
    /// `setState('disable')`: an attack is being shown.
    pub disabled: bool,
    /// `activeButtons(false)`: the CPU is playing.
    pub cpu_running: bool,
    pub timers: Timers,
    queue: Vec<Pending>,
    now: f64,
    seq: u64,
    pub rng: Box<dyn Random>,
    pub notes: VecDeque<Note>,
    pub end: Option<EndGame>,
    /// A mission ended (its story may still be showing); nothing else happens.
    pub finished: bool,
    pub events: Vec<Event>,
    pub steps_done: Vec<bool>,
    pub was_notification: bool,
    /// Trace of `cpu.run` calls, for the parity check.
    pub trace: Option<Vec<serde_json::Value>>,
}

impl Battle {
    pub fn new(map: MapDef, players: Vec<Player>, speed: u32, rng: Box<dyn Random>) -> Battle {
        let terrain = map.terrain_grid();
        let steps = missions::steps(&map.js_name).len();
        let mut b = Battle {
            terrain,
            players,
            units: BTreeMap::new(),
            graves: BTreeMap::new(),
            buildings: Vec::new(),
            unit_counter: 0,
            active: 0,
            started: false,
            step_count: 0.0,
            focused: None,
            actions: Vec::new(),
            store: None,
            highlight: Highlight::default(),
            info: Info::default(),
            ended: BTreeSet::new(),
            disabled: false,
            cpu_running: false,
            timers: timers(speed),
            queue: Vec::new(),
            now: 0.0,
            seq: 0,
            rng,
            notes: VecDeque::new(),
            end: None,
            finished: false,
            events: Vec::new(),
            steps_done: vec![false; steps],
            was_notification: false,
            trace: None,
            map,
        };
        // setMapForView
        for u in b.map.units.clone() {
            let Some(kind) = UnitKind::from_type(&u.kind) else { continue };
            let color = b.player(u.player_id).map_or(Color::Blue, |p| p.color);
            b.append_unit(kind, u.x, u.y, u.player_id, color);
        }
        for bd in b.map.buildings.clone() {
            let color = bd.player_id.and_then(|id| b.player(id).map(|p| p.color));
            b.buildings.push(Building { kind: bd.kind, x: bd.x, y: bd.y, player_id: bd.player_id, color });
        }
        b
    }

    /// `startBattle`
    pub fn start(&mut self) {
        self.step();
        self.get_first_building();
        if let Some(u) = self.units.values().find(|u| u.player_id == self.active_player().id) {
            self.events.push(Event::Focus(u.xy()));
        }
    }

    pub fn player(&self, id: i32) -> Option<&Player> {
        self.players.iter().find(|p| p.id == id)
    }

    pub fn active_player(&self) -> &Player {
        &self.players[self.active]
    }

    pub fn terrain_at(&self, x: i32, y: i32) -> Option<Terrain> {
        self.terrain.get(&(x, y)).copied()
    }

    pub fn building_at(&self, xy: Xy) -> Option<usize> {
        self.buildings.iter().position(|b| b.x == xy.x && b.y == xy.y)
    }

    /// `getUnitsByCoordinates`
    pub fn units_at(&self, xy: Xy) -> Vec<u32> {
        self.units.values().filter(|u| u.x == xy.x && u.y == xy.y).map(|u| u.id).collect()
    }

    pub fn now(&self) -> f64 {
        self.now
    }

    // ------------------------------------------------------------ timers

    fn later(&mut self, delay: f64, timer: Timer) {
        self.seq += 1;
        self.queue.push(Pending { at: self.now + delay, seq: self.seq, timer });
    }

    /// Milliseconds until the next timer, if any.
    pub fn next_timer(&self) -> Option<f64> {
        self.queue.iter().map(|p| p.at).fold(None, |m: Option<f64>, at| Some(m.map_or(at, |m| m.min(at)))).map(|at| at - self.now)
    }

    pub fn has_timers(&self) -> bool {
        !self.queue.is_empty()
    }

    /// `util.clearTimeouts`
    fn clear_timers(&mut self) {
        self.queue.clear();
    }

    /// Run the next timer.
    pub fn run_timer(&mut self) -> bool {
        let Some(i) = self
            .queue
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.at.total_cmp(&b.1.at).then(a.1.seq.cmp(&b.1.seq)))
            .map(|(i, _)| i)
        else {
            return false;
        };
        let p = self.queue.remove(i);
        self.now = p.at;
        match p.timer {
            Timer::Hit { active, passive } => self.hit(active, passive),
            Timer::Counter { active, passive } => self.counter(active, passive),
            Timer::EndAction => {
                self.end_action();
                self.wisp_action();
            }
            Timer::CpuMove { unit, scenario } => crate::cpu::after_show_path(self, unit, scenario),
            Timer::CpuAct { unit, scenario, move_delay } => crate::cpu::act(self, unit, scenario, move_delay),
            Timer::CpuRun => crate::cpu::run(self),
            Timer::CpuEndTurn => self.end_turn(),
        }
        true
    }

    pub(crate) fn schedule_cpu_move(&mut self, unit: u32, scenario: crate::cpu::Scenario) {
        let d = self.timers.show_path;
        self.later(d, Timer::CpuMove { unit, scenario });
    }

    pub(crate) fn schedule_cpu_act(&mut self, unit: u32, scenario: crate::cpu::Scenario, move_delay: f64) {
        self.later(move_delay, Timer::CpuAct { unit, scenario, move_delay });
    }

    pub(crate) fn schedule_cpu_run(&mut self, delay: f64) {
        self.later(delay, Timer::CpuRun);
    }

    pub(crate) fn schedule_cpu_end_turn(&mut self) {
        let d = self.timers.end_turn;
        self.later(d, Timer::CpuEndTurn);
    }

    // ------------------------------------------------------------ units

    /// `appendUnit` (and the view's `appendUnit`).
    pub fn append_unit(&mut self, kind: UnitKind, x: i32, y: i32, player_id: i32, color: Color) -> u32 {
        let id = self.unit_counter;
        self.units.insert(id, Unit::new(id, kind, x, y, player_id, color));
        self.unit_counter += 1;
        id
    }

    /// `getAvailablePath`: where a unit can move (its own and other units' squares left out).
    pub fn available_path(&self, id: u32) -> Vec<Xy> {
        let Some(unit) = self.units.get(&id) else { return Vec::new() };
        let info = unit.kind.info();
        let lookup = |x: i32, y: i32| self.terrain_at(x, y);
        let mut path = path::find(Some(&lookup), info.run_type, unit.x, unit.y, info.mov - 1.0);
        let (w, h) = (self.map.size.width, self.map.size.height);
        for other in self.units.values() {
            let (x, y) = (other.x, other.y);
            path.retain(|p| !(p.x == x && p.y == y) && !(p.x >= w || p.x < 0 || p.y >= h || p.y < 0));
        }
        if unit.kind == UnitKind::Wizard {
            // a wizard does not step onto graves
            path.retain(|p| !self.graves.values().any(|g| g.x == p.x && g.y == p.y));
        }
        path
    }

    /// `findUnitsUnderAttack`: enemy units in range, in walk order.
    pub fn units_under_attack(&self, id: u32) -> Vec<u32> {
        let Some(unit) = self.units.get(&id) else { return Vec::new() };
        let range = path::find(None, unit.kind.info().run_type, unit.x, unit.y, unit.kind.info().attack_range);
        let mut found = Vec::new();
        for sq in range {
            for other in self.units.values() {
                if other.x == sq.x && other.y == sq.y && other.player_id != unit.player_id {
                    found.push(other.id);
                }
            }
        }
        if unit.kind == UnitKind::Catapult {
            // a catapult cannot hit the squares next to it
            let (x, y) = (unit.x, unit.y);
            found.retain(|o| {
                let u = &self.units[o];
                !((u.x + 1 == x && u.y == y) || (u.x - 1 == x && u.y == y) || (u.x == x && u.y + 1 == y) || (u.x == x && u.y - 1 == y))
            });
        }
        found
    }

    /// `getAuraMap`
    fn aura_map(&self, id: u32) -> Vec<Xy> {
        let u = &self.units[&id];
        path::find(None, u.kind.info().run_type, u.x, u.y, u.kind.info().aura_range)
    }

    /// `findGravesForUp`: graves next to a wizard with no unit on them.
    pub fn graves_for_up(&self, id: u32) -> Vec<Xy> {
        let Some(unit) = self.units.get(&id) else { return Vec::new() };
        let range = path::find(None, unit.kind.info().run_type, unit.x, unit.y, unit.kind.info().up_bones_range);
        let occupied: BTreeSet<(i32, i32)> = self.units.values().map(|u| (u.x, u.y)).collect();
        let mut found = Vec::new();
        for sq in range {
            for g in self.graves.values() {
                if g.x == sq.x && g.y == sq.y && !occupied.contains(&(sq.x, sq.y)) {
                    found.push(g.xy());
                }
            }
        }
        found
    }

    /// `getDefByBuilding`
    pub fn def_by_building(&self, xy: Xy) -> f64 {
        self.building_at(xy).map_or(0.0, |i| self.buildings[i].kind.defence())
    }

    /// `getDefByTerrain`
    pub fn def_by_terrain(&self, id: u32) -> f64 {
        let u = &self.units[&id];
        let Some(t) = self.terrain_at(u.x, u.y) else { return 0.0 };
        if u.kind.info().run_type == crate::data::RunType::Flow && t == Terrain::Water {
            return WATER_FLOW_DEFENCE;
        }
        t.defence()
    }

    /// The common part of `attackTo` and `getAvailableGivenDamage`.
    fn attack_value(&self, active: u32, passive: u32, health: f64, poisoned: bool) -> (f64, f64) {
        let a = &self.units[&active];
        let p = &self.units[&passive];
        let info = a.kind.info();
        let def_by_building = self.def_by_building(p.xy());
        let mut def_by_terrain = self.def_by_terrain(passive);
        let unit_q = health / DEFAULT_HEALTH;
        let attack = info.atk;
        let bonus = info.atk * (f64::from(a.level) * LEVEL_ATTACK_BONUS) / 100.0;
        let mut enemy_def = p.kind.info().def;
        if poisoned {
            enemy_def -= POISON_DEF;
            enemy_def = enemy_def.max(0.0);
        }
        if def_by_building > 0.0 {
            def_by_terrain = 0.0;
        }
        let mut value = (bonus + attack) * unit_q - (enemy_def + def_by_building + def_by_terrain) * 0.5;
        value = value.max(unit_q);
        if a.under_wisp_aura {
            value += AURA_ATTACK;
        }
        if a.kind == UnitKind::Wisp && p.kind == UnitKind::Bones {
            value += info.bones_attack_bonus;
        }
        (value, attack * unit_q)
    }

    /// `attackTo`
    fn attack_to(&mut self, active: u32, passive: u32) {
        let Some(a) = self.units.get(&active) else { return };
        if a.health <= 0.0 {
            self.units.get_mut(&active).map(Unit::set_end_turn);
            return;
        }
        let poisons = a.kind.info().can_poison;
        let archer = a.kind == UnitKind::Archer;
        let health = a.health;
        if poisons && !self.units[&passive].kind.info().can_not_be_poisoned {
            self.units.get_mut(&passive).expect("passive").was_poisoned = true;
        }
        let poisoned = self.units[&passive].was_poisoned;
        let (mut value, given) = self.attack_value(active, passive, health, poisoned);
        if archer && self.units[&passive].kind == UnitKind::Wyvern {
            value *= 1.3;
        }
        if let Some(a) = self.units.get_mut(&active) {
            a.damage_given += given;
        }
        let p = self.units.get_mut(&passive).expect("passive");
        p.damage_received += value;
        p.health -= value;
        let a = self.units.get_mut(&active).expect("active");
        a.set_level();
        a.set_end_turn();
    }

    /// `getAvailableGivenDamage`
    pub fn available_given_damage(&self, active: u32, passive: u32, reduce_by_health: f64) -> f64 {
        let a = &self.units[&active];
        let health = a.health - reduce_by_health;
        if health <= 0.0 {
            return 0.0;
        }
        let poisoned = a.kind.info().can_poison && !self.units[&passive].kind.info().can_not_be_poisoned;
        self.attack_value(active, passive, health, poisoned).0
    }

    /// `canAttackUnit`
    fn can_attack_unit(&self, id: u32, enemy: u32) -> bool {
        self.units_under_attack(id).contains(&enemy)
    }

    /// `getNearestNoPlayerBuilding`: the closest building not owned by the unit's player.
    pub fn nearest_no_player_building(&self, id: u32) -> (Option<usize>, f64, usize) {
        let u = &self.units[&id];
        let len = |b: &Building| ((b.x - u.x) as f64).powi(2) + ((b.y - u.y) as f64).powi(2);
        let mut list: Vec<usize> =
            (0..self.buildings.len()).filter(|&i| self.buildings[i].player_id != Some(u.player_id)).collect();
        let count = list.len();
        js_sort(&mut list, |a, b| len(&self.buildings[*a]) - len(&self.buildings[*b]));
        match list.first() {
            Some(&i) => (Some(i), len(&self.buildings[i]).powf(0.5), count),
            None => (None, 0.0, count),
        }
    }

    /// `redrawHealthUnit`: the shown value and the change mark.
    fn redraw_health(&mut self, id: u32) {
        let Some(u) = self.units.get_mut(&id).or_else(|| self.graves.get_mut(&id)) else { return };
        let before = u.shown_health;
        let health = if u.health > 0.0 { round1(u.health.max(0.1)) } else { 0.0 };
        let delta = round1(health - before);
        u.shown_health = health;
        let xy = u.xy();
        if delta != 0.0 {
            self.events.push(Event::Health(xy, delta));
        }
    }

    // ------------------------------------------------------------ selection and actions

    fn hide_all_actions(&mut self) {
        let store = self.highlight.go_to_store;
        self.highlight = Highlight { go_to_store: store, ..Highlight::default() };
    }

    /// `hideAvailablePath`: the path, and the attack and raise marks with it.
    fn hide_available_path(&mut self) {
        self.highlight.path.clear();
        self.highlight.path_color = None;
        self.highlight.graves.clear();
        self.highlight.attack.clear();
    }

    fn highlight_path(&mut self, path: Vec<Xy>, color: Color) {
        self.hide_available_path();
        self.highlight.path = path;
        self.highlight.path_color = Some(color);
    }

    fn set_action(&mut self, xy: Xy, action: Action) {
        if let Some(e) = self.actions.iter_mut().find(|(k, _)| *k == xy) {
            e.1 = action;
        } else {
            self.actions.push((xy, action));
        }
    }

    /// `createAvailableActions`
    fn create_available_actions(&mut self, id: u32) {
        self.actions.clear();
        self.hide_all_actions();
        let unit = self.units[&id].clone();
        for action in unit.kind.actions() {
            match action {
                Action::Move if !unit.was_move() => {
                    let path = self.available_path(id);
                    for xy in &path {
                        self.set_action(*xy, Action::Move);
                    }
                    self.highlight_path(path, unit.color);
                }
                Action::Attack if !unit.was_attack() => {
                    let targets = self.units_under_attack(id);
                    let xys: Vec<Xy> = targets.iter().map(|t| self.units[t].xy()).collect();
                    for xy in &xys {
                        self.set_action(*xy, Action::Attack);
                    }
                    self.highlight.attack.extend(xys);
                }
                Action::GetBuilding if !unit.was_extra() => {
                    if let Some(bi) = self.building_at(unit.xy()) {
                        let b = &self.buildings[bi];
                        if b.player_id != Some(unit.player_id) && unit.kind.can_occupy(b.kind) {
                            self.set_action(unit.xy(), Action::GetBuilding);
                            self.highlight.get_building = Some(unit.xy());
                        }
                    }
                }
                Action::UpBones if !unit.was_extra() => {
                    let graves = self.graves_for_up(id);
                    for xy in &graves {
                        self.set_action(*xy, Action::UpBones);
                    }
                    self.highlight.graves.extend(graves);
                }
                _ => {}
            }
        }
    }

    /// A tap on a map square (`onClick`).
    pub fn click(&mut self, xy: Xy) {
        self.on_click(xy, false);
    }

    fn on_click(&mut self, xy: Xy, end_action: bool) {
        if !end_action {
            self.hide_notification();
        }
        self.check_parts();
        let store_mark = self.highlight.go_to_store.take();
        let at = self.units_at(xy);
        let unit = at.last().copied();
        let action = self.actions.iter().find(|(k, _)| *k == xy).map(|(_, a)| *a);
        if let Some(action) = action {
            let focused = self.focused.expect("an action has a focused unit");
            match action {
                Action::Move => {
                    if let Some(u) = self.units.get_mut(&focused) {
                        if !u.was_move() {
                            let from = u.xy();
                            u.flags[0] = Some(true);
                            u.x = xy.x;
                            u.y = xy.y;
                            self.events.push(Event::Moved(focused, from, xy));
                        }
                    }
                    self.hide_available_path();
                    self.end_action();
                    self.wisp_action();
                }
                Action::Attack => {
                    if let Some(target) = unit {
                        self.attack_unit(focused, target);
                    }
                    self.highlight.attack.clear();
                    let d = self.timers.attack;
                    self.later(d, Timer::EndAction);
                }
                Action::GetBuilding => {
                    self.get_building(focused);
                    self.highlight.get_building = None;
                    self.end_action();
                }
                Action::UpBones => {
                    self.up_bones(focused, xy);
                    self.end_action();
                }
            }
            self.game_over_detect();
            return;
        }
        self.focused = None;
        self.actions.clear();
        if let Some(id) = unit {
            self.focused = Some(id);
            let (owner, color) = (self.units[&id].player_id, self.units[&id].color);
            if owner == self.active_player().id {
                self.create_available_actions(id);
                self.highlight.unit = Some(id);
                if self.actions.is_empty() {
                    self.units.get_mut(&id).expect("unit").set_end_turn();
                    self.ended.insert(id);
                }
            } else {
                let path = self.available_path(id);
                self.highlight_path(path, color);
                self.highlight.unit = Some(id);
            }
            let u = &self.units[&id];
            self.info = Info { armor: u.kind.info().def, damage: Some(u.kind.info().atk) };
        } else {
            self.focused = None;
            self.actions.clear();
            self.hide_all_actions();
            let armor = match self.map.buildings.iter().find(|b| b.x == xy.x && b.y == xy.y) {
                Some(b) => b.kind.defence(),
                None => self.terrain_at(xy.x, xy.y).map_or(0.0, Terrain::defence),
            };
            self.info = Info { armor, damage: None };
        }
        if !end_action {
            self.detect_go_to_store(xy, store_mark);
        }
    }

    /// `endAction`: select the unit again where it now stands.
    fn end_action(&mut self) {
        let Some(id) = self.focused else { return };
        let Some(u) = self.units.get(&id).or_else(|| self.graves.get(&id)) else { return };
        let xy = u.xy();
        self.focused = None;
        self.actions.clear();
        self.on_click(xy, true);
    }

    /// `detectGoToStore`
    fn detect_go_to_store(&mut self, xy: Xy, mark: Option<Xy>) {
        let Some(bi) = self.building_at(xy) else { return };
        let b = &self.buildings[bi];
        if b.kind != BuildingKind::Castle || b.player_id != Some(self.active_player().id) {
            return;
        }
        let me = self.active_player().id;
        match self.units_at(xy).first().map(|id| &self.units[id]) {
            Some(u) if u.player_id == me => {
                if mark == Some(u.xy()) {
                    self.go_to_store(xy);
                } else {
                    self.highlight.go_to_store = Some(u.xy());
                }
            }
            _ => self.go_to_store(xy),
        }
    }

    fn go_to_store(&mut self, xy: Xy) {
        self.focused = None;
        self.actions.clear();
        self.hide_all_actions();
        self.store = Some(xy);
    }

    pub fn close_store(&mut self) {
        self.store = None;
    }

    /// `attackUnit`: start the attack; it lands after the animation.
    pub(crate) fn attack_unit(&mut self, active: u32, passive: u32) {
        self.disabled = true;
        let (a, p) = (self.units[&active].xy(), self.units[&passive].xy());
        self.events.push(Event::Attack(a, p));
        let d = self.timers.attack;
        self.later(d, Timer::Hit { active, passive });
    }

    fn hit(&mut self, active: u32, passive: u32) {
        if !self.units.contains_key(&passive) || !self.units.contains_key(&active) {
            self.disabled = false;
            return;
        }
        self.attack_to(active, passive);
        self.redraw_health(passive);
        self.disabled = false;
        if self.units[&passive].health <= 0.0 {
            self.kill_unit(passive);
        } else if self.can_attack_unit(passive, active) {
            self.disabled = true;
            let (a, p) = (self.units[&passive].xy(), self.units[&active].xy());
            self.events.push(Event::Attack(a, p));
            let d = self.timers.attack;
            self.later(d, Timer::Counter { active, passive });
        }
    }

    fn counter(&mut self, active: u32, passive: u32) {
        if self.units.contains_key(&active) && self.units.contains_key(&passive) {
            self.attack_to(passive, active);
            if self.units[&active].health <= 0.0 {
                self.kill_unit(active);
            }
            self.redraw_health(active);
        }
        self.disabled = false;
    }

    /// `upBonesFromGrave`
    pub(crate) fn up_bones(&mut self, active: u32, xy: Xy) {
        if let Some(u) = self.units.get_mut(&active) {
            u.set_end_turn();
        }
        let player = self.units[&active].player_id;
        let color = self.player(player).map_or(Color::Blue, |p| p.color);
        let id = self.append_unit(UnitKind::Bones, xy.x, xy.y, player, color);
        self.units.get_mut(&id).expect("bones").set_end_turn();
        self.ended.insert(id);
        self.graves.retain(|_, g| !(g.x == xy.x && g.y == xy.y));
    }

    /// `getBuilding`
    pub(crate) fn get_building(&mut self, id: u32) {
        let (xy, player, color) = {
            let u = &self.units[&id];
            (u.xy(), u.player_id, u.color)
        };
        if let Some(bi) = self.building_at(xy) {
            self.buildings[bi].player_id = Some(player);
            self.buildings[bi].color = Some(color);
        }
        self.units.get_mut(&id).expect("unit").set_end_turn();
    }

    /// `killUnit`
    pub fn kill_unit(&mut self, id: u32) {
        let Some(mut unit) = self.units.remove(&id) else { return };
        unit.level = 0;
        if !unit.not_create_grave {
            unit.life_after_dead = 0;
            self.graves.insert(id, unit);
        }
    }

    /// `updateRIPs`
    fn update_graves(&mut self) {
        for g in self.graves.values_mut() {
            g.life_after_dead += 1;
        }
        self.graves.retain(|_, g| g.life_after_dead < GRAVE_TURNS);
    }

    /// `wispAction`: units near a friendly wisp attack harder.
    pub fn wisp_action(&mut self) {
        for p in 0..self.players.len() {
            let pid = self.players[p].id;
            let wisps: Vec<u32> =
                self.units.values().filter(|u| u.player_id == pid && u.kind == UnitKind::Wisp).map(|u| u.id).collect();
            let mut aura = BTreeSet::new();
            for w in wisps {
                for xy in self.aura_map(w) {
                    aura.insert((xy.x, xy.y));
                }
            }
            for u in self.units.values_mut().filter(|u| u.player_id == pid) {
                if aura.contains(&(u.x, u.y)) {
                    if !(u.under_wisp_aura || u.kind.info().can_not_be_under_wisp_aura) {
                        u.under_wisp_aura = true;
                    }
                } else {
                    u.under_wisp_aura = false;
                }
            }
        }
    }

    /// `updateUnitsOnBuilding`: units on their own buildings heal.
    fn update_units_on_building(&mut self) {
        let pid = self.active_player().id;
        let ids: Vec<u32> = self.units.keys().copied().collect();
        for id in ids {
            let u = &self.units[&id];
            if u.player_id != pid {
                continue;
            }
            let Some(bi) = self.building_at(u.xy()) else { continue };
            let b = &self.buildings[bi];
            if b.player_id != Some(pid) {
                continue;
            }
            let added = b.kind.health();
            let u = self.units.get_mut(&id).expect("unit");
            if added + u.health > DEFAULT_HEALTH {
                u.health = DEFAULT_HEALTH;
            } else {
                u.health += added;
            }
            self.redraw_health(id);
        }
    }

    /// `getFirstBuilding`: knights standing on castles at the start own them.
    fn get_first_building(&mut self) {
        let knights: Vec<(i32, i32, i32, Color)> =
            self.units.values().filter(|u| u.kind == UnitKind::Knight).map(|u| (u.x, u.y, u.player_id, u.color)).collect();
        for (x, y, pid, color) in knights {
            for b in self.buildings.iter_mut().filter(|b| b.kind == BuildingKind::Castle) {
                if b.x == x && b.y == y {
                    b.player_id = Some(pid);
                    b.color = Some(color);
                }
            }
        }
    }

    // ------------------------------------------------------------ turns

    /// `step`: the next player's turn begins.
    fn step(&mut self) {
        self.step_count += 0.5;
        self.cpu_running = false;
        self.check_parts();
        if self.game_over_detect() {
            return;
        }
        self.highlight.go_to_store = None;
        // setActivePlayer
        if self.started {
            self.active = (self.active + 1) % self.players.len();
        }
        self.started = true;
        // setMoneyForActivePlayer
        let pid = self.active_player().id;
        let income: i64 = self.buildings.iter().filter(|b| b.player_id == Some(pid)).map(|b| b.kind.money()).sum();
        self.players[self.active].gold += income;
        self.update_graves();
        self.update_units_on_building();
        self.wisp_action();
        if self.active_player().kind == PlayerKind::Cpu {
            self.cpu_running = true;
            crate::cpu::run(self);
        }
        let color = self.active_player().color;
        let mut note = Note { kind: NoteKind::Turn(color), header: None, text: Some(Text::Turn(color)), face: None, on_hide: None };
        if self.map.is_mission() {
            note.on_hide = Some(OnHide::MissionIntro);
        }
        self.show(note);
    }

    /// The end-turn button, or the CPU when it is done (`view.endTurn`, `controller.endTurn`).
    pub fn end_turn(&mut self) {
        self.ended.clear();
        self.store = None;
        for u in self.units.values_mut() {
            u.set_default_properties();
        }
        self.focused = None;
        self.actions.clear();
        self.hide_all_actions();
        self.step();
    }

    /// `checkParts`: the first unfinished mission step, if its moment has come.
    fn check_parts(&mut self) {
        let steps = missions::steps(&self.map.js_name);
        for (i, step) in steps.iter().enumerate() {
            if self.steps_done[i] {
                continue;
            }
            if (step.check)(self) {
                self.steps_done[i] = true;
                (step.run)(self);
            }
            break;
        }
    }

    /// `gameOverDetect`: the mission's own test, or one player owning every building.
    pub fn game_over_detect(&mut self) -> bool {
        if self.end.is_some() || self.finished {
            return true;
        }
        if let Some(over) = missions::game_over(self) {
            return over;
        }
        // isEqualBy(buildings): all owned, by one player
        let owners: Vec<Option<i32>> = self.buildings.iter().map(|b| b.player_id).collect();
        if owners.is_empty() || owners.iter().any(Option::is_none) {
            return false;
        }
        let first = owners[0];
        if owners.iter().any(|o| *o != first) {
            return false;
        }
        self.clear_timers();
        let winner = first.and_then(|id| self.player(id).cloned());
        let (p1, p2) = (&self.players[0], &self.players[1]);
        let message = match &winner {
            Some(w) if p1.kind == p2.kind => Text::Win(w.color),
            Some(w) if w.kind == PlayerKind::Human => Text::Key("youWin"),
            _ => Text::Key("youDefeat"),
        };
        self.show_end_game(EndGame { message, winner: winner.map(|w| w.id), next_mission: None });
        true
    }

    pub(crate) fn show_end_game(&mut self, end: EndGame) {
        self.clear_timers();
        self.disabled = false;
        self.cpu_running = false;
        self.end = Some(end);
    }

    /// A mission is decided: clear the timers and wait for its story to finish.
    pub(crate) fn finish(&mut self) {
        self.clear_timers();
        self.finished = true;
        self.cpu_running = false;
        self.disabled = false;
    }

    // ------------------------------------------------------------ notifications

    /// `notificationView.show`. A turn banner replaces an earlier one; story
    /// notes wait their turn, as the original shows them one after another.
    pub fn show(&mut self, note: Note) {
        if matches!(note.kind, NoteKind::Turn(_)) {
            let mut kept = VecDeque::new();
            while let Some(n) = self.notes.pop_front() {
                if matches!(n.kind, NoteKind::Turn(_)) {
                    if let Some(action) = n.on_hide {
                        self.on_hide(action);
                    }
                } else {
                    kept.push_back(n);
                }
            }
            kept.extend(self.notes.drain(..));
            self.notes = kept;
        }
        self.notes.push_back(note);
    }

    /// Show notes one after another (a chain of `onHide` callbacks).
    pub fn show_chain(&mut self, notes: Vec<Note>) {
        self.notes.extend(notes);
    }

    /// Hide the notification on screen (a tap on it, a tap on the map, or its time running out).
    pub fn hide_notification(&mut self) {
        if let Some(n) = self.notes.pop_front() {
            if let Some(action) = n.on_hide {
                self.on_hide(action);
            }
        }
    }

    fn on_hide(&mut self, action: OnHide) {
        match action {
            OnHide::MissionIntro => {
                if !self.was_notification {
                    self.was_notification = true;
                    let intro = missions::intro(&self.map.js_name);
                    // the story goes before anything waiting
                    for n in intro.into_iter().rev() {
                        self.notes.push_front(n);
                    }
                }
            }
            OnHide::EndGame(end) => self.show_end_game(end),
            OnHide::Quit => self.events.push(Event::Quit),
        }
    }

    // ------------------------------------------------------------ store

    /// `buyUnit`: buy in the open store; the unit appears nearest the castle.
    pub fn buy(&mut self, kind: UnitKind) -> bool {
        let Some(at) = self.store else { return false };
        let cost = kind.info().cost;
        let p = self.active;
        if cost > self.players[p].gold {
            return false;
        }
        self.players[p].gold -= cost;
        self.players[p].bought.push(kind);
        let xy = self.new_unit_xy(at);
        let (pid, color) = (self.players[p].id, self.players[p].color);
        self.append_unit(kind, xy.x, xy.y, pid, color);
        self.wisp_action();
        true
    }

    /// Whether the store sells this unit here (missions offer only some).
    pub fn sells(&self, kind: UnitKind) -> bool {
        if kind.info().not_in_store {
            return false;
        }
        !self.map.is_mission() || self.map.available_units.as_ref().is_some_and(|l| l.iter().any(|n| n == kind.name()))
    }

    /// `buyUnitCpu`
    pub(crate) fn buy_cpu(&mut self, kind: UnitKind, at: Xy) {
        let cost = kind.info().cost;
        let p = self.active;
        if cost > self.players[p].gold {
            return;
        }
        self.players[p].gold -= cost;
        let xy = self.new_unit_xy(at);
        let (pid, color) = (self.players[p].id, self.players[p].color);
        self.append_unit(kind, xy.x, xy.y, pid, color);
        self.wisp_action();
    }

    /// `setNewUnitXY`: the free square nearest the castle, ties broken at random.
    fn new_unit_xy(&mut self, at: Xy) -> Xy {
        let (w, h) = (self.map.size.width, self.map.size.height);
        let mut places = Vec::new();
        for i in 0..w {
            for j in 0..h {
                if self.units_at(Xy::new(i, j)).is_empty() {
                    places.push(Xy::new(i, j));
                }
            }
        }
        let rng = &mut self.rng;
        js_sort(&mut places, |_, _| rng.random() - 0.5);
        let len = |p: &Xy| f64::from(p.x - at.x).powi(2) + f64::from(p.y - at.y).powi(2);
        js_sort(&mut places, |a, b| len(a) - len(b));
        places.first().copied().unwrap_or(at)
    }

    /// The player's castle (`getPlayerCastle`).
    pub fn player_castle(&self, id: i32) -> Option<Xy> {
        self.buildings.iter().find(|b| b.player_id == Some(id) && b.kind == BuildingKind::Castle).map(Building::xy)
    }

    /// Restart the same battle (`new BattleView(startingData)`).
    pub fn restart(&self, rng: Box<dyn Random>) -> Battle {
        let players = self
            .players
            .iter()
            .map(|p| Player { gold: crate::data::START_GOLD, bought: Vec::new(), ..p.clone() })
            .collect();
        let speed = speed_of(self.timers);
        let mut b = Battle::new(self.map.clone(), players, speed, rng);
        b.start();
        b
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// A trace line for the parity check.
    pub(crate) fn snapshot(&self, label: &str) -> serde_json::Value {
        let units: Vec<serde_json::Value> = self
            .units
            .values()
            .map(|u| {
                serde_json::json!([u.id, u.kind.name(), u.x, u.y, u.player_id, fmt(u.health), u.level,
                    u.flags.iter().take(u.flag_count()).map(|f| f.map_or(-1, i32::from)).collect::<Vec<i32>>(),
                    u.was_poisoned, u.under_wisp_aura])
            })
            .collect();
        let graves: Vec<serde_json::Value> =
            self.graves.values().map(|g| serde_json::json!([g.id, g.x, g.y, g.life_after_dead])).collect();
        let buildings: Vec<serde_json::Value> =
            self.buildings.iter().map(|b| serde_json::json!([b.x, b.y, b.player_id])).collect();
        let gold: Vec<i64> = self.players.iter().map(|p| p.gold).collect();
        serde_json::json!({ "at": label, "active": self.active_player().id, "step": self.step_count,
            "units": units, "graves": graves, "buildings": buildings, "gold": gold })
    }
}

fn speed_of(t: Timers) -> u32 {
    (1..=5).find(|s| timers(*s) == t).unwrap_or(3)
}

/// `util.round(n, 1)`
pub fn round1(n: f64) -> f64 {
    (n * 10.0).round_ties_even_js() / 10.0
}

/// `Math.round` rounds halves up; Rust's `round` rounds them away from zero.
trait JsRound {
    fn round_ties_even_js(self) -> f64;
}

impl JsRound for f64 {
    fn round_ties_even_js(self) -> f64 {
        (self + 0.5).floor()
    }
}

/// Numbers in the trace, printed as JavaScript prints them.
fn fmt(n: f64) -> serde_json::Value {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        serde_json::json!(n as i64)
    } else {
        serde_json::json!(n)
    }
}
