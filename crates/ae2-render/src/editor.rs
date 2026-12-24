//! The map editor (`map-editor.js`): paint terrain, place units and buildings,
//! grow or shrink the map at any edge, and save, open, delete or clear maps.
//!
//! The rules follow the original, including its quirks: the squares under a
//! building turn to road (grass under a farm) and stay so when the building is
//! erased; shrinking the map keeps what was cut off until the map is saved; and
//! saving closes gaps in the player numbers as the original does.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use ae2_core::data::{BuildingType, Color, UnitType};
use ae2_core::map::{MapBuilding, MapUnit, Size};
use ae2_core::{MapDef, MapType, Xy};
use primitive_app::Change;
use primitive_ui::{keyboard_key, screen_rect, Canvas, Editor, Layout, PageTurn, Pager, Press, Rect, BODY, CAPTION, TITLE};

use crate::assets::{team_level, Assets, Sprite};
use crate::battle_view::scaled;
use crate::board::{self, Camera, SceneBuilding, SceneUnit, MAX_SCALE, MIN_SCALE};
use crate::tiles;

/// `defaults.map.size`.
pub const MIN_SIZE: i32 = 4;
pub const MAX_SIZE: i32 = 25;

/// Colours in the original's order (`map.allColors`); grey is the neutral owner.
const ALL_COLORS: [Color; 5] = [Color::Blue, Color::Red, Color::Green, Color::Black, Color::Gray];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrushType {
    Terrain,
    Unit,
    Building,
}

impl BrushType {
    const ALL: [BrushType; 3] = [BrushType::Terrain, BrushType::Unit, BrushType::Building];

    fn icon(self) -> &'static str {
        match self {
            BrushType::Terrain => "terrain",
            BrushType::Unit => "unit",
            BrushType::Building => "building",
        }
    }
}

/// The tool in use. The original keeps one brush object for the whole session,
/// so the brush survives clearing the map and leaving the editor.
#[derive(Clone, Debug)]
pub struct Brush {
    pub kind: BrushType,
    pub color: Color,
    /// A terrain, unit or building name, `farm-destroyed`, or `eraser`.
    pub form: Option<String>,
}

impl Default for Brush {
    fn default() -> Self {
        Brush { kind: BrushType::Terrain, color: Color::Blue, form: None }
    }
}

#[derive(Clone, Debug)]
struct EditUnit {
    x: i32,
    y: i32,
    kind: UnitType,
    owner: i32,
}

#[derive(Clone, Debug)]
struct EditBuilding {
    x: i32,
    y: i32,
    kind: BuildingType,
    destroyed: bool,
    /// `None` for a neutral (grey) building.
    owner: Option<i32>,
}

#[derive(Clone, Debug)]
enum Popup {
    /// A ticket: a short message that any tap closes.
    Notice(String),
    Leave,
    Clear,
    Open { page: usize },
    Delete { page: usize },
    ConfirmDelete(String),
}

/// Sides the size buttons act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Up,
    Down,
    Left,
    Right,
}

pub struct MapEditor {
    width: i32,
    height: i32,
    w: i32,
    h: i32,
    terrain: HashMap<(i32, i32), String>,
    units: Vec<EditUnit>,
    buildings: Vec<EditBuilding>,
    pub brush: Brush,
    pub name: Editor,
    pub typing: bool,
    pub camera: Camera,
    popups: Vec<Popup>,
    /// Set when the player confirmed leaving.
    pub exit: bool,
    composed: RefCell<Option<Rc<Sprite>>>,
}

const LIST_ROWS: usize = 6;

impl MapEditor {
    /// A new 11 × 11 grass map (`defaultMap`).
    pub fn new(width: i32, height: i32, brush: Brush) -> MapEditor {
        let mut e = MapEditor {
            width,
            height,
            w: 11,
            h: 11,
            terrain: HashMap::new(),
            units: Vec::new(),
            buildings: Vec::new(),
            brush,
            name: Editor::new(40),
            typing: false,
            camera: Camera { scale: MIN_SCALE, x: 0, y: 0 },
            popups: Vec::new(),
            exit: false,
            composed: RefCell::new(None),
        };
        e.prepare_terrain();
        e.reset_camera();
        e
    }

