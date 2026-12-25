//! Game art and data read from the app folder.
//!
//! The web edition's `www` folder (images and map pictures) and the JSON exported
//! from it (`data`) come in one archive, `game.tar` in the app folder (see the
//! `ae-pack` crate), and are read from it in place. Everything is turned into grey
//! levels with transparency here. The original
//! art is 24-pixel squares scaled up 4 or 8 times, so it is reduced back to
//! 24 pixels and scaled by whole numbers when drawn, which keeps it sharp.
//!
//! Team colours do not survive the change to grey, so the pixels that differ
//! between a sprite's blue and red versions are repainted in a grey level per
//! team: blue dark, red light, green middle, black darker, neutral pale.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use ae2_core::data::{BuildingType, Color, UnitType};
use ae2_core::{MapDef, MapType};
use ae_pack::Pack;
use serde_json::Value;

/// The size of one map square in the original art.
pub const BASE: u32 = 24;

#[derive(Clone, Debug)]
pub struct Sprite {
    pub w: u32,
    pub h: u32,
    pub gray: Vec<u8>,
    pub alpha: Vec<u8>,
}

/// A decoded picture, before it is turned into grey levels.
pub struct Rgba {
    pub w: u32,
    pub h: u32,
    pub px: Vec<[u8; 4]>,
}

/// The archive of the game files in the app folder.
pub const GAME_FILES: &str = "game.tar";

pub fn decode(path: &Path) -> Result<Rgba, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    decode_bytes(&bytes, &path.display().to_string())
}

/// A PNG from memory; `name` is for the error.
pub fn decode_bytes(bytes: &[u8], name: &str) -> Result<Rgba, String> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().map_err(|e| format!("{name}: {e}"))?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).map_err(|e| format!("{name}: {e}"))?;
    let (w, h) = (info.width, info.height);
    let n = (w * h) as usize;
    let mut px = Vec::with_capacity(n);
    let data = &buf[..info.buffer_size()];
    match info.color_type {
        png::ColorType::Rgba => px.extend(data.as_chunks::<4>().0.iter().copied()),
        png::ColorType::Rgb => px.extend(data.as_chunks::<3>().0.iter().map(|c| [c[0], c[1], c[2], 255])),
        png::ColorType::GrayscaleAlpha => px.extend(data.as_chunks::<2>().0.iter().map(|c| [c[0], c[0], c[0], c[1]])),
        png::ColorType::Grayscale => px.extend(data.iter().map(|&g| [g, g, g, 255])),
        png::ColorType::Indexed => return Err(format!("{name}: palette not expanded")),
    }
    Ok(Rgba { w, h, px })
}

fn luma(p: [u8; 4]) -> u8 {
    ((u32::from(p[0]) * 299 + u32::from(p[1]) * 587 + u32::from(p[2]) * 114) / 1000) as u8
}

