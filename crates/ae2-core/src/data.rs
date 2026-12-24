//! Unit, building and terrain tables (`master-unit.js`, `building.js`, `map.js`).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum UnitType {
    Galamar,
    Valadorn,
    DemonLord,
    Saeth,
    SaethHeavensFury,
    Soldier,
    Archer,
    Elemental,
    Sorceress,
    Wisp,
    DireWolf,
    Golem,
    Catapult,
    Dragon,
    Skeleton,
    Crystal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveType {
    Walk,
    Fly,
    Flow,
}

#[derive(Debug)]
pub struct UnitStats {
    pub atk_min: i32,
    pub atk_max: i32,
    pub atk_range: i32,
    pub def: i32,
    pub mov: i32,
    pub move_type: MoveType,
    pub cost: i32,
    pub can_fix_building: bool,
    pub without_grave: bool,
    pub list_occupy_building: Option<&'static [BuildingType]>,
    pub bonus_atk_against_fly: i32,
    pub bonus_atk_against_skeleton: i32,
    pub raise_range: i32,
    pub aura_range: i32,
    pub poison_period: i32,
    pub can_not_action_after_move: bool,
    pub can_destroy_building: bool,
    pub can_not_be_buy: bool,
    /// Key into the language tables' `unitsList`.
    pub lang_key: &'static str,
}

const COMMANDER_OCCUPY: &[BuildingType] = &[BuildingType::Farm, BuildingType::Castle];
const SOLDIER_OCCUPY: &[BuildingType] = &[BuildingType::Farm];

const BASE: UnitStats = UnitStats {
    atk_min: 0,
    atk_max: 0,
    atk_range: 2,
    def: 0,
    mov: 5,
    move_type: MoveType::Walk,
    cost: 0,
    can_fix_building: false,
    without_grave: false,
    list_occupy_building: None,
    bonus_atk_against_fly: 0,
    bonus_atk_against_skeleton: 0,
    raise_range: 0,
    aura_range: 0,
    poison_period: 0,
    can_not_action_after_move: false,
    can_destroy_building: false,
    can_not_be_buy: false,
    lang_key: "",
};

const fn commander(lang_key: &'static str) -> UnitStats {
    UnitStats {
        atk_min: 55,
        atk_max: 65,
        def: 20,
        can_fix_building: true,
        without_grave: true,
        list_occupy_building: Some(COMMANDER_OCCUPY),
        cost: 200,
        lang_key,
        ..BASE
    }
}

static GALAMAR: UnitStats = commander("galamar");
static VALADORN: UnitStats = commander("valadorn");
static DEMON_LORD: UnitStats = commander("demon-lord");
static SAETH: UnitStats = commander("saeth");
static SAETH_HEAVENS_FURY: UnitStats = UnitStats {
    atk_min: 55,
    atk_max: 65,
    atk_range: 16,
    def: 45,
    mov: 1,
    can_not_be_buy: true,
    lang_key: "saeth",
    ..BASE
};
static SOLDIER: UnitStats = UnitStats {
    atk_min: 50,
    atk_max: 55,
    def: 5,
    can_fix_building: true,
    list_occupy_building: Some(SOLDIER_OCCUPY),
    cost: 150,
    lang_key: "soldier",
    ..BASE
};
static ARCHER: UnitStats = UnitStats {
    atk_min: 50,
    atk_max: 55,
    atk_range: 3,
    def: 5,
    bonus_atk_against_fly: 30,
    cost: 250,
    lang_key: "archer",
    ..BASE
};
static ELEMENTAL: UnitStats = UnitStats {
    atk_min: 50,
    atk_max: 55,
    def: 10,
    move_type: MoveType::Flow,
    cost: 300,
    lang_key: "elemental",
    ..BASE
};
static SORCERESS: UnitStats = UnitStats {
    atk_min: 40,
    atk_max: 45,
    raise_range: 2,
    def: 5,
    cost: 400,
    lang_key: "sorceress",
    ..BASE
};
static WISP: UnitStats = UnitStats {
    atk_min: 35,
    atk_max: 40,
    aura_range: 3,
    def: 10,
    bonus_atk_against_skeleton: 30,
    cost: 500,
    lang_key: "wisp",
    ..BASE
};
static DIRE_WOLF: UnitStats = UnitStats {
    atk_min: 60,
    atk_max: 65,
    def: 15,
    mov: 6,
    poison_period: 2,
    cost: 600,
    lang_key: "dire-wolf",
    ..BASE
};
static GOLEM: UnitStats = UnitStats {
    atk_min: 60,
    atk_max: 70,
    def: 30,
    cost: 600,
    lang_key: "golem",
    ..BASE
};
static CATAPULT: UnitStats = UnitStats {
    atk_min: 50,
    atk_max: 70,
    atk_range: 5,
    def: 10,
    mov: 4,
    cost: 700,
    can_not_action_after_move: true,
    can_destroy_building: true,
    lang_key: "catapult",
    ..BASE
};
static DRAGON: UnitStats = UnitStats {
    atk_min: 70,
    atk_max: 80,
    def: 25,
    mov: 7,
    move_type: MoveType::Fly,
    cost: 1000,
    lang_key: "dragon",
    ..BASE
};
static SKELETON: UnitStats = UnitStats {
    atk_min: 40,
    atk_max: 50,
    def: 2,
    without_grave: true,
    can_not_be_buy: true,
    lang_key: "skeleton",
    ..BASE
};
static CRYSTAL: UnitStats = UnitStats {
    atk_range: 1,
    def: 15,
    mov: 4,
    can_not_be_buy: true,
    lang_key: "crystal",
    ..BASE
};