    /// Open a saved map (`initialize({ map })`).
    fn open(&mut self, map: &MapDef) {
        let brush = self.brush.clone();
        *self = MapEditor::new(self.width, self.height, brush);
        self.w = map.size.width;
        self.h = map.size.height;
        self.terrain = map.terrain.iter().filter_map(|(k, v)| tiles::parse_key(k).map(|xy| (xy, v.clone()))).collect();
        for u in &map.units {
            let owner = u.owner_id.unwrap_or(0);
            // drawUnits: a commander is the owner's own commander
            let kind = if u.kind == "commander" || UnitType::from_name(&u.kind).is_some_and(UnitType::is_commander) {
                UnitType::COMMANDERS.get(owner as usize).copied()
            } else {
                UnitType::from_name(&u.kind)
            };
            if let Some(kind) = kind {
                self.units.push(EditUnit { x: u.x, y: u.y, kind, owner });
            }
        }
        for b in &map.buildings {
            let owner = b.owner_id.filter(|o| (0..4).contains(o));
            self.buildings.push(EditBuilding { x: b.x, y: b.y, kind: b.kind, destroyed: b.state == "destroyed", owner });
        }
        for c in map.name.chars() {
            self.name.press(primitive_ui::Key::Char(c));
        }
        self.prepare_terrain();
        self.reset_camera();
    }

    // ------------------------------------------------------------ layout

    fn r(&self, x: i32, y: i32, w: i32, h: i32) -> Rect {
        screen_rect(self.width, x, y, w, h)
    }

    fn px(&self, n: i32) -> i32 {
        screen_rect(self.width, n, 0, 0, 0).x
    }

    pub fn name_field(&self) -> Rect {
        self.r(40, 30, 760, 110)
    }

    fn size_label(&self) -> Rect {
        self.r(820, 30, 404, 110)
    }

    pub fn map_area(&self) -> Rect {
        self.r(150, 262, 964, 706)
    }

    /// The `-` and `+` buttons of one side, in the original's order.
    fn size_buttons(&self, side: Side) -> [(i32, Rect); 2] {
        match side {
            Side::Up => [(-1, self.r(462, 150, 160, 96)), (1, self.r(642, 150, 160, 96))],
            Side::Down => [(-1, self.r(462, 980, 160, 96)), (1, self.r(642, 980, 160, 96))],
            Side::Left => [(1, self.r(24, 500, 110, 110)), (-1, self.r(24, 630, 110, 110))],
            Side::Right => [(1, self.r(1130, 500, 110, 110)), (-1, self.r(1130, 630, 110, 110))],
        }
    }

    fn type_cell(&self, i: usize) -> Rect {
        self.r(40 + i as i32 * 130, 1100, 120, 120)
    }

    fn color_cell(&self, i: usize) -> Rect {
        self.r(450 + i as i32 * 130, 1100, 120, 120)
    }

    fn form_cell(&self, i: usize) -> Rect {
        let (col, row) = (i % 9, i / 9);
        self.r(40 + col as i32 * 132, 1240 + row as i32 * 130, 122, 120)
    }

    /// Save (or Replace), Open, Delete, Clean, Exit.
    pub fn status_button(&self, i: usize) -> Rect {
        self.r(40 + i as i32 * 240, 1530, 224, 120)
    }

    fn keyboard_layout(&self) -> Layout {
        Layout::new(self.width as u32, self.height as u32, 4, 5)
    }

    fn list_rect(&self) -> Rect {
        self.r(132, 300, 1000, 1080)
    }

    fn list_close(&self) -> Rect {
        self.r(842, 330, 250, 100)
    }

    pub fn list_row(&self, i: usize) -> Rect {
        self.r(172, 470 + i as i32 * 130, 920, 110)
    }

    pub fn row_delete(&self, row: Rect) -> Rect {
        let b = self.r(0, 0, 210, 90);
        Rect::new(row.x + row.w - b.w - self.px(10), row.y + (row.h - b.h) / 2, b.w, b.h)
    }

    fn list_pager(&self, page: usize, pages: usize) -> Pager {
        Pager { bounds: self.r(172, 1260, 920, 100), page, pages }
    }

    fn ask_rect(&self) -> Rect {
        self.r(132, 560, 1000, 460)
    }

    pub fn ask_buttons(&self) -> (Rect, Rect) {
        let p = self.ask_rect();
        let b = self.r(0, 0, 340, 110);
        let y = p.y + p.h - b.h - self.px(40);
        (Rect::new(p.x + self.px(100), y, b.w, b.h), Rect::new(p.x + p.w - self.px(100) - b.w, y, b.w, b.h))
    }

    fn notice_rect(&self) -> Rect {
        self.r(182, 700, 900, 280)
    }

    // ------------------------------------------------------------ state

    /// `drawMap`'s changes to the map: grass on missing squares, and the squares
    /// under buildings set to road (grass under farms).
    fn prepare_terrain(&mut self) {
        for x in 0..self.w {
            for y in 0..self.h {
                self.terrain.entry((x, y)).or_insert_with(|| "terra-1".to_string());
            }
        }
        for b in &self.buildings {
            if let Some(t) = self.terrain.get_mut(&(b.x, b.y)) {
                *t = if b.kind == BuildingType::Farm { "terra-1" } else { "road-1" }.to_string();
            }
        }
        *self.composed.borrow_mut() = None;
    }

