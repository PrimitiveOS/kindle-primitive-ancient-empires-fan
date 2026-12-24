//! Art and data of the first game, read from the app folder.
//!
//! `www/` is the web edition's folder; `data/` holds what
//! `scripts/js-reference/ae1-export.mjs` exported (maps, language tables and the
//! terrain tiles, which the original keeps inside a script). The art is
//! 24-pixel squares drawn three times larger, so it is reduced back to 24
//! pixels; team colours become grey levels as in the second game.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ae1_core::battle::Color;
use ae1_core::{BuildingKind, MapDef, Terrain, UnitKind};
use ae2_core::data::Color as TeamColor;
pub use ae2_render::assets::Sprite;
use ae2_render::assets::{decode, shade_team, Rgba};
use serde_json::Value;

pub const BASE: u32 = 24;

pub fn team(color: Option<Color>) -> TeamColor {
    match color {
        Some(Color::Blue) => TeamColor::Blue,
        Some(Color::Red) => TeamColor::Red,
        None => TeamColor::Gray,
    }
}

pub fn team_level(color: Option<Color>) -> u8 {
    ae2_render::assets::team_level(team(color))
}

/// A sprite whose frames are stacked: grey (neutral), red, blue.
struct Frames {
    gray: Sprite,
    red: Sprite,
    blue: Sprite,
}

fn frames(img: &Rgba, h: u32) -> Frames {
    let gray = img.rows(0, h);
    let red = img.rows(h, h);
    let blue = img.rows(2 * h, h);
    Frames {
        gray: gray.sprite(),
        red: shade_team(&red, &blue, &red, TeamColor::Red),
        blue: shade_team(&blue, &blue, &red, TeamColor::Blue),
    }
}

pub struct Assets {
    pub www: PathBuf,
    pub data: PathBuf,
    units: HashMap<(UnitKind, Color), Sprite>,
    farm: Option<Frames>,
    castle: Option<Frames>,
    castle_getting: Option<Frames>,
    tiles: HashMap<Terrain, Sprite>,
    angles: HashMap<u8, Sprite>,
    plain: HashMap<&'static str, Sprite>,
    tables: HashMap<String, Value>,
    language: RefCell<String>,
    pub maps_index: Vec<Value>,
    maps: RefCell<HashMap<String, Option<Rc<MapDef>>>>,
    pictures: RefCell<HashMap<String, Option<Rc<Sprite>>>>,
    terrain: RefCell<HashMap<String, Rc<Sprite>>>,
}

