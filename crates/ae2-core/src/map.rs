//! Map definitions as exported by `scripts/js-reference/export-data.mjs`.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::data::{BuildingType, TerrainType};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Xy {
    pub x: i32,
    pub y: i32,
}

impl Xy {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// `util.getPathSize`: straight-line distance.
pub fn path_size(a: Xy, b: Xy) -> f64 {
    let dx = f64::from(a.x - b.x);
    let dy = f64::from(a.y - b.y);
    (dx * dx + dy * dy).sqrt()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MapType {
    #[serde(rename = "skirmish")]
    Skirmish,
    #[serde(rename = "mission")]
    Mission,
    #[serde(rename = "userMap")]
    UserMap,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapUnit {
    /// A unit type key, or `commander` for the owner's commander.
    #[serde(rename = "type")]
    pub kind: String,
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub owner_id: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapBuilding {
    #[serde(rename = "type")]
    pub kind: BuildingType,
    pub x: i32,
    pub y: i32,
    #[serde(default = "normal_state")]
    pub state: String,
    #[serde(default)]
    pub owner_id: Option<i32>,
}

fn normal_state() -> String {
    "normal".into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Place {
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

/// A scripted mission event (`map.cases`, `orderedCases`, `unorderedCases`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Case {
    #[serde(default)]
    pub is_done: Option<bool>,
    pub detect: String,
    #[serde(rename = "do", default)]
    pub actions: Vec<String>,
    #[serde(default)]
    pub units: Vec<MapUnit>,
    #[serde(default)]
    pub briefing_name: Option<String>,
    #[serde(default)]
    pub turn_count: Option<f64>,
    #[serde(default)]
    pub place: Vec<Place>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerMoney {
    pub player_id: i32,
    pub money: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenMap {
    pub js_map_key: String,
    #[serde(rename = "type")]
    pub map_type: MapType,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapDef {
    #[serde(rename = "type")]
    pub map_type: MapType,
    #[serde(default)]
    pub version: Option<f64>,
    pub size: Size,
    #[serde(default)]
    pub max_players: u32,
    #[serde(default)]
    pub name: String,
    pub units: Vec<MapUnit>,
    pub buildings: Vec<MapBuilding>,
    pub terrain: HashMap<String, String>,
    #[serde(default)]
    pub unit_limit: Option<u32>,
    #[serde(default)]
    pub money: Option<Vec<PlayerMoney>>,
    #[serde(default)]
    pub win: Option<Vec<String>>,
    #[serde(default)]
    pub defeat: Option<Vec<String>>,
    #[serde(default)]
    pub cases: Option<Vec<Case>>,
    #[serde(default)]
    pub ordered_cases: Option<Vec<Case>>,
    #[serde(default)]
    pub unordered_cases: Option<Vec<Case>>,
    #[serde(default)]
    pub available_store_units: Option<Vec<String>>,
    #[serde(default)]
    pub open_maps: Option<Vec<OpenMap>>,
    #[serde(default)]
    pub is_open: Option<bool>,
    /// Localised names, objectives, help pages and briefings.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl MapDef {
    pub fn from_json(text: &str) -> Result<MapDef, serde_json::Error> {
        serde_json::from_str(text)
    }

    pub fn load(path: &Path) -> std::io::Result<MapDef> {
        let text = std::fs::read_to_string(path)?;
        MapDef::from_json(&text).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    pub fn tile_name(&self, x: i32, y: i32) -> Option<&str> {
        self.terrain.get(&format!("x{x}y{y}")).map(String::as_str)
    }

    /// Text for `key` in `lang`, falling back to English (`name-ru` → `name`).
    pub fn localized(&self, key: &str, lang: &str) -> Option<&Value> {
        if lang != "en" {
            if let Some(v) = self.extra.get(&format!("{key}-{lang}")) {
                return Some(v);
            }
        }
        self.extra.get(key)
    }

    pub fn localized_name(&self, lang: &str) -> String {
        if lang != "en" {
            if let Some(Value::String(s)) = self.extra.get(&format!("name-{lang}")) {
                return s.clone();
            }
        }
        self.name.clone()
    }
}

/// Terrain types by square, for path finding and combat.
#[derive(Clone, Debug)]
pub struct TerrainGrid {
    pub width: i32,
    pub height: i32,
    cells: Vec<Option<TerrainType>>,
}

impl TerrainGrid {
    pub fn from_map(map: &MapDef) -> TerrainGrid {
        let (width, height) = (map.size.width, map.size.height);
        let mut cells = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            for x in 0..width {
                cells.push(map.tile_name(x, y).and_then(TerrainType::from_tile));
            }
        }
        TerrainGrid { width, height, cells }
    }

    pub fn get(&self, x: i32, y: i32) -> Option<TerrainType> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        self.cells[(y * self.width + x) as usize]
    }
}