    fn reset_camera(&mut self) {
        let area = self.map_area();
        let fits = crate::board::fit(self.w, self.h, area.w, area.h);
        self.camera = Camera { scale: fits, x: 0, y: 0 };
        self.camera.clamp(self.w, self.h, area.w, area.h);
    }

    pub fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }

    pub fn unit_count(&self) -> usize {
        self.units.len()
    }

    pub fn building_count(&self) -> usize {
        self.buildings.len()
    }

    pub fn terrain_at(&self, x: i32, y: i32) -> Option<&str> {
        self.terrain.get(&(x, y)).map(String::as_str)
    }

    /// The forms the tool panel offers for the brush (the `map-editor-tools` template).
    pub fn forms(&self) -> Vec<String> {
        let mut forms: Vec<String> = match self.brush.kind {
            BrushType::Terrain => tiles::TERRAIN_TYPES.iter().map(|s| s.to_string()).collect(),
            BrushType::Unit => {
                if self.brush.color == Color::Gray {
                    Vec::new()
                } else {
                    let at = ALL_COLORS.iter().position(|c| *c == self.brush.color).unwrap_or(0);
                    UnitType::ALL
                        .iter()
                        .filter(|t| !matches!(t, UnitType::SaethHeavensFury | UnitType::Crystal))
                        .filter(|t| !t.is_commander() || UnitType::COMMANDERS.iter().position(|c| c == *t) == Some(at))
                        .map(|t| t.name().to_string())
                        .collect()
                }
            }
            BrushType::Building => {
                let mut v: Vec<String> = ["castle", "farm", "well", "temple"].iter().map(|s| s.to_string()).collect();
                v.push("farm-destroyed".into());
                v
            }
        };
        forms.push("eraser".into());
        forms
    }

    /// Colours offered for the brush: none for terrain, no grey for units.
    pub fn colors(&self) -> Vec<Color> {
        match self.brush.kind {
            BrushType::Terrain => Vec::new(),
            BrushType::Unit => ALL_COLORS.iter().copied().filter(|c| *c != Color::Gray).collect(),
            BrushType::Building => ALL_COLORS.to_vec(),
        }
    }

    /// `onClick`: apply the brush to a square.
    pub fn paint(&mut self, xy: Xy) {
        let Some(form) = self.brush.form.clone() else { return };
        let player = Color::PLAYER_COLORS.iter().position(|c| *c == self.brush.color).map(|i| i as i32);
        match self.brush.kind {
            BrushType::Terrain => {
                let tile = if form == "eraser" { "terra-1".to_string() } else { form };
                self.terrain.insert((xy.x, xy.y), tile);
                self.prepare_terrain();
            }
            BrushType::Unit => {
                if let Some(i) = self.units.iter().position(|u| u.x == xy.x && u.y == xy.y) {
                    self.units.remove(i);
                }
                if form != "eraser" {
                    let Some(kind) = UnitType::from_name(&form) else { return };
                    if kind.is_commander() {
                        if let Some(i) = self.units.iter().position(|u| u.kind == kind) {
                            self.units.remove(i);
                        }
                    }
                    self.units.push(EditUnit { x: xy.x, y: xy.y, kind, owner: player.unwrap_or(-1) });
                }
            }
            BrushType::Building => {
                if let Some(i) = self.buildings.iter().position(|b| b.x == xy.x && b.y == xy.y) {
                    self.buildings.remove(i);
                }
                if form != "eraser" {
                    let (kind, destroyed, neutral) = match form.as_str() {
                        "farm-destroyed" => (BuildingType::Farm, true, true),
                        "castle" => (BuildingType::Castle, false, false),
                        "farm" => (BuildingType::Farm, false, false),
                        "well" => (BuildingType::Well, false, true),
                        "temple" => (BuildingType::Temple, false, true),
                        _ => return,
                    };
                    // a grey brush gives `playerColors.indexOf('gray')`, which drawBuildings makes neutral
                    let owner = if neutral { None } else { player };
                    self.buildings.push(EditBuilding { x: xy.x, y: xy.y, kind, destroyed, owner });
                }
                self.prepare_terrain();
            }
        }
    }

    /// `setMapSize`: grow or shrink at one side, keeping the map 4 to 25 squares.
    fn resize(&mut self, side: Side, delta: i32) {
        let vertical = matches!(side, Side::Up | Side::Down);
        let now = if vertical { self.h } else { self.w };
        if !(MIN_SIZE..=MAX_SIZE).contains(&(now + delta)) {
            return;
        }
        if vertical {
            self.h += delta;
        } else {
            self.w += delta;
        }
        let (dx, dy) = match side {
            Side::Up => (0, delta),
            Side::Left => (delta, 0),
            _ => (0, 0),
        };
        if dx != 0 || dy != 0 {
            self.terrain = self.terrain.drain().map(|((x, y), t)| ((x + dx, y + dy), t)).collect();
            for u in &mut self.units {
                u.x += dx;
                u.y += dy;
            }
            for b in &mut self.buildings {
                b.x += dx;
                b.y += dy;
            }
        }
        self.prepare_terrain();
        self.reset_camera();
    }

    /// `saveMap`: the map as stored, or the message that stops the save.
    pub fn end_map(&self, name: &str) -> Result<MapDef, &'static str> {
        if name.is_empty() {
            return Err("enterMapName");
        }
        let inside = |x: i32, y: i32| x >= 0 && y >= 0 && x < self.w && y < self.h;
        let terrain = self
            .terrain
            .iter()
            .filter(|((x, y), _)| inside(*x, *y))
            .map(|((x, y), t)| (format!("x{x}y{y}"), t.clone()))
            .collect();
        let mut buildings: Vec<MapBuilding> = self
            .buildings
            .iter()
            .filter(|b| inside(b.x, b.y))
            .map(|b| MapBuilding {
                kind: b.kind,
                x: b.x,
                y: b.y,
                state: if b.destroyed { "destroyed" } else { "normal" }.into(),
                owner_id: b.owner,
            })
            .collect();
        let mut units: Vec<MapUnit> = self
            .units
            .iter()
            .filter(|u| inside(u.x, u.y))
            .map(|u| MapUnit {
                kind: if u.kind.is_commander() { "commander".into() } else { u.kind.name().into() },
                x: u.x,
                y: u.y,
                owner_id: Some(u.owner),
            })
            .collect();
        // detectGap looks at the editor's own lists, which it never renumbers
        let ids: Vec<bool> = (0..4)
            .map(|k| self.units.iter().any(|u| u.owner == k) || self.buildings.iter().any(|b| b.owner == Some(k)))
            .collect();
        for i in 0..4 {
            if !ids[i as usize] {
                for j in i..4 {
                    for u in &mut units {
                        if let Some(o) = u.owner_id.as_mut().filter(|o| **o > j) {
                            *o -= 1;
                        }
                    }
                    for b in &mut buildings {
                        if let Some(o) = b.owner_id.as_mut().filter(|o| **o > j) {
                            *o -= 1;
                        }
                    }
                }
            }
        }
        let max_players = ids.iter().filter(|b| **b).count() as u32;
        if max_players < 2 {
            return Err("needMoreUnitsOrBuildings");
        }
        Ok(MapDef {
            map_type: MapType::UserMap,
            version: None,
            size: Size { width: self.w, height: self.h },
            max_players,
            name: name.to_string(),
            units,
            buildings,
            terrain,
            unit_limit: None,
            money: None,
            win: None,
            defeat: None,
            cases: None,
            ordered_cases: None,
            unordered_cases: None,
            available_store_units: None,
            open_maps: None,
            is_open: Some(true),
            extra: serde_json::Map::new(),
        })
    }

    fn save(&mut self, assets: &Assets) {
        let name = self.name.string().trim().to_string();
        match self.end_map(&name) {
            Err(key) => self.popups.push(Popup::Notice(assets.t(key))),
            Ok(map) => match assets.save_user_map(&map) {
                Ok(()) => self.popups.push(Popup::Notice(format!("{name} - {}", assets.t("mapHasBeenSaved")))),
                Err(e) => self.popups.push(Popup::Notice(format!("{} {e}", assets.t("couldNotSave")))),
            },
        }
    }

    // ------------------------------------------------------------ input

    pub fn tap(&mut self, assets: &Assets, x: f32, y: f32) -> Change {
        if let Some(popup) = self.popups.last().cloned() {
            return self.tap_popup(assets, popup, x, y);
        }
        if self.typing {
            let layout = self.keyboard_layout();
            if layout.keyboard_area().contains(x, y) {
                let done = assets.t("ok");
                return match keyboard_key(&layout, &self.name, &done, x, y) {
                    Some(key) => {
                        if let Press::Go = self.name.press(key) {
                            self.typing = false;
                            return Change::Full;
                        }
                        Change::Partial
                    }
                    None => Change::None,
                };
            }
            if self.name_field().contains(x, y) {
                return Change::None;
            }
            // the screen under the keyboard only closes it (`enableMapEditor`)
            self.typing = false;
            return Change::Full;
        }
        if self.name_field().contains(x, y) {
            self.typing = true;
            return Change::Full;
        }
        for side in [Side::Up, Side::Down, Side::Left, Side::Right] {
            for (delta, rect) in self.size_buttons(side) {
                if rect.contains(x, y) {
                    self.resize(side, delta);
                    return Change::Partial;
                }
            }
        }
        let area = self.map_area();
        if area.contains(x, y) {
            let xy = self.camera.square_at(x as i32 - area.x, y as i32 - area.y);
            if xy.x >= 0 && xy.y >= 0 && xy.x < self.w && xy.y < self.h {
                self.paint(xy);
                return Change::Partial;
            }
            return Change::None;
        }
        for (i, kind) in BrushType::ALL.into_iter().enumerate() {
            if self.type_cell(i).contains(x, y) {
                // setBrushType
                self.brush.kind = kind;
                self.brush.form = None;
                return Change::Partial;
            }
        }
        for (i, color) in self.colors().into_iter().enumerate() {
            if self.color_cell(i).contains(x, y) {
                // setBrushColor
                self.brush.color = color;
                self.brush.form = None;
                return Change::Partial;
            }
        }
        for (i, form) in self.forms().into_iter().enumerate() {
            if self.form_cell(i).contains(x, y) {
                self.brush.form = Some(form);
                return Change::Partial;
            }
        }
        if self.status_button(0).contains(x, y) {
            self.save(assets);
            return Change::Full;
        }
        if self.status_button(1).contains(x, y) {
            self.popups.push(Popup::Open { page: 0 });
            return Change::Full;
        }
        if self.status_button(2).contains(x, y) {
            self.popups.push(Popup::Delete { page: 0 });
            return Change::Full;
        }
        if self.status_button(3).contains(x, y) {
            self.popups.push(Popup::Clear);
            return Change::Full;
        }
        if self.status_button(4).contains(x, y) {
            self.popups.push(Popup::Leave);
            return Change::Full;
        }
        Change::None
    }

    fn tap_popup(&mut self, assets: &Assets, popup: Popup, x: f32, y: f32) -> Change {
        match popup {
            Popup::Notice(_) => {
                self.popups.pop();
                Change::Full
            }
            Popup::Leave | Popup::Clear | Popup::ConfirmDelete(_) => {
                let (yes, no) = self.ask_buttons();
                if no.contains(x, y) {
                    self.popups.pop();
                    return Change::Full;
                }
                if !yes.contains(x, y) {
                    return Change::None;
                }
                self.popups.pop();
                match popup {
                    Popup::Leave => self.exit = true,
                    Popup::Clear => {
                        let brush = self.brush.clone();
                        *self = MapEditor::new(self.width, self.height, brush);
                    }
                    Popup::ConfirmDelete(name) => {
                        let message = match assets.delete_user_map(&name) {
                            Ok(()) => format!("{name} - {}", assets.t("mapHasBeenDeleted")),
                            Err(e) => e.to_string(),
                        };
                        self.popups.push(Popup::Notice(message));
                    }
                    _ => {}
                }
                Change::Full
            }
            Popup::Open { page } | Popup::Delete { page } => {
                let deleting = matches!(popup, Popup::Delete { .. });
                if self.list_close().contains(x, y) {
                    self.popups.pop();
                    return Change::Full;
                }
                let maps = self.list_maps(assets, deleting);
                let pages = maps.len().div_ceil(LIST_ROWS).max(1);
                if pages > 1 {
                    let turn = self.list_pager(page, pages).hit(x, y);
                    let new = match turn {
                        Some(PageTurn::Next) => Some((page + 1).min(pages - 1)),
                        Some(PageTurn::Previous) => Some(page.saturating_sub(1)),
                        None => None,
                    };
                    if let Some(new) = new {
                        if let Some(Popup::Open { page } | Popup::Delete { page }) = self.popups.last_mut() {
                            *page = new;
                        }
                        return Change::Full;
                    }
                }
                for i in 0..LIST_ROWS {
                    let Some(info) = maps.get(page * LIST_ROWS + i) else { break };
                    let row = self.list_row(i);
                    if deleting {
                        if self.row_delete(row).contains(x, y) {
                            self.popups.push(Popup::ConfirmDelete(info.name.clone()));
                            return Change::Full;
                        }
                    } else if row.contains(x, y) {
                        // openMapInEditor
                        if let Some(map) = assets.map(&info.key) {
                            self.open(&map);
                        }
                        return Change::Full;
                    }
                }
                Change::None
            }
        }
    }

    /// Maps for the Open list (by players and name) or the Delete list (by name, the database's order).
    fn list_maps(&self, assets: &Assets, deleting: bool) -> Vec<crate::assets::UserMapInfo> {
        let mut maps = assets.user_maps();
        if deleting {
            maps.sort_by(|a, b| a.key.cmp(&b.key));
        }
        maps
    }

    pub fn pan(&mut self, dx: f32, dy: f32, start_y: f32) -> bool {
        let area = self.map_area();
        if !self.popups.is_empty() || self.typing || start_y < area.y as f32 || start_y >= (area.y + area.h) as f32 {
            return false;
        }
        let before = self.camera;
        self.camera.x -= dx as i32;
        self.camera.y -= dy as i32;
        self.camera.clamp(self.w, self.h, area.w, area.h);
        self.camera != before
    }

    pub fn zoom(&mut self, delta: i32) -> bool {
        let area = self.map_area();
        let before = self.camera;
        let scale = (self.camera.scale as i32 + delta * crate::board::ZOOM_STEP).clamp(MIN_SCALE as i32, MAX_SCALE as i32) as u32;
        self.camera.zoom(scale, area.w / 2, area.h / 2);
        self.camera.clamp(self.w, self.h, area.w, area.h);
        self.camera != before
    }

    // ------------------------------------------------------------ drawing

    fn terrain_picture(&self, assets: &Assets) -> Rc<Sprite> {
        if let Some(s) = self.composed.borrow().as_ref() {
            return s.clone();
        }
        let s = Rc::new(tiles::compose(assets, self.w, self.h, &self.terrain, true));
        *self.composed.borrow_mut() = Some(s.clone());
        s
    }

    pub fn draw(&self, canvas: &mut Canvas, assets: &Assets) {
        // name and size
        let field = self.name_field();
        if canvas.control_pressed(field, false) {
            canvas.panel(field, 12, 3, 0);
            canvas.text(
                Rect::new(field.x + self.px(24), field.y + self.px(30), field.w - self.px(48), self.px(56)),
                &self.name.string(),
                BODY.ink(255),
            );
        } else {
            canvas.single_line_field(field, &self.name, &assets.t("mapName"), false);
        }
        let label = self.size_label();
        canvas.text(
            Rect::new(label.x, label.y + self.px(24), label.w, self.px(70)),
            &format!("{}×{}", self.w, self.h),
            TITLE.center(),
        );

        // map; while the keyboard is up, only what lies above it (pictures are drawn over everything)
        let kb_top = if self.typing { self.keyboard_layout().keyboard_area().y } else { self.height };
        let full = self.map_area();
        let area = Rect::new(full.x, full.y, full.w, full.h.min(kb_top - full.y).max(0));
        let terrain = self.terrain_picture(assets);
        let buildings: Vec<SceneBuilding> = self
            .buildings
            .iter()
            .map(|b| SceneBuilding {
                kind: b.kind,
                color: b.owner.and_then(|o| Color::PLAYER_COLORS.get(o as usize).copied()),
                destroyed: b.destroyed,
                xy: Xy::new(b.x, b.y),
            })
            .collect();
        let units: Vec<SceneUnit> = self
            .units
            .iter()
            .map(|u| SceneUnit {
                kind: u.kind,
                color: Color::PLAYER_COLORS.get(u.owner as usize).copied().unwrap_or(Color::Gray),
                xy: Xy::new(u.x, u.y),
            })
            .collect();
        let image = board::render_scene(assets, &terrain, (self.w, self.h), &buildings, &units, &self.camera, area.w, area.h);
        canvas.picture(area, image);
        canvas.fill(Rect::new(area.x - self.px(3), area.y - self.px(3), area.w + self.px(6), self.px(3)), 0);
        canvas.fill(Rect::new(area.x - self.px(3), area.y + area.h, area.w + self.px(6), self.px(3)), 0);
        canvas.fill(Rect::new(area.x - self.px(3), area.y, self.px(3), area.h), 0);
        canvas.fill(Rect::new(area.x + area.w, area.y, self.px(3), area.h), 0);

        for side in [Side::Up, Side::Down, Side::Left, Side::Right] {
            for (delta, rect) in self.size_buttons(side) {
                if rect.y + rect.h <= kb_top {
                    canvas.button(rect, if delta < 0 { "-" } else { "+" }, false, false);
                }
            }
        }
        if self.typing {
            canvas.keyboard(self.name.layer, &assets.t("ok"), None);
            for popup in &self.popups {
                self.draw_popup(canvas, assets, popup);
            }
            return;
        }

        // tools
        for (i, kind) in BrushType::ALL.into_iter().enumerate() {
            self.tool_cell(canvas, self.type_cell(i), assets.editor_icon(kind.icon()), self.brush.kind == kind);
        }
        for (i, color) in self.colors().into_iter().enumerate() {
            let rect = self.color_cell(i);
            let pressed = canvas.control_pressed(rect, false);
            let selected = self.brush.color == color;
            canvas.panel(rect, 12, if selected { self.px(10) } else { self.px(3) }, if pressed { 0 } else { 255 });
            let inset = self.px(26);
            let swatch = Rect::new(rect.x + inset, rect.y + inset, rect.w - 2 * inset, rect.h - 2 * inset);
            canvas.fill(swatch, if pressed { 255 } else { 0 });
            canvas.fill(
                Rect::new(swatch.x + self.px(4), swatch.y + self.px(4), swatch.w - self.px(8), swatch.h - self.px(8)),
                team_level(color),
            );
        }
        for (i, form) in self.forms().into_iter().enumerate() {
            let picture = self.form_picture(assets, &form);
            self.tool_cell(canvas, self.form_cell(i), picture, self.brush.form.as_deref() == Some(form.as_str()));
        }

        // status bar
        let exists = assets.user_map_exists(self.name.string().trim());
        let save = assets.t(if exists { "replace" } else { "save" });
        let labels = [save, assets.t("open"), assets.t("delete"), assets.t("clean"), assets.t("exit")];
        for (i, label) in labels.iter().enumerate() {
            canvas.button(self.status_button(i), label, i == 0, false);
        }

        for popup in &self.popups {
            self.draw_popup(canvas, assets, popup);
        }
    }

    fn form_picture<'a>(&self, assets: &'a Assets, form: &str) -> Option<&'a Sprite> {
        if form == "eraser" {
            return assets.editor_icon("eraser");
        }
        match self.brush.kind {
            BrushType::Terrain => assets.tile(form),
            BrushType::Unit => UnitType::from_name(form).and_then(|t| assets.unit(t, self.brush.color)),
            BrushType::Building => {
                let color = (self.brush.color != Color::Gray).then_some(self.brush.color);
                match form {
                    "castle" => assets.building(BuildingType::Castle, color, false),
                    "farm" => assets.building(BuildingType::Farm, color, false),
                    "well" => assets.building(BuildingType::Well, None, false),
                    "temple" => assets.building(BuildingType::Temple, None, false),
                    "farm-destroyed" => assets.building(BuildingType::Farm, None, true),
                    _ => None,
                }
            }
        }
    }

    /// A picture tool: framed, with a heavy frame when chosen (the original dims the others).
    fn tool_cell(&self, canvas: &mut Canvas, rect: Rect, picture: Option<&Sprite>, selected: bool) {
        let pressed = canvas.control_pressed(rect, false);
        canvas.panel(rect, 12, if selected { self.px(10) } else { self.px(3) }, if pressed { 0 } else { 255 });
        let Some(sp) = picture else { return };
        let inset = self.px(18);
        let (bw, bh) = (rect.w - 2 * inset, rect.h - 2 * inset);
        let (w, h) = if i64::from(sp.w) * i64::from(bh) > i64::from(sp.h) * i64::from(bw) {
            (bw, (i64::from(bw) * i64::from(sp.h) / i64::from(sp.w.max(1))) as i32)
        } else {
            ((i64::from(bh) * i64::from(sp.w) / i64::from(sp.h.max(1))) as i32, bh)
        };
        let at = Rect::new(rect.x + (rect.w - w) / 2, rect.y + (rect.h - h) / 2, w, h);
        canvas.picture(at, scaled(sp, w, h, 255));
    }

    fn draw_popup(&self, canvas: &mut Canvas, assets: &Assets, popup: &Popup) {
        match popup {
            Popup::Notice(text) => {
                let p = self.notice_rect();
                canvas.popup(p);
                canvas.text(
                    Rect::new(p.x + self.px(40), p.y + self.px(70), p.w - self.px(80), self.px(160)),
                    text,
                    BODY.center().lines(3),
                );
            }
            Popup::Leave | Popup::Clear | Popup::ConfirmDelete(_) => {
                let p = self.ask_rect();
                canvas.popup(p);
                let key = match popup {
                    Popup::Leave => "areYouSureToLeaveMapEditor",
                    Popup::Clear => "cleanMapNotSavedDataWillBeLost",
                    _ => "youAreSureToDeleteMap",
                };
                canvas.text(
                    Rect::new(p.x + self.px(40), p.y + self.px(70), p.w - self.px(80), self.px(200)),
                    &assets.t(key),
                    TITLE.center().lines(3),
                );
                let (yes, no) = self.ask_buttons();
                canvas.button(yes, &assets.t("yes"), true, false);
                canvas.button(no, &assets.t("no"), false, false);
            }
            Popup::Open { page } | Popup::Delete { page } => {
                let deleting = matches!(popup, Popup::Delete { .. });
                let p = self.list_rect();
                canvas.popup(p);
                let maps = self.list_maps(assets, deleting);
                let header = if maps.is_empty() {
                    assets.t("noSavedMaps")
                } else if deleting {
                    assets.t("maps")
                } else {
                    assets.t("unsavedMapProgressWillBeLost")
                };
                canvas.text(Rect::new(p.x + self.px(40), p.y + self.px(36), self.px(660), self.px(110)), &header, BODY.bold().lines(2));
                canvas.button(self.list_close(), &assets.t("close"), false, false);
                for i in 0..LIST_ROWS {
                    let Some(info) = maps.get(page * LIST_ROWS + i) else { break };
                    let row = self.list_row(i);
                    let label = format!("({}) {}", info.max_players, info.name);
                    if deleting {
                        canvas.panel(row, 12, self.px(3), 255);
                        let del = self.row_delete(row);
                        canvas.text(
                            Rect::new(row.x + self.px(30), row.y + self.px(28), del.x - row.x - self.px(40), self.px(60)),
                            &label,
                            BODY,
                        );
                        canvas.button(del, &assets.t("delete"), false, false);
                    } else {
                        let pressed = canvas.control_pressed(row, false);
                        canvas.panel(row, 12, self.px(3), if pressed { 0 } else { 255 });
                        canvas.text(
                            Rect::new(row.x + self.px(30), row.y + self.px(28), row.w - self.px(60), self.px(60)),
                            &label,
                            BODY.ink(if pressed { 255 } else { 0 }),
                        );
                        let size = format!("{}×{}", info.width, info.height);
                        canvas.text(
                            Rect::new(row.x + row.w - self.px(200), row.y + self.px(34), self.px(170), self.px(50)),
                            &size,
                            CAPTION.right().ink(if pressed { 255 } else { 85 }),
                        );
                    }
                }
                let pages = maps.len().div_ceil(LIST_ROWS).max(1);
                if pages > 1 {
                    self.list_pager(*page, pages).draw(canvas, None);
                }
            }
        }
    }

    pub fn popup_count(&self) -> usize {
        self.popups.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> MapEditor {
        MapEditor::new(1264, 1680, Brush::default())
    }

    fn place(e: &mut MapEditor, kind: BrushType, color: Color, form: &str, x: i32, y: i32) {
        e.brush = Brush { kind, color, form: Some(form.into()) };
        e.paint(Xy::new(x, y));
    }

    #[test]
    fn new_map_is_grass() {
        let e = editor();
        assert_eq!(e.size(), (11, 11));
        assert_eq!(e.terrain_at(10, 10), Some("terra-1"));
        assert_eq!(e.end_map("x").unwrap_err(), "needMoreUnitsOrBuildings");
        assert_eq!(e.end_map("").unwrap_err(), "enterMapName");
    }

    #[test]
    fn buildings_put_road_under_them_and_commanders_are_unique() {
        let mut e = editor();
        place(&mut e, BrushType::Building, Color::Blue, "castle", 2, 2);
        assert_eq!(e.terrain_at(2, 2), Some("road-1"));
        place(&mut e, BrushType::Building, Color::Blue, "eraser", 2, 2);
        assert_eq!(e.building_count(), 0);
        assert_eq!(e.terrain_at(2, 2), Some("road-1"), "the road stays, as in the original");
        place(&mut e, BrushType::Unit, Color::Blue, "galamar", 1, 1);
        place(&mut e, BrushType::Unit, Color::Blue, "galamar", 3, 3);
        assert_eq!(e.unit_count(), 1);
    }

    #[test]
    fn save_closes_player_gaps_and_names_commanders() {
        let mut e = editor();
        place(&mut e, BrushType::Unit, Color::Blue, "galamar", 1, 1);
        place(&mut e, BrushType::Building, Color::Green, "castle", 5, 5);
        place(&mut e, BrushType::Building, Color::Gray, "castle", 7, 7);
        let map = e.end_map("Two").unwrap();
        assert_eq!(map.max_players, 2);
        assert_eq!(map.units[0].kind, "commander");
        let owners: Vec<Option<i32>> = map.buildings.iter().map(|b| b.owner_id).collect();
        assert_eq!(owners, vec![Some(1), None]);
        assert_eq!(map.terrain.len(), 121);
    }

    #[test]
    fn resizing_at_the_top_moves_everything_down() {
        let mut e = editor();
        place(&mut e, BrushType::Terrain, Color::Blue, "water-1", 0, 0);
        place(&mut e, BrushType::Unit, Color::Red, "soldier", 0, 0);
        e.resize(Side::Up, 1);
        assert_eq!(e.size(), (11, 12));
        assert_eq!(e.terrain_at(0, 1), Some("water-1"));
        assert_eq!(e.terrain_at(0, 0), Some("terra-1"));
        e.resize(Side::Up, -1);
        e.resize(Side::Up, -1);
        assert_eq!(e.size(), (11, 10));
        e.resize(Side::Up, 1);
        assert_eq!(e.terrain_at(0, 0), Some("water-1"), "cut squares come back until the map is saved");
        for _ in 0..30 {
            e.resize(Side::Right, 1);
        }
        assert_eq!(e.size().0, MAX_SIZE);
    }

    #[test]
    fn forms_follow_the_brush() {
        let mut e = editor();
        assert_eq!(e.forms().len(), 17);
        e.brush = Brush { kind: BrushType::Unit, color: Color::Red, form: None };
        let forms = e.forms();
        assert_eq!(forms[0], "valadorn");
        assert_eq!(forms.len(), 12);
        e.brush.color = Color::Gray;
        assert_eq!(e.forms(), vec!["eraser".to_string()]);
        e.brush.kind = BrushType::Building;
        assert_eq!(e.forms().len(), 6);
        assert_eq!(e.colors().len(), 5);
    }
}