impl Rgba {
    /// Keep one pixel from each `factor`-sized block (the art is integer-scaled).
    pub fn reduce(&self, factor: u32) -> Rgba {
        if factor <= 1 {
            return Rgba { w: self.w, h: self.h, px: self.px.clone() };
        }
        let (w, h) = (self.w / factor, self.h / factor);
        let mut px = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let sx = x * factor + factor / 2;
                let sy = y * factor + factor / 2;
                px.push(self.px[(sy * self.w + sx) as usize]);
            }
        }
        Rgba { w, h, px }
    }

    /// Scale down to `w` × `h` by averaging each target pixel's area (for pictures drawn at a
    /// scale that is not a whole number). Transparent pixels do not darken their neighbours.
    pub fn resample(&self, w: u32, h: u32) -> Rgba {
        let (w, h) = (w.max(1), h.max(1));
        let mut px = Vec::with_capacity((w * h) as usize);
        let (fx, fy) = (f64::from(self.w) / f64::from(w), f64::from(self.h) / f64::from(h));
        for y in 0..h {
            let (y0, y1) = (f64::from(y) * fy, f64::from(y + 1) * fy);
            for x in 0..w {
                let (x0, x1) = (f64::from(x) * fx, f64::from(x + 1) * fx);
                let mut sum = [0.0f64; 4];
                let mut area = 0.0;
                let mut sy = y0.floor() as u32;
                while f64::from(sy) < y1 && sy < self.h {
                    let cy = (f64::from(sy + 1)).min(y1) - f64::from(sy).max(y0);
                    let mut sx = x0.floor() as u32;
                    while f64::from(sx) < x1 && sx < self.w {
                        let cx = (f64::from(sx + 1)).min(x1) - f64::from(sx).max(x0);
                        let a = cx * cy;
                        let p = self.px[(sy * self.w + sx) as usize];
                        let alpha = f64::from(p[3]) / 255.0;
                        for (s, v) in sum.iter_mut().zip(p).take(3) {
                            *s += f64::from(v) * a * alpha;
                        }
                        sum[3] += a * alpha;
                        area += a;
                        sx += 1;
                    }
                    sy += 1;
                }
                let px_out = if sum[3] > 0.0 {
                    let c = |i: usize| (sum[i] / sum[3]).round().clamp(0.0, 255.0) as u8;
                    [c(0), c(1), c(2), ((sum[3] / area.max(f64::EPSILON)) * 255.0).round().clamp(0.0, 255.0) as u8]
                } else {
                    [0, 0, 0, 0]
                };
                px.push(px_out);
            }
        }
        Rgba { w, h, px }
    }

    #[cfg(test)]
    fn solid(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> Rgba {
        Rgba { w, h, px: (0..w * h).map(|i| f(i % w, i / w)).collect() }
    }

    fn crop_top(&self, h: u32) -> Rgba {
        Rgba { w: self.w, h, px: self.px[..(self.w * h) as usize].to_vec() }
    }

    /// Rows `y..y + h`, for pictures that stack several frames.
    pub fn rows(&self, y: u32, h: u32) -> Rgba {
        let (y, h) = (y.min(self.h), h.min(self.h.saturating_sub(y)));
        Rgba { w: self.w, h, px: self.px[(self.w * y) as usize..(self.w * (y + h)) as usize].to_vec() }
    }

    pub fn sprite(&self) -> Sprite {
        Sprite {
            w: self.w,
            h: self.h,
            gray: self.px.iter().map(|&p| luma(p)).collect(),
            alpha: self.px.iter().map(|p| p[3]).collect(),
        }
    }
}

/// Grey level for team-coloured pixels.
pub fn team_level(color: Color) -> u8 {
    match color {
        Color::Blue => 30,
        Color::Red => 238,
        Color::Green => 140,
        Color::Black => 80,
        Color::Gray => 196,
    }
}

/// Repaint the pixels that differ between the blue and red versions in the team's grey.
pub fn shade_team(sprite: &Rgba, blue: &Rgba, red: &Rgba, color: Color) -> Sprite {
    let mut s = sprite.sprite();
    let level = f32::from(team_level(color));
    for i in 0..s.gray.len() {
        if i >= blue.px.len() || i >= red.px.len() {
            break;
        }
        if s.alpha[i] > 0 && blue.px[i][..3] != red.px[i][..3] {
            let detail = (f32::from(s.gray[i]) - 128.0) * 0.25;
            s.gray[i] = (level + detail).clamp(0.0, 255.0) as u8;
        }
    }
    s
}

/// A picture of the web edition (`path` inside `www/`) from the archive.
pub fn www_picture(pack: &Pack, path: &str) -> Result<Rgba, String> {
    let name = format!("www/{path}");
    let bytes = pack.read(&name).map_err(|e| e.to_string())?;
    decode_bytes(&bytes, &name)
}

/// A JSON file of the exported data (`path` inside `data/`) from the archive.
pub fn data_json(pack: &Pack, path: &str) -> Result<Value, String> {
    let name = format!("data/{path}");
    let text = pack.read_to_string(&name).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))
}