impl Assets {
    pub fn load(dir: &Path) -> Result<Assets, String> {
        let www = dir.join("www");
        let data = dir.join("data");
        if !www.join("img").is_dir() {
            return Err("Copy the web edition's www folder into the app folder.".into());
        }
        if !data.join("maps.json").is_file() {
            return Err("Add the exported game data (data/maps.json) to the app folder.".into());
        }
        let read_json = |p: PathBuf| -> Result<Value, String> {
            let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))
        };
        let maps_index = read_json(data.join("maps.json"))?.as_array().cloned().unwrap_or_default();
        let mut tables = HashMap::new();
        for code in ["en", "ru"] {
            if let Ok(t) = read_json(data.join(format!("lang/{code}.json"))) {
                tables.insert(code.to_string(), t);
            }
        }
        let img = |p: &str| decode(&www.join(p)).ok().map(|r| r.reduce(3));

        let mut units = HashMap::new();
        for kind in UnitKind::ALL {
            let Some(sheet) = img(&format!("img/unit/{}/sprite.png", kind.name())) else { continue };
            // blue on top, red below
            let blue = sheet.rows(0, BASE);
            let red = sheet.rows(BASE, BASE);
            units.insert((kind, Color::Blue), shade_team(&blue, &blue, &red, TeamColor::Blue));
            units.insert((kind, Color::Red), shade_team(&red, &blue, &red, TeamColor::Red));
        }
        let farm = img("img/build/farm.png").map(|i| frames(&i, BASE));
        let castle = img("img/build/castle.png").map(|i| frames(&i, 2 * BASE));
        let castle_getting = img("img/build/castle-getting.png").map(|i| frames(&i, BASE));

        let mut tiles = HashMap::new();
        for t in Terrain::ALL {
            if let Ok(r) = decode(&data.join(format!("tiles/{}.png", t.name()))) {
                tiles.insert(t, r.reduce(3).sprite());
            }
        }
        let mut angles = HashMap::new();
        for n in [1u8, 2, 3, 4, 6, 7, 8, 9] {
            if let Ok(r) = decode(&data.join(format!("tiles/angle-{n}.png"))) {
                angles.insert(n, r.reduce(3).sprite());
            }
        }
        let mut plain = HashMap::new();
        for (key, path) in [
            ("grave", "img/unit/grave.png"),
            ("skull", "img/unit/skull.png"),
            ("aura", "img/unit/wisp-aura.png"),
            ("level-1", "img/unit/level-item-1.png"),
            ("level-2", "img/unit/level-item-2.png"),
            ("level-3", "img/unit/level-item-3.png"),
            ("gold", "img/status-bar/gold.png"),
            ("damage", "img/status-bar/damage.png"),
            ("armor", "img/status-bar/armor.png"),
        ] {
            if let Some(r) = img(path) {
                plain.insert(key, r.sprite());
            }
        }
        Ok(Assets {
            units,
            farm,
            castle,
            castle_getting,
            tiles,
            angles,
            plain,
            tables,
            language: RefCell::new("en".into()),
            maps_index,
            maps: RefCell::new(HashMap::new()),
            pictures: RefCell::new(HashMap::new()),
            terrain: RefCell::new(HashMap::new()),
            www,
            data,
        })
    }

    pub fn unit(&self, kind: UnitKind, color: Color) -> Option<&Sprite> {
        self.units.get(&(kind, color))
    }

    fn pick(f: &Option<Frames>, color: Option<Color>) -> Option<&Sprite> {
        f.as_ref().map(|f| match color {
            Some(Color::Blue) => &f.blue,
            Some(Color::Red) => &f.red,
            None => &f.gray,
        })
    }

    pub fn building(&self, kind: BuildingKind, color: Option<Color>) -> Option<&Sprite> {
        match kind {
            BuildingKind::Farm => Self::pick(&self.farm, color),
            BuildingKind::Castle => Self::pick(&self.castle, color),
        }
    }

    /// The small building shown where a unit can take one (`.can-get-building`).
    pub fn getting(&self, kind: BuildingKind, color: Option<Color>) -> Option<&Sprite> {
        match kind {
            BuildingKind::Farm => Self::pick(&self.farm, color),
            BuildingKind::Castle => Self::pick(&self.castle_getting, color),
        }
    }

    pub fn tile(&self, t: Terrain) -> Option<&Sprite> {
        self.tiles.get(&t)
    }

    pub fn angle(&self, n: u8) -> Option<&Sprite> {
        self.angles.get(&n)
    }

    pub fn plain(&self, key: &str) -> Option<&Sprite> {
        self.plain.get(key)
    }

    /// A picture from `www`, reduced by `factor`, loaded once.
    pub fn picture(&self, path: &str, factor: u32) -> Option<Rc<Sprite>> {
        let key = format!("{path}@{factor}");
        if let Some(p) = self.pictures.borrow().get(&key) {
            return p.clone();
        }
        let loaded = decode(&self.www.join(path)).ok().map(|r| Rc::new(r.reduce(factor).sprite()));
        self.pictures.borrow_mut().insert(key, loaded.clone());
        loaded
    }

    pub fn map(&self, key: &str) -> Option<Rc<MapDef>> {
        if let Some(m) = self.maps.borrow().get(key) {
            return m.clone();
        }
        let loaded = MapDef::load(&self.data.join("maps").join(format!("{key}.json"))).ok().map(Rc::new);
        self.maps.borrow_mut().insert(key.to_string(), loaded.clone());
        loaded
    }

    /// Maps of one type, in the original's order.
    pub fn map_keys(&self, map_type: &str) -> Vec<String> {
        self.maps_index
            .iter()
            .filter(|m| m["type"] == map_type)
            .filter_map(|m| m["jsName"].as_str().map(str::to_string))
            .collect()
    }

    /// The terrain picture of a map at 24 pixels a square, composed once.
    pub fn terrain(&self, map: &MapDef) -> Rc<Sprite> {
        if let Some(s) = self.terrain.borrow().get(&map.js_name) {
            return s.clone();
        }
        let s = Rc::new(crate::board::compose_terrain(self, map));
        self.terrain.borrow_mut().insert(map.js_name.clone(), s.clone());
        s
    }

    pub fn set_language(&self, code: &str) {
        *self.language.borrow_mut() = code.to_string();
    }

    pub fn language(&self) -> String {
        self.language.borrow().clone()
    }

    pub fn table(&self) -> &Value {
        static NULL: Value = Value::Null;
        self.tables.get(&self.language()).or_else(|| self.tables.get("en")).unwrap_or(&NULL)
    }

    /// A value of the language table by a dotted path (`units.archer.name`), English when missing.
    pub fn t(&self, path: &str) -> String {
        let find = |t: &Value| {
            let mut v = t;
            for part in path.split('.') {
                v = v.get(part)?;
            }
            v.as_str().map(str::to_string)
        };
        if let Some(s) = find(self.table()) {
            return s;
        }
        if let Some(s) = crate::i18n::extra(&self.language(), path) {
            return s.to_string();
        }
        self.tables.get("en").and_then(find).unwrap_or_else(|| path.to_string())
    }

    /// The mission key path: `missions.<js>.<key>`. Mission 2's file and table use `c02_friendsAndEnemies`.
    pub fn mission_text(&self, js: &str, key: &str) -> String {
        let table = self.table();
        let v = table.get("missions").and_then(|m| m.get(js)).and_then(|m| m.get(key)).and_then(Value::as_str);
        match v {
            Some(s) => s.to_string(),
            None => self
                .tables
                .get("en")
                .and_then(|t| t.get("missions")?.get(js)?.get(key)?.as_str().map(str::to_string))
                .unwrap_or_default(),
        }
    }
}
