//! Unit, terrain and building tables (`units-info.js`, `base-map.js`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum UnitKind {
    Soldier,
    Archer,
    Lizard,
    Wizard,
    Knight,
    Wisp,
    Golem,
    Spider,
    Catapult,
    Wyvern,
    Bones,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunType {
    Walk,
    /// Lizards: water costs half a point, every other square one.
    Flow,
    /// Wyverns: every square costs one point.
    Fly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Action {
    Move,
    Attack,
    GetBuilding,
    UpBones,
}

pub struct UnitInfo {
    pub atk: f64,
    pub def: f64,
    pub mov: f64,
    pub cost: i64,
    pub attack_range: f64,
    pub run_type: RunType,
    pub not_in_store: bool,
    pub not_create_grave: bool,
    pub can_not_be_poisoned: bool,
    pub can_not_be_under_wisp_aura: bool,
    pub can_poison: bool,
    pub aura_range: f64,
    pub bones_attack_bonus: f64,
    /// Actions after `move` and `attack` (`availableActions`).
    pub extra_action: Option<Action>,
    /// Buildings the unit can occupy (`availableBuildingsType`); `None` when the list is absent.
    pub buildings: Option<&'static [BuildingKind]>,
    pub up_bones_range: f64,
}

const BASE: UnitInfo = UnitInfo {
    atk: 5.0,
    def: 0.0,
    mov: 4.0,
    cost: 100,
    attack_range: 1.0,
    run_type: RunType::Walk,
    not_in_store: false,
    not_create_grave: false,
    can_not_be_poisoned: false,
    can_not_be_under_wisp_aura: false,
    can_poison: false,
    aura_range: 0.0,
    bones_attack_bonus: 0.0,
    extra_action: None,
    buildings: None,
    up_bones_range: 0.0,
};

static SOLDIER: UnitInfo = UnitInfo {
    atk: 5.0,
    def: 1.0,
    mov: 4.0,
    cost: 150,
    extra_action: Some(Action::GetBuilding),
    buildings: Some(&[BuildingKind::Farm]),
    ..BASE
};
static ARCHER: UnitInfo = UnitInfo { atk: 5.0, def: 1.0, mov: 4.0, cost: 250, attack_range: 2.0, ..BASE };
static LIZARD: UnitInfo = UnitInfo { atk: 5.0, def: 0.0, mov: 3.0, cost: 300, run_type: RunType::Flow, ..BASE };
static WIZARD: UnitInfo = UnitInfo {
    atk: 4.0,
    def: 1.0,
    mov: 4.0,
    cost: 400,
    extra_action: Some(Action::UpBones),
    up_bones_range: 1.0,
    ..BASE
};
static KNIGHT: UnitInfo = UnitInfo {
    atk: 6.0,
    def: 2.0,
    mov: 4.0,
    cost: 400,
    extra_action: Some(Action::GetBuilding),
    buildings: Some(&[BuildingKind::Farm, BuildingKind::Castle]),
    ..BASE
};
static WISP: UnitInfo = UnitInfo {
    atk: 3.0,
    def: 2.0,
    mov: 4.0,
    cost: 500,
    aura_range: 2.0,
    not_create_grave: true,
    can_not_be_poisoned: true,
    can_not_be_under_wisp_aura: true,
    bones_attack_bonus: 5.0,
    ..BASE
};
static GOLEM: UnitInfo = UnitInfo {
    atk: 6.0,
    def: 4.0,
    mov: 4.0,
    cost: 600,
    can_not_be_poisoned: true,
    can_not_be_under_wisp_aura: true,
    ..BASE
};
static SPIDER: UnitInfo =
    UnitInfo { atk: 6.0, def: 2.0, mov: 5.0, cost: 600, can_not_be_poisoned: true, can_poison: true, ..BASE };
static CATAPULT: UnitInfo = UnitInfo { atk: 7.0, def: 2.0, mov: 3.0, cost: 700, attack_range: 5.0, ..BASE };
static WYVERN: UnitInfo = UnitInfo { atk: 8.0, def: 3.0, mov: 7.0, cost: 1000, run_type: RunType::Fly, ..BASE };
static BONES: UnitInfo = UnitInfo {
    atk: 5.0,
    def: 1.0,
    mov: 4.0,
    cost: 0,
    not_in_store: true,
    not_create_grave: true,
    can_not_be_poisoned: true,
    can_not_be_under_wisp_aura: true,
    ..BASE
};

impl UnitKind {
    /// `unitList`, the store's order.
    pub const ALL: [UnitKind; 11] = [
        UnitKind::Soldier,
        UnitKind::Archer,
        UnitKind::Lizard,
        UnitKind::Wizard,
        UnitKind::Knight,
        UnitKind::Wisp,
        UnitKind::Golem,
        UnitKind::Spider,
        UnitKind::Catapult,
        UnitKind::Wyvern,
        UnitKind::Bones,
    ];

    pub fn info(self) -> &'static UnitInfo {
        match self {
            UnitKind::Soldier => &SOLDIER,
            UnitKind::Archer => &ARCHER,
            UnitKind::Lizard => &LIZARD,
            UnitKind::Wizard => &WIZARD,
            UnitKind::Knight => &KNIGHT,
            UnitKind::Wisp => &WISP,
            UnitKind::Golem => &GOLEM,
            UnitKind::Spider => &SPIDER,
            UnitKind::Catapult => &CATAPULT,
            UnitKind::Wyvern => &WYVERN,
            UnitKind::Bones => &BONES,
        }
    }

    /// The lower-case key (`archer`).
    pub fn name(self) -> &'static str {
        match self {
            UnitKind::Soldier => "soldier",
            UnitKind::Archer => "archer",
            UnitKind::Lizard => "lizard",
            UnitKind::Wizard => "wizard",
            UnitKind::Knight => "knight",
            UnitKind::Wisp => "wisp",
            UnitKind::Golem => "golem",
            UnitKind::Spider => "spider",
            UnitKind::Catapult => "catapult",
            UnitKind::Wyvern => "wyvern",
            UnitKind::Bones => "bones",
        }
    }

    /// The type as the maps write it (`Archer`).
    pub fn from_type(name: &str) -> Option<UnitKind> {
        UnitKind::ALL.iter().copied().find(|k| k.name().eq_ignore_ascii_case(name))
    }

    /// `['move', 'attack'].concat(availableActions)`.
    pub fn actions(self) -> Vec<Action> {
        let mut v = vec![Action::Move, Action::Attack];
        v.extend(self.info().extra_action);
        v
    }

    pub fn can_occupy(self, b: BuildingKind) -> bool {
        self.info().buildings.is_some_and(|l| l.contains(&b))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuildingKind {
    #[serde(rename = "farm")]
    Farm,
    #[serde(rename = "castle")]
    Castle,
}

impl BuildingKind {
    pub fn name(self) -> &'static str {
        match self {
            BuildingKind::Farm => "farm",
            BuildingKind::Castle => "castle",
        }
    }
    /// `moneyFrom`
    pub fn money(self) -> i64 {
        match self {
            BuildingKind::Farm => 30,
            BuildingKind::Castle => 50,
        }
    }
    /// `healthFrom`
    pub fn health(self) -> f64 {
        match self {
            BuildingKind::Farm => 2.0,
            BuildingKind::Castle => 3.0,
        }
    }
    /// `defence`
    pub fn defence(self) -> f64 {
        match self {
            BuildingKind::Farm => 3.0,
            BuildingKind::Castle => 4.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Terrain {
    #[serde(rename = "green")]
    Green,
    #[serde(rename = "forest")]
    Forest,
    #[serde(rename = "hill")]
    Hill,
    #[serde(rename = "stone")]
    Stone,
    #[serde(rename = "road")]
    Road,
    #[serde(rename = "water")]
    Water,
    #[serde(rename = "bridge-vertical")]
    BridgeVertical,
    #[serde(rename = "bridge-horizontal")]
    BridgeHorizontal,
}

impl Terrain {
    /// `terrainTypes`
    pub const ALL: [Terrain; 8] = [
        Terrain::Green,
        Terrain::Forest,
        Terrain::Hill,
        Terrain::Stone,
        Terrain::Road,
        Terrain::Water,
        Terrain::BridgeVertical,
        Terrain::BridgeHorizontal,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Terrain::Green => "green",
            Terrain::Forest => "forest",
            Terrain::Hill => "hill",
            Terrain::Stone => "stone",
            Terrain::Road => "road",
            Terrain::Water => "water",
            Terrain::BridgeVertical => "bridge-vertical",
            Terrain::BridgeHorizontal => "bridge-horizontal",
        }
    }

    pub fn path_resistance(self) -> f64 {
        match self {
            Terrain::Green => 1.0,
            Terrain::Forest | Terrain::Hill => 2.0,
            Terrain::Stone => 3.0,
            Terrain::Road => 0.8,
            Terrain::Water => 2.0,
            Terrain::BridgeVertical | Terrain::BridgeHorizontal => 1.0,
        }
    }

    pub fn defence(self) -> f64 {
        match self {
            Terrain::Green => 1.0,
            Terrain::Forest | Terrain::Hill => 2.0,
            Terrain::Stone => 3.0,
            _ => 0.0,
        }
    }

    /// `tile[type].onGreen`: drawn over grass, with grass edges around it.
    pub fn on_green(self) -> bool {
        matches!(self, Terrain::Green | Terrain::Forest | Terrain::Hill | Terrain::Stone)
    }

    /// `tile[type].level`
    pub fn level(self) -> u32 {
        if self.on_green() {
            10
        } else {
            1
        }
    }
}

/// Water's values for lizards (`specialPathResistance`, `specialDefence`).
pub const WATER_FLOW_RESISTANCE: f64 = 0.5;
pub const WATER_FLOW_DEFENCE: f64 = 2.0;
/// `default.gold`
pub const START_GOLD: i64 = 300;
/// `poison.reduce.def`, `aura.wisp.attack`
pub const POISON_DEF: f64 = 2.0;
pub const AURA_ATTACK: f64 = 1.0;
/// `levelInfo`
pub const LEVEL_UP: [f64; 3] = [4.0, 9.0, 15.0];
pub const LEVEL_ATTACK_BONUS: f64 = 10.0;
pub const DEFAULT_HEALTH: f64 = 10.0;
/// `lifeAfterDeadLimit`
pub const GRAVE_TURNS: u32 = 3;

/// `timersBySpeed`: move, action, end turn, show path, attack (milliseconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timers {
    pub moving: f64,
    pub action: f64,
    pub end_turn: f64,
    pub show_path: f64,
    pub attack: f64,
}

pub fn timers(speed: u32) -> Timers {
    let t = |moving, action, end_turn, show_path, attack| Timers { moving, action, end_turn, show_path, attack };
    match speed {
        5 => t(400.0, 200.0, 100.0, 100.0, 80.0),
        4 => t(600.0, 500.0, 400.0, 300.0, 230.0),
        2 => t(1200.0, 1600.0, 1000.0, 700.0, 720.0),
        1 => t(1600.0, 2000.0, 2000.0, 1000.0, 980.0),
        _ => t(800.0, 1000.0, 1000.0, 500.0, 480.0),
    }
}