/// Opens the archive of the game files in the app folder, with a message for the player if it is
/// missing or is not the game's.
pub fn open_game_files(dir: &Path, sign: &str) -> Result<Pack, String> {
    let path = dir.join(GAME_FILES);
    let pack = Pack::open(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("The game files ({GAME_FILES}) are missing from the app folder. Install the game again from Store."),
        _ => format!("The game files ({GAME_FILES}) cannot be read: {e}. Install the game again from Store."),
    })?;
    if !pack.contains(sign) || !pack.contains("data/maps.json") {
        return Err(format!("{GAME_FILES} does not hold this game's files. Install the game again from Store."));
    }
    Ok(pack)
}

pub struct Assets {
    pack: Pack,
    units: HashMap<(UnitType, Color), Sprite>,
    castles: HashMap<Color, Sprite>,
    farms: HashMap<Color, Sprite>,
    farm_destroyed: Option<Sprite>,
    well: Option<Sprite>,
    temple: Option<Sprite>,
    grave: Option<Sprite>,
    poison: Option<Sprite>,
    aura: Option<Sprite>,
    level_up: Option<Sprite>,
    /// The action icons of `i/ux` (`occupy-building`, `fix-building`, `open-store`, ...), 24 px.
    action_icons: HashMap<&'static str, Sprite>,
    /// `numbers-1-<sign>`: health and level digits, unscaled (48 × 64).
    digits: HashMap<String, Sprite>,
    /// The original's language tables by code, and the one in use.
    tables: HashMap<String, Value>,
    language: RefCell<String>,
    pub maps_index: Vec<Value>,
    pictures: RefCell<HashMap<String, Option<Rc<Sprite>>>>,
    maps: RefCell<HashMap<String, Option<Rc<MapDef>>>>,
    /// Terrain tiles and border pieces by the original's names (`terra-1`, `a-road-2`).
    tiles: HashMap<String, Sprite>,
    /// The editor's tool icons (`terrain`, `unit`, `building`, `eraser`).
    editor_icons: HashMap<String, Sprite>,
    /// The player's own maps, `usermaps/` in the app folder.
    pub user_dir: PathBuf,
    user_index: RefCell<Option<Vec<UserMapInfo>>>,
    /// Composed terrain of user maps, with the terrain it was made from.
    composed: RefCell<HashMap<String, (u64, Rc<Sprite>)>>,
}

/// One of the player's maps, for the lists.
#[derive(Clone, Debug)]
pub struct UserMapInfo {
    pub key: String,
    pub name: String,
    pub max_players: u32,
    pub width: i32,
    pub height: i32,
}

/// User maps are stored by name, `userMap_<name>`, as in the original's database.
pub const USER_MAP_PREFIX: &str = "userMap_";

/// The file of a user map. FAT names are case-insensitive and short, so the
/// name is hashed (FNV-1a); the name itself is kept inside the file.
pub fn user_map_file(dir: &Path, name: &str) -> PathBuf {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    dir.join(format!("{h:016x}.json"))
}

fn fingerprint(map: &MapDef) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut entries: Vec<(&String, &String)> = map.terrain.iter().collect();
    entries.sort();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    entries.hash(&mut h);
    (map.size.width, map.size.height).hash(&mut h);
    for b in &map.buildings {
        (b.x, b.y, b.kind == BuildingType::Farm).hash(&mut h);
    }
    h.finish()
}

const COLORS: [Color; 5] = [Color::Blue, Color::Red, Color::Green, Color::Black, Color::Gray];

/// The icons the original shows on a square for an action (`.show-occupy-building` and the
/// others in `css/map.css`).
pub const ACTION_ICONS: [&str; 5] = ["occupy-building", "fix-building", "open-store", "confirm-move", "confirm-attack"];