impl UnitType {
    /// Order of `unitMaster.list`, which is also the store's card order.
    pub const ALL: [UnitType; 16] = [
        UnitType::Galamar,
        UnitType::Valadorn,
        UnitType::DemonLord,
        UnitType::Saeth,
        UnitType::SaethHeavensFury,
        UnitType::Soldier,
        UnitType::Archer,
        UnitType::Elemental,
        UnitType::Sorceress,
        UnitType::Wisp,
        UnitType::DireWolf,
        UnitType::Golem,
        UnitType::Catapult,
        UnitType::Dragon,
        UnitType::Skeleton,
        UnitType::Crystal,
    ];

    pub const COMMANDERS: [UnitType; 4] = [UnitType::Galamar, UnitType::Valadorn, UnitType::DemonLord, UnitType::Saeth];

    pub fn stats(self) -> &'static UnitStats {
        match self {
            UnitType::Galamar => &GALAMAR,
            UnitType::Valadorn => &VALADORN,
            UnitType::DemonLord => &DEMON_LORD,
            UnitType::Saeth => &SAETH,
            UnitType::SaethHeavensFury => &SAETH_HEAVENS_FURY,
            UnitType::Soldier => &SOLDIER,
            UnitType::Archer => &ARCHER,
            UnitType::Elemental => &ELEMENTAL,
            UnitType::Sorceress => &SORCERESS,
            UnitType::Wisp => &WISP,
            UnitType::DireWolf => &DIRE_WOLF,
            UnitType::Golem => &GOLEM,
            UnitType::Catapult => &CATAPULT,
            UnitType::Dragon => &DRAGON,
            UnitType::Skeleton => &SKELETON,
            UnitType::Crystal => &CRYSTAL,
        }
    }

    /// The type key used by the original (`'dire-wolf'`); its length feeds the attack roll.
    pub fn name(self) -> &'static str {
        match self {
            UnitType::Galamar => "galamar",
            UnitType::Valadorn => "valadorn",
            UnitType::DemonLord => "demon-lord",
            UnitType::Saeth => "saeth",
            UnitType::SaethHeavensFury => "saeth-heavens-fury",
            UnitType::Soldier => "soldier",
            UnitType::Archer => "archer",
            UnitType::Elemental => "elemental",
            UnitType::Sorceress => "sorceress",
            UnitType::Wisp => "wisp",
            UnitType::DireWolf => "dire-wolf",
            UnitType::Golem => "golem",
            UnitType::Catapult => "catapult",
            UnitType::Dragon => "dragon",
            UnitType::Skeleton => "skeleton",
            UnitType::Crystal => "crystal",
        }
    }

    pub fn from_name(name: &str) -> Option<UnitType> {
        UnitType::ALL.iter().copied().find(|t| t.name() == name)
    }

    pub fn is_commander(self) -> bool {
        UnitType::COMMANDERS.contains(&self)
    }

    pub fn can_occupy(self, building: BuildingType) -> bool {
        self.stats().list_occupy_building.is_some_and(|l| l.contains(&building))
    }
}

pub const DEF_BY_LEVEL: i32 = 2;
pub const ATK_BY_LEVEL: i32 = 2;
pub const REDUCE_MOVE_BY_POISON: i32 = 1;
pub const BONUS_ATK_BY_WISP_AURA: i32 = 10;
pub const REDUCE_ATK_POISON: i32 = 10;
pub const REDUCE_DEF_POISON: i32 = 10;
pub const BONUS_ATK_BY_WATER: i32 = 10;
pub const BONUS_DEF_BY_WATER: i32 = 15;
pub const LEVEL_LIST: [i32; 10] = [0, 84, 172, 265, 362, 464, 571, 684, 802, 926];
pub const COMMANDER_ADDED_COST: i32 = 200;
pub const DEFAULT_HEALTH: i32 = 100;
pub const GRAVE_MAX_TTL: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BuildingType {
    Castle,
    Farm,
    Well,
    Temple,
}

