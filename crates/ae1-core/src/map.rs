//! Maps as exported by `scripts/js-reference/ae1-export.mjs`.

use std::collections::HashMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::data::{BuildingKind, Terrain};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Size {
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapUnit {
    #[serde(rename = "type")]
    pub kind: String,
    pub x: i32,
    pub y: i32,
    pub player_id: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapBuilding {
    #[serde(rename = "type")]
    pub kind: BuildingKind,
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub player_id: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapDef {
    pub js_name: String,
    #[serde(rename = "type")]
    pub map_type: String,
    pub name: String,
    #[serde(default)]
    pub mission_number: Option<u32>,
    pub size: Size,
    pub units: Vec<MapUnit>,
    pub buildings: Vec<MapBuilding>,
    /// `x3y7` → terrain, in the original's key order.
    pub terrain: Vec<(String, Terrain)>,
    #[serde(default)]
    pub available_units: Option<Vec<String>>,
}

impl MapDef {
    pub fn load(path: &Path) -> std::io::Result<MapDef> {
        let text = std::fs::read_to_string(path)?;
        serde_json::from_str(&text).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
    }

    pub fn is_mission(&self) -> bool {
        self.map_type == "mission"
    }

    pub fn terrain_grid(&self) -> HashMap<(i32, i32), Terrain> {
        self.terrain.iter().filter_map(|(k, t)| parse_key(k).map(|xy| (xy, *t))).collect()
    }
}

/// `x3y7` → (3, 7)
pub fn parse_key(key: &str) -> Option<(i32, i32)> {
    let (x, y) = key.strip_prefix('x')?.split_once('y')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}