impl Assets {
    /// Load from the app folder: `www/` (the web edition's files) and `data/` (exported JSON).
    /// Load from the app folder's `game.tar`: `www/` (the web edition's files) and `data/`
    /// (exported JSON). The player's maps are files in `usermaps/`.
    pub fn load(dir: &Path) -> Result<Assets, String> {
        let pack = open_game_files(dir, "www/i/unit/grave.png")?;
        let maps_index = data_json(&pack, "maps.json")?.as_array().cloned().unwrap_or_default();
        let mut tables = HashMap::new();
        for (code, _) in crate::i18n::LANGUAGES {
            if let Ok(table) = data_json(&pack, &format!("lang/{code}.json")) {
                tables.insert(code.to_string(), table);
            }
        }

        let base = |p: &str, factor: u32, frame_h: Option<u32>| -> Result<Rgba, String> {
            let img = www_picture(&pack, p)?;
            let img = match frame_h {
                Some(h) => img.crop_top(h),
                None => img,
            };
            Ok(img.reduce(factor))
        };

        let mut units = HashMap::new();
        for kind in UnitType::ALL {
            let name = kind.name();
            let file = |c: Color| format!("i/unit/unit-{name}-{}.png", c.name());
            let (Ok(blue), Ok(red)) = (base(&file(Color::Blue), 8, Some(192)), base(&file(Color::Red), 8, Some(192))) else {
                continue;
            };
            for color in COLORS {
                if let Ok(img) = base(&file(color), 8, Some(192)) {
                    units.insert((kind, color), shade_team(&img, &blue, &red, color));
                }
            }
        }

        let mut castles = HashMap::new();
        let mut farms = HashMap::new();
        for (kind, map) in [("castle", &mut castles), ("farm", &mut farms)] {
            let file = |c: Color| format!("i/map/building/{kind}-{}.png", c.name());
            let (Ok(blue), Ok(red)) = (base(&file(Color::Blue), 8, None), base(&file(Color::Red), 8, None)) else {
                continue;
            };
            for color in COLORS {
                if let Ok(img) = base(&file(color), 8, None) {
                    map.insert(color, shade_team(&img, &blue, &red, color));
                }
            }
        }
        let plain = |p: &str, factor: u32| base(p, factor, None).ok().map(|r| r.sprite());

        let mut digits = HashMap::new();
        for sign in ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "def", "minus", "plus"] {
            if let Ok(img) = www_picture(&pack, &format!("i/fonts/numbers-1-{sign}.png")) {
                digits.insert(sign.to_string(), img.sprite());
            }
        }

        let mut tiles = HashMap::new();
        for name in crate::tiles::TERRAIN_TYPES {
            if let Ok(img) = www_picture(&pack, &format!("i/map/terra/terra/{name}.png")) {
                tiles.insert(name.to_string(), img.sprite());
            }
        }
        for kind in ["road", "water"] {
            for piece in crate::tiles::ANGLE_PIECES {
                if let Ok(img) = www_picture(&pack, &format!("i/map/terra/angle/{kind}-{piece}.png")) {
                    tiles.insert(format!("a-{kind}-{piece}"), img.sprite());
                }
            }
        }
        let mut editor_icons = HashMap::new();
        for name in ["terrain", "unit", "building", "eraser"] {
            if let Ok(img) = base(&format!("i/ui/map-editor/{name}.png"), 8, None) {
                editor_icons.insert(name.to_string(), img.sprite());
            }
        }

        let mut action_icons = HashMap::new();
        for name in ACTION_ICONS {
            if let Ok(img) = base(&format!("i/ux/{name}.png"), 8, None) {
                action_icons.insert(name, img.sprite());
            }
        }