pub struct BuildingStats {
    pub can_be_destroyed: bool,
    pub earn: Option<i64>,
    pub health_up: i32,
    pub defence: i32,
    pub can_be_store: bool,
}

impl BuildingType {
    pub fn stats(self) -> &'static BuildingStats {
        static CASTLE: BuildingStats =
            BuildingStats { can_be_destroyed: false, earn: Some(50), health_up: 20, defence: 15, can_be_store: true };
        static FARM: BuildingStats =
            BuildingStats { can_be_destroyed: true, earn: Some(30), health_up: 20, defence: 15, can_be_store: false };
        static WELL: BuildingStats =
            BuildingStats { can_be_destroyed: false, earn: None, health_up: 20, defence: 15, can_be_store: false };
        static TEMPLE: BuildingStats =
            BuildingStats { can_be_destroyed: false, earn: None, health_up: 20, defence: 15, can_be_store: false };
        match self {
            BuildingType::Castle => &CASTLE,
            BuildingType::Farm => &FARM,
            BuildingType::Well => &WELL,
            BuildingType::Temple => &TEMPLE,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            BuildingType::Castle => "castle",
            BuildingType::Farm => "farm",
            BuildingType::Well => "well",
            BuildingType::Temple => "temple",
        }
    }

    /// `building.upHealthList`: buildings that heal any unit standing on them.
    pub fn heals_anyone(self) -> bool {
        matches!(self, BuildingType::Well | BuildingType::Temple)
    }

    /// `building.wantedBuildingList`.
    pub fn is_wanted(self) -> bool {
        matches!(self, BuildingType::Castle | BuildingType::Farm)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TerrainType {
    Terra,
    Road,
    Bridge,
    Hill,
    Forest,
    Stone,
    Water,
}

impl TerrainType {
    /// `map.getTypeByTileName`: `'forest-2'` → forest.
    pub fn from_tile(tile: &str) -> Option<TerrainType> {
        let base = match tile.rfind('-') {
            Some(i) if tile[i + 1..].chars().all(|c| c.is_ascii_digit()) && i + 1 < tile.len() => &tile[..i],
            _ => tile,
        };
        Some(match base {
            "terra" => TerrainType::Terra,
            "road" => TerrainType::Road,
            "bridge" => TerrainType::Bridge,
            "hill" => TerrainType::Hill,
            "forest" => TerrainType::Forest,
            "stone" => TerrainType::Stone,
            "water" => TerrainType::Water,
            _ => return None,
        })
    }

    pub fn path_resistance(self) -> i32 {
        match self {
            TerrainType::Terra | TerrainType::Road | TerrainType::Bridge => 1,
            TerrainType::Hill | TerrainType::Forest => 2,
            TerrainType::Stone | TerrainType::Water => 3,
        }
    }

    pub fn defence(self) -> i32 {
        match self {
            TerrainType::Terra => 5,
            TerrainType::Road | TerrainType::Bridge | TerrainType::Water => 0,
            TerrainType::Hill | TerrainType::Forest => 10,
            TerrainType::Stone => 15,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            TerrainType::Terra => "terra",
            TerrainType::Road => "road",
            TerrainType::Bridge => "bridge",
            TerrainType::Hill => "hill",
            TerrainType::Forest => "forest",
            TerrainType::Stone => "stone",
            TerrainType::Water => "water",
        }
    }
}

/// `water.flowPathResistance`: elementals cross water at normal cost.
pub const WATER_FLOW_PATH_RESISTANCE: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    Blue,
    Red,
    Green,
    Black,
    Gray,
}

impl Color {
    pub const PLAYER_COLORS: [Color; 4] = [Color::Blue, Color::Red, Color::Green, Color::Black];

    pub fn name(self) -> &'static str {
        match self {
            Color::Blue => "blue",
            Color::Red => "red",
            Color::Green => "green",
            Color::Black => "black",
            Color::Gray => "gray",
        }
    }
}

/// `map.money` and `map.unitsLimits`: the skirmish setup choices.
pub const SKIRMISH_MONEY: [i64; 6] = [500, 750, 1000, 1500, 2000, 5000];
pub const SKIRMISH_UNIT_LIMITS: [u32; 4] = [10, 15, 20, 25];