        Ok(Assets {
            tiles,
            editor_icons,
            action_icons,
            user_dir: dir.join("usermaps"),
            user_index: RefCell::new(None),
            composed: RefCell::new(HashMap::new()),
            units,
            castles,
            farms,
            farm_destroyed: plain("i/map/building/farm-destroyed.png", 8),
            well: plain("i/map/building/well.png", 8),
            temple: plain("i/map/building/temple.png", 8),
            grave: plain("i/unit/grave.png", 8),
            poison: www_picture(&pack, "i/unit/under-poison.png").ok().map(|r| r.sprite()),
            aura: www_picture(&pack, "i/unit/under-wisp-aura.png").ok().map(|r| r.sprite()),
            level_up: www_picture(&pack, "i/ux/level-up.png").ok().map(|r| r.reduce(4).sprite()),
            digits,
            tables,
            language: RefCell::new("en".into()),
            maps_index,
            pictures: RefCell::new(HashMap::new()),
            maps: RefCell::new(HashMap::new()),
            pack,
        })
    }

    pub fn unit(&self, kind: UnitType, color: Color) -> Option<&Sprite> {
        self.units.get(&(kind, color)).or_else(|| self.units.get(&(kind, Color::Gray)))
    }

    pub fn building(&self, kind: BuildingType, color: Option<Color>, destroyed: bool) -> Option<&Sprite> {
        let color = color.unwrap_or(Color::Gray);
        match kind {
            BuildingType::Castle => self.castles.get(&color),
            BuildingType::Farm if destroyed => self.farm_destroyed.as_ref(),
            BuildingType::Farm => self.farms.get(&color),
            BuildingType::Well => self.well.as_ref(),
            BuildingType::Temple => self.temple.as_ref(),
        }
    }

    pub fn grave(&self) -> Option<&Sprite> {
        self.grave.as_ref()
    }

    pub fn poison(&self) -> Option<&Sprite> {
        self.poison.as_ref()
    }

    pub fn aura(&self) -> Option<&Sprite> {
        self.aura.as_ref()
    }

    pub fn level_up(&self) -> Option<&Sprite> {
        self.level_up.as_ref()
    }

    /// One of the original's action icons (`ACTION_ICONS`).
    pub fn action_icon(&self, name: &str) -> Option<&Sprite> {
        self.action_icons.get(name)
    }

    pub fn digit(&self, sign: &str) -> Option<&Sprite> {
        self.digits.get(sign)
    }

    /// A picture from `www`, reduced by `factor`, loaded once.
    pub fn picture(&self, path: &str, factor: u32) -> Option<Rc<Sprite>> {
        let key = format!("{path}@{factor}");
        if let Some(p) = self.pictures.borrow().get(&key) {
            return p.clone();
        }
        let loaded = www_picture(&self.pack, path).ok().map(|r| Rc::new(r.reduce(factor).sprite()));
        self.pictures.borrow_mut().insert(key, loaded.clone());
        loaded
    }

    /// The pre-drawn terrain of a built-in map at 24 pixels a square (`www/map/<key>.png`).
    /// The pictures use 4 to 6 pixels per art pixel depending on the map's size.
    pub fn map_terrain(&self, key: &str, squares_wide: i32) -> Option<Rc<Sprite>> {
        let path = format!("map/{key}.png");
        let cache = format!("{path}@terrain");
        if let Some(p) = self.pictures.borrow().get(&cache) {
            return p.clone();
        }
        let loaded = www_picture(&self.pack, &path).ok().and_then(|raw| {
            let target = squares_wide.max(1) as u32 * BASE;
            if raw.w < target {
                return None;
            }
            if raw.w % target == 0 {
                return Some(Rc::new(raw.reduce(raw.w / target).sprite()));
            }
            // nearly half the maps are drawn 2.5, 3.5, 4.5 ... times the art: average down
            let h = ((u64::from(raw.h) * u64::from(target) + u64::from(raw.w) / 2) / u64::from(raw.w)) as u32;
            Some(Rc::new(raw.resample(target, h).sprite()))
        });
        self.pictures.borrow_mut().insert(cache, loaded.clone());
        loaded
    }

    pub fn map_preview(&self, key: &str) -> Option<Rc<Sprite>> {
        self.picture(&format!("map/{key}_preview.png"), 1)
    }

    pub fn tile(&self, name: &str) -> Option<&Sprite> {
        self.tiles.get(name)
    }

    pub fn editor_icon(&self, name: &str) -> Option<&Sprite> {
        self.editor_icons.get(name)
    }

    /// The terrain picture of a map at 24 pixels a square: the pre-drawn one of a
    /// built-in map, or one composed from the tiles for a user map.
    pub fn terrain(&self, key: &str, map: &MapDef) -> Option<Rc<Sprite>> {
        if map.map_type != MapType::UserMap {
            return self.map_terrain(key, map.size.width);
        }
        let print = fingerprint(map);
        if let Some((p, s)) = self.composed.borrow().get(key) {
            if *p == print {
                return Some(s.clone());
            }
        }
        let grid = crate::tiles::battle_grid(map);
        let sprite = Rc::new(crate::tiles::compose(self, map.size.width, map.size.height, &grid, true));
        self.composed.borrow_mut().insert(key.to_string(), (print, sprite.clone()));
        Some(sprite)
    }

    /// The list picture of a map: the shipped preview, or one drawn from a user map.
    pub fn preview(&self, key: &str) -> Option<Rc<Sprite>> {
        if !key.starts_with(USER_MAP_PREFIX) {
            return self.map_preview(key);
        }
        let cache = format!("{key}@preview");
        if let Some(p) = self.pictures.borrow().get(&cache) {
            return p.clone();
        }
        let made = self.map(key).map(|m| Rc::new(crate::tiles::preview(self, &m)));
        self.pictures.borrow_mut().insert(cache, made.clone());
        made
    }

    /// The player's maps, sorted as the original's lists are: by players, then name.
    pub fn user_maps(&self) -> Vec<UserMapInfo> {
        if let Some(list) = self.user_index.borrow().as_ref() {
            return list.clone();
        }
        let mut list: Vec<UserMapInfo> = std::fs::read_dir(&self.user_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| MapDef::load(&e.path()).ok())
            .filter(|m| m.map_type == MapType::UserMap)
            .map(|m| UserMapInfo {
                key: format!("{USER_MAP_PREFIX}{}", m.name),
                name: m.name.clone(),
                max_players: m.max_players,
                width: m.size.width,
                height: m.size.height,
            })
            .collect();
        list.sort_by_key(|m| sort_key(m.max_players, &m.name));
        *self.user_index.borrow_mut() = Some(list.clone());
        list
    }

    pub fn user_map_exists(&self, name: &str) -> bool {
        self.user_maps().iter().any(|m| m.name == name)
    }

    fn forget_user_map(&self, name: &str) {
        let key = format!("{USER_MAP_PREFIX}{name}");
        self.maps.borrow_mut().remove(&key);
        self.pictures.borrow_mut().remove(&format!("{key}@preview"));
        self.composed.borrow_mut().remove(&key);
        *self.user_index.borrow_mut() = None;
    }

    /// Store a user map under its name, replacing one of the same name.
    pub fn save_user_map(&self, map: &MapDef) -> std::io::Result<()> {
        let json = serde_json::to_vec(map).map_err(std::io::Error::other)?;
        let path = user_map_file(&self.user_dir, &map.name);
        primitive_app::with_storage(|| std::fs::create_dir_all(&self.user_dir))?;
        primitive_app::save(&path, &json)?;
        self.forget_user_map(&map.name);
        Ok(())
    }

    pub fn delete_user_map(&self, name: &str) -> std::io::Result<()> {
        let path = user_map_file(&self.user_dir, name);
        let result = primitive_app::with_storage(|| std::fs::remove_file(&path));
        self.forget_user_map(name);
        result
    }

    pub fn map(&self, key: &str) -> Option<Rc<MapDef>> {
        if let Some(m) = self.maps.borrow().get(key) {
            return m.clone();
        }
        let loaded = match key.strip_prefix(USER_MAP_PREFIX) {
            Some(name) => MapDef::load(&user_map_file(&self.user_dir, name)).ok(),
            None => self
                .pack
                .read_to_string(&format!("data/maps/{key}.json"))
                .ok()
                .and_then(|text| MapDef::from_json(&text).ok()),
        }
        .map(Rc::new);
        self.maps.borrow_mut().insert(key.to_string(), loaded.clone());
        loaded
    }

    pub fn set_language(&self, code: &str) {
        *self.language.borrow_mut() = code.to_string();
    }

    pub fn language(&self) -> String {
        self.language.borrow().clone()
    }

    /// The original's language table in use (English when it is missing).
    pub fn table(&self) -> &Value {
        static NULL: Value = Value::Null;
        let code = self.language();
        self.tables.get(&code).or_else(|| self.tables.get("en")).unwrap_or(&NULL)
    }

    /// Interface text in the language in use: the original's table, then this port's
    /// own words, then English, then the key itself.
    pub fn t(&self, key: &str) -> String {
        let code = self.language();
        if let Some(s) = self.table().get(key).and_then(Value::as_str) {
            return s.to_string();
        }
        if let Some(s) = crate::i18n::extra(&code, key) {
            return s.to_string();
        }
        if let Some(s) = self.tables.get("en").and_then(|t| t.get(key)).and_then(Value::as_str) {
            return s.to_string();
        }
        key.to_string()
    }

    /// Keys of the built-in maps of one type, in order. Skirmish maps are sorted as the
    /// original's list is: `maxPlayers + name` in the language in use, compared as text.
    pub fn map_keys(&self, map_type: &str) -> Vec<String> {
        let mut maps: Vec<(String, String)> = self
            .maps_index
            .iter()
            .filter(|m| m["type"] == map_type)
            .filter_map(|m| {
                let key = m["jsMapKey"].as_str()?.to_string();
                Some((key, self.sort_name(m)))
            })
            .collect();
        if map_type == "skirmish" {
            maps.sort_by(|a, b| a.1.cmp(&b.1));
        }
        maps.into_iter().map(|(k, _)| k).collect()
    }

    fn sort_name(&self, entry: &Value) -> String {
        let lang = self.language();
        let max = entry["maxPlayers"].as_u64().unwrap_or(0) as u32;
        let field = format!("name-{lang}");
        let name = match entry.get(&field).and_then(Value::as_str) {
            Some(n) => n.to_string(),
            None if lang != "en" => entry["jsMapKey"]
                .as_str()
                .and_then(|k| self.map(k))
                .map_or_else(|| entry["name"].as_str().unwrap_or("").to_string(), |m| m.localized_name(&lang)),
            None => entry["name"].as_str().unwrap_or("").to_string(),
        };
        sort_key(max, &name)
    }
}

/// `a.maxPlayers + aName`: the list order of the original's map lists.
fn sort_key(max_players: u32, name: &str) -> String {
    format!("{max_players}{name}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_at_a_half_scale_is_averaged_down_to_whole_squares() {
        // two squares of 24 art pixels drawn 4.5 times: 216 wide, left half black, right white
        let raw = Rgba::solid(216, 108, |x, _| if x < 108 { [0, 0, 0, 255] } else { [255, 255, 255, 255] });
        let small = raw.resample(48, 24);
        assert_eq!((small.w, small.h), (48, 24));
        assert_eq!(small.px[0], [0, 0, 0, 255]);
        assert_eq!(small.px[47], [255, 255, 255, 255]);
        assert!(small.px.iter().all(|p| p[3] == 255), "an opaque picture stays opaque");
    }

    #[test]
    fn transparent_pixels_do_not_darken_their_neighbours() {
        let raw = Rgba::solid(9, 9, |x, _| if x % 2 == 0 { [200, 200, 200, 255] } else { [0, 0, 0, 0] });
        let small = raw.resample(2, 2);
        assert!(small.px.iter().all(|p| p[0] == 200), "the colour is the opaque pixels' own: {:?}", small.px);
        assert!(small.px.iter().all(|p| p[3] > 100 && p[3] < 160), "half covered is half opaque: {:?}", small.px);
    }
}
