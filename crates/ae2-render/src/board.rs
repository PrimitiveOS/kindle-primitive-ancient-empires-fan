//! The battle map, drawn into one grey picture.
//!
//! The kit shows pictures as opaque rectangles, so terrain, buildings, units
//! and the action marks are all composed here at a whole-number scale of the
//! 24-pixel art.

use ae2_core::battle::{AvailableActions, Battle, BuildingState, PlayerKind};
use ae2_core::data::{BuildingType, Color, UnitType};
use ae2_core::Xy;
use primitive_ui::GrayImage;

use crate::assets::{Assets, Sprite, BASE};

/// The square size in pixels: from 48 (2 art pixels) to 168 (7). A map is fitted to the view.
pub const MIN_SCALE: u32 = 48;
pub const MAX_SCALE: u32 = 168;
/// One zoom step, in pixels.
pub const ZOOM_STEP: i32 = 24;

/// The largest square size that fits the whole map in the view, within the zoom limits.
pub fn fit(map_w: i32, map_h: i32, view_w: i32, view_h: i32) -> u32 {
    let s = (view_w / map_w.max(1)).min(view_h / map_h.max(1));
    s.clamp(MIN_SCALE as i32, MAX_SCALE as i32) as u32
}

/// Which part of the map is visible, and how large its squares are (`scale`: pixels a square).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub scale: u32,
    /// Top-left corner of the visible area, in board pixels.
    pub x: i32,
    pub y: i32,
}

impl Camera {
    pub fn square(&self) -> i32 {
        self.scale as i32
    }

    /// The line thickness unit for marks (one per art pixel of 24).
    pub fn k(&self) -> i32 {
        (self.scale / BASE).max(1) as i32
    }

    /// Keep the view inside the map; centre a map smaller than the view.
    pub fn clamp(&mut self, map_w: i32, map_h: i32, view_w: i32, view_h: i32) {
        let (bw, bh) = (map_w * self.square(), map_h * self.square());
        self.x = if bw <= view_w { -(view_w - bw) / 2 } else { self.x.clamp(0, bw - view_w) };
        self.y = if bh <= view_h { -(view_h - bh) / 2 } else { self.y.clamp(0, bh - view_h) };
    }

    pub fn center_on(&mut self, xy: Xy, view_w: i32, view_h: i32) {
        let s = self.square();
        self.x = xy.x * s + s / 2 - view_w / 2;
        self.y = xy.y * s + s / 2 - view_h / 2;
    }

    /// The map square under a point of the view.
    pub fn square_at(&self, px: i32, py: i32) -> Xy {
        let s = self.square();
        Xy::new((px + self.x).div_euclid(s), (py + self.y).div_euclid(s))
    }

    /// Change the scale keeping the square under (`px`, `py`) in place.
    pub fn zoom(&mut self, scale: u32, px: i32, py: i32) {
        let scale = scale.clamp(MIN_SCALE, MAX_SCALE);
        if scale == self.scale {
            return;
        }
        let (bx, by) = (f64::from(px + self.x), f64::from(py + self.y));
        let ratio = f64::from(scale) / f64::from(self.scale);
        self.scale = scale;
        self.x = (bx * ratio) as i32 - px;
        self.y = (by * ratio) as i32 - py;
    }
}

/// A frame round a unit's square that tells whose unit it is: solid for the player's own
/// units, dashed for the computer's. The greys alone cannot separate the teams on the board.
#[allow(clippy::too_many_arguments)]
pub fn team_frame(px: &mut [u8], w: i32, h: i32, x: i32, y: i32, size: i32, t: i32, dashed: bool) {
    let mut set = |xx: i32, yy: i32| {
        if xx >= 0 && yy >= 0 && xx < w && yy < h {
            px[(yy * w + xx) as usize] = 0;
        }
    };
    let dash = (2 * t).max(1);
    for i in 0..size {
        if dashed && (i / dash) % 2 == 1 {
            continue;
        }
        for j in 0..t {
            set(x + i, y + j);
            set(x + i, y + size - 1 - j);
            set(x + j, y + i);
            set(x + size - 1 - j, y + i);
        }
    }
}

/// The outline's thickness for a square at this camera's size.
pub fn outline_width(camera: &Camera) -> i32 {
    camera.k().max(3)
}

/// Marks drawn on squares, from the battle's available actions.
#[derive(Default)]
pub struct Marks {
    pub moves: Vec<Xy>,
    pub reach: Vec<Xy>,
    pub targets: Vec<Xy>,
    /// Action icons on squares (`ACTION_ICONS`): occupy, rebuild, store, confirm.
    pub icons: Vec<(Xy, &'static str)>,
    pub selected: Option<Xy>,
    /// Health changes of the last action, shown on the unit.
    pub deltas: Vec<(Xy, i32)>,
    pub level_ups: Vec<Xy>,
    /// A unit gliding to its square: its id and how far it still is from it, in squares.
    pub slide: Option<(u32, f32, f32)>,
    /// The attack mark in flight, in squares.
    pub spark: Option<(f32, f32)>,
}

impl Marks {
    pub fn from_actions(a: &AvailableActions, battle: &Battle, selected: Option<Xy>) -> Marks {
        // `showAvailableActions`: graves to raise share the attack mark; the rest have icons
        let mut icons = Vec::new();
        icons.extend(a.confirm_move.map(|xy| (xy, "confirm-move")));
        icons.extend(a.confirm_attack.map(|xy| (xy, "confirm-attack")));
        icons.extend(a.building_to_fix.map(|bi| (battle.buildings[bi].xy(), "fix-building")));
        icons.extend(a.building_to_occupy.map(|bi| (battle.buildings[bi].xy(), "occupy-building")));
        icons.extend(a.open_store.map(|xy| (xy, "open-store")));
        let mut targets = a.units_under_attack.clone();
        targets.extend(a.graves_to_raise.iter().copied());
        Marks {
            moves: if a.path_without_team_unit.is_empty() { a.path_with_team_unit.clone() } else { a.path_without_team_unit.clone() },
            reach: a.attack_map_with_path.clone(),
            targets,
            icons,
            selected,
            ..Marks::default()
        }
    }
}

struct Frame {
    w: i32,
    h: i32,
    px: Vec<u8>,
}

impl Frame {
    fn set(&mut self, x: i32, y: i32, v: u8) {
        if x >= 0 && y >= 0 && x < self.w && y < self.h {
            self.px[(y * self.w + x) as usize] = v;
        }
    }

    fn get(&self, x: i32, y: i32) -> Option<u8> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h).then(|| self.px[(y * self.w + x) as usize])
    }

    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, v: u8) {
        for yy in y.max(0)..(y + h).min(self.h) {
            for xx in x.max(0)..(x + w).min(self.w) {
                self.px[(yy * self.w + xx) as usize] = v;
            }
        }
    }

    /// Draw `sprite` (or its `src` rows) stretched to `w` × `h` at (`x`, `y`), nearest pixel, alpha cut at half.
    fn blit(&mut self, sprite: &Sprite, x: i32, y: i32, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        for dy in 0..h {
            let ty = y + dy;
            if ty < 0 || ty >= self.h {
                continue;
            }
            let sy = (dy as u32 * sprite.h / h as u32).min(sprite.h - 1);
            for dx in 0..w {
                let tx = x + dx;
                if tx < 0 || tx >= self.w {
                    continue;
                }
                let sx = (dx as u32 * sprite.w / w as u32).min(sprite.w - 1);
                let i = (sy * sprite.w + sx) as usize;
                if sprite.alpha[i] >= 128 {
                    self.px[(ty * self.w + tx) as usize] = sprite.gray[i];
                }
            }
        }
    }

    /// White round the opaque part of `sprite` as `blit` would draw it, `t` wide, so an icon
    /// reads on any terrain or unit in grey.
    fn halo(&mut self, sprite: &Sprite, x: i32, y: i32, w: i32, h: i32, t: i32) {
        if w <= 0 || h <= 0 || sprite.w == 0 || sprite.h == 0 {
            return;
        }
        let opaque = |dx: i32, dy: i32| {
            if dx < 0 || dy < 0 || dx >= w || dy >= h {
                return false;
            }
            let sy = (dy as u32 * sprite.h / h as u32).min(sprite.h - 1);
            let sx = (dx as u32 * sprite.w / w as u32).min(sprite.w - 1);
            sprite.alpha[(sy * sprite.w + sx) as usize] >= 128
        };
        for dy in -t..h + t {
            for dx in -t..w + t {
                if opaque(dx, dy) {
                    continue;
                }
                let near = (-t..=t).any(|oy| (-t..=t).any(|ox| opaque(dx + ox, dy + oy)));
                if near {
                    self.set(x + dx, y + dy, 255);
                }
            }
        }
    }

    fn frame_rect(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, v: u8) {
        self.fill(x, y, w, t, v);
        self.fill(x, y + h - t, w, t, v);
        self.fill(x, y, t, h, v);
        self.fill(x + w - t, y, t, h, v);
    }

    fn corners(&mut self, x: i32, y: i32, s: i32, t: i32, len: i32, v: u8) {
        for (cx, cy, dx, dy) in [(x, y, 1, 1), (x + s - 1, y, -1, 1), (x, y + s - 1, 1, -1), (x + s - 1, y + s - 1, -1, -1)] {
            for i in 0..len {
                for j in 0..t {
                    self.set(cx + dx * i, cy + dy * j, v);
                    self.set(cx + dx * j, cy + dy * i, v);
                }
            }
        }
    }
}

/// Compose the visible part of the map.
pub fn render(assets: &Assets, battle: &Battle, camera: &Camera, marks: &Marks, w: i32, h: i32) -> GrayImage {
    let s = camera.square();
    let k = camera.k();
    let mut f = Frame { w, h, px: vec![255; (w.max(0) * h.max(0)) as usize] };
    let (mw, mh) = (battle.map.size.width, battle.map.size.height);
    let first = camera.square_at(0, 0);
    let last = camera.square_at(w - 1, h - 1);
    let x0 = first.x.max(0);
    let y0 = first.y.max(0);
    let x1 = last.x.min(mw - 1);
    let y1 = (last.y + 1).min(mh - 1);
    let at = |xy: Xy| (xy.x * s - camera.x, xy.y * s - camera.y);

    // terrain
    if let Some(terrain) = terrain_for(assets, battle) {
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = at(Xy::new(x, y));
                let tile = sub_sprite(&terrain, x as u32 * BASE, y as u32 * BASE, BASE, BASE);
                f.blit(&tile, px, py, s, s);
            }
        }
    } else {
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (px, py) = at(Xy::new(x, y));
                let level = battle.terrain_at(Xy::new(x, y)).map_or(200, |t| 255 - (t.defence() * 6) as u8);
                f.fill(px, py, s, s, level);
            }
        }
    }

    // squares the selected unit can reach: lighten and dot
    for xy in marks.moves.iter().chain(marks.reach.iter()) {
        let (px, py) = at(*xy);
        for yy in py..py + s {
            for xx in px..px + s {
                if let Some(v) = f.get(xx, yy) {
                    let lit = 255 - (255 - v) / 3;
                    let dot = (xx - px) % (6 * k) == 3 * k && (yy - py) % (6 * k) == 3 * k;
                    f.set(xx, yy, if dot { 0 } else { lit });
                }
            }
        }
        f.frame_rect(px, py, s, s, 1.max(k / 2), 120);
    }

    // buildings, graves, units in reading order so lower rows overlap upper ones
    for y in y0..=y1 {
        for x in x0..=x1 {
            let xy = Xy::new(x, y);
            let (px, py) = at(xy);
            if let Some(bi) = battle.building_at(xy) {
                let b = &battle.buildings[bi];
                let destroyed = b.state == BuildingState::Destroyed;
                if let Some(sp) = assets.building(b.kind, b.color, destroyed) {
                    let tall = (sp.h / sp.w.max(1)) as i32;
                    let top = if b.kind == BuildingType::Castle { py - s * (tall - 1) } else { py };
                    f.blit(sp, px, top, s, s * tall);
                }
            }
            if battle.grave_at(xy).is_some() && battle.unit_at(xy).is_none() {
                if let Some(sp) = assets.grave() {
                    f.blit(sp, px, py, s, s);
                }
            }
        }
    }
    let sliding = marks.slide.map(|(id, ..)| id);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let xy = Xy::new(x, y);
            let Some(ui) = battle.unit_at(xy) else { continue };
            let unit = &battle.units[ui];
            if Some(unit.id) == sliding {
                continue;
            }
            let (px, py) = at(xy);
            draw_unit(&mut f, assets, battle, unit, px, py, s, k);
        }
    }
    // whose farm or castle it is, over a unit standing on it (but not over its poison mark)
    for y in y0..=y1 {
        for x in x0..=x1 {
            let xy = Xy::new(x, y);
            let Some(bi) = battle.building_at(xy) else { continue };
            let b = &battle.buildings[bi];
            let Some(owner) = b.owner_id else { continue };
            if b.state == BuildingState::Destroyed || battle.unit_at(xy).is_some_and(|ui| battle.units[ui].poison_count > 0) {
                continue;
            }
            let cpu = battle.players.iter().chain(battle.removed_players.iter()).any(|p| p.id == owner && p.kind == PlayerKind::Cpu);
            let (px, py) = at(xy);
            owner_flag(&mut f, px, py, s, k, cpu);
        }
    }
    // the moving unit goes over the others (`.moving { z-index: 1 }`)
    if let Some((id, dx, dy)) = marks.slide {
        if let Some(unit) = battle.units.iter().find(|u| u.id == id) {
            let (px, py) = at(unit.xy());
            let (px, py) = (px + (dx * s as f32) as i32, py + (dy * s as f32) as i32);
            draw_unit(&mut f, assets, battle, unit, px, py, s, k);
        }
    }
    if let Some((sx, sy)) = marks.spark {
        let (px, py) = ((sx * s as f32) as i32 - camera.x, (sy * s as f32) as i32 - camera.y);
        f.corners(px, py, s, 2 * k, s / 3, 255);
        f.corners(px + k, py + k, s - 2 * k, 2 * k, s / 3 - k, 0);
    }

    for xy in &marks.targets {
        let (px, py) = at(*xy);
        f.corners(px, py, s, 2 * k, s / 3, 255);
        f.corners(px + k, py + k, s - 2 * k, 2 * k, s / 3 - k, 0);
    }
    for &(xy, delta) in &marks.deltas {
        let (px, py) = at(xy);
        let sign = if delta < 0 { "minus" } else { "plus" };
        let digits = delta.abs().to_string();
        let n = digits.len() as i32 + 1;
        let (w, h) = (s / 4, s / 2);
        let x0 = px + (s - n * w) / 2;
        let y0 = py + s / 4;
        f.fill(x0 - k, y0 - k, n * w + 2 * k, h + 2 * k, 255);
        f.frame_rect(x0 - k, y0 - k, n * w + 2 * k, h + 2 * k, k.max(1), 0);
        if let Some(sp) = assets.digit(sign) {
            f.blit(sp, x0, y0, w, h);
        }
        for (i, c) in digits.chars().enumerate() {
            if let Some(sp) = assets.digit(&c.to_string()) {
                f.blit(sp, x0 + (i as i32 + 1) * w, y0, w, h);
            }
        }
    }
    for &xy in &marks.level_ups {
        let (px, py) = at(xy);
        if let Some(sp) = assets.level_up() {
            let w = s * 3 / 2;
            let h = w * sp.h as i32 / sp.w.max(1) as i32;
            f.fill(px - s / 4 - k, py - h - k, w + 2 * k, h + 2 * k, 255);
            f.blit(sp, px - s / 4, py - h, w, h);
        }
    }
    if let Some(xy) = marks.selected {
        let (px, py) = at(xy);
        f.frame_rect(px, py, s, s, 2 * k, 0);
        f.frame_rect(px + 2 * k, py + 2 * k, s - 4 * k, s - 4 * k, k, 255);
    }
    // the action icons go over everything on their square, the selection frame too, as the
    // original's action layer does: the unit's own square is where it occupies or rebuilds
    for &(xy, name) in &marks.icons {
        let (px, py) = at(xy);
        match assets.action_icon(name) {
            Some(sp) => {
                f.halo(sp, px, py, s, s, k);
                f.blit(sp, px, py, s, s);
            }
            None => {
                f.frame_rect(px + k, py + k, s - 2 * k, s - 2 * k, 2 * k, 0);
                f.frame_rect(px + 3 * k, py + 3 * k, s - 6 * k, s - 6 * k, k, 255);
            }
        }
    }

    GrayImage { width: w.max(0) as u32, height: h.max(0) as u32, pixels: f.px }
}

/// A unit on a map with no battle (the editor).
pub struct SceneUnit {
    pub kind: UnitType,
    pub color: Color,
    pub xy: Xy,
}

/// A building on a map with no battle; `color` is `None` for a neutral one.
pub struct SceneBuilding {
    pub kind: BuildingType,
    pub color: Option<Color>,
    pub destroyed: bool,
    pub xy: Xy,
}

/// The editor's map: terrain, buildings and units, with the square grid the
/// original draws over the editor (`.square-grid`, #888 lines at the edges).
#[allow(clippy::too_many_arguments)]
pub fn render_scene(
    assets: &Assets,
    terrain: &Sprite,
    (mw, mh): (i32, i32),
    buildings: &[SceneBuilding],
    units: &[SceneUnit],
    camera: &Camera,
    w: i32,
    h: i32,
) -> GrayImage {
    let s = camera.square();
    let k = camera.k();
    let mut f = Frame { w, h, px: vec![255; (w.max(0) * h.max(0)) as usize] };
    let at = |xy: Xy| (xy.x * s - camera.x, xy.y * s - camera.y);
    for y in 0..mh {
        for x in 0..mw {
            let (px, py) = at(Xy::new(x, y));
            if px + s < 0 || py + s < 0 || px >= w || py >= h {
                continue;
            }
            let tile = sub_sprite(terrain, x as u32 * BASE, y as u32 * BASE, BASE, BASE);
            f.blit(&tile, px, py, s, s);
        }
    }
    let inside = |xy: Xy| xy.x >= 0 && xy.y >= 0 && xy.x < mw && xy.y < mh;
    let mut order: Vec<&SceneBuilding> = buildings.iter().filter(|b| inside(b.xy)).collect();
    order.sort_by_key(|b| (b.xy.y, b.xy.x));
    for b in order {
        let (px, py) = at(b.xy);
        if let Some(sp) = assets.building(b.kind, b.color, b.destroyed) {
            let tall = (sp.h / sp.w.max(1)) as i32;
            let top = if b.kind == BuildingType::Castle { py - s * (tall - 1) } else { py };
            f.blit(sp, px, top, s, s * tall);
        }
    }
    let mut order: Vec<&SceneUnit> = units.iter().filter(|u| inside(u.xy)).collect();
    order.sort_by_key(|u| (u.xy.y, u.xy.x));
    for u in order {
        let (px, py) = at(u.xy);
        if let Some(sp) = assets.unit(u.kind, u.color) {
            f.blit(sp, px, py, s, s);
        }
        let t = s / 4;
        for dy in 0..t {
            for dx in 0..t - dy {
                let edge = dx == 0 || dy == 0 || dx + dy >= t - k;
                f.set(px + dx, py + dy, if edge { 0 } else { crate::assets::team_level(u.color) });
            }
        }
    }
    let line = (k / 2).max(1);
    for y in 0..mh {
        for x in 0..mw {
            let (px, py) = at(Xy::new(x, y));
            f.frame_rect(px, py, s, s, line, 136);
        }
    }
    GrayImage { width: w.max(0) as u32, height: h.max(0) as u32, pixels: f.px }
}


/// One unit with its flag, health, level and states, at (`px`, `py`).
#[allow(clippy::too_many_arguments)]
fn draw_unit(f: &mut Frame, assets: &Assets, battle: &Battle, unit: &ae2_core::battle::Unit, px: i32, py: i32, s: i32, k: i32) {
    if let Some(sp) = assets.unit(unit.kind, unit.color) {
        f.blit(sp, px, py, s, s);
    }
    // team flag: a corner triangle in the team's grey, outlined, readable on any terrain
    let t = s / 4;
    for dy in 0..t {
        for dx in 0..t - dy {
            let edge = dx == 0 || dy == 0 || dx + dy >= t - k;
            f.set(px + dx, py + dy, if edge { 0 } else { crate::assets::team_level(unit.color) });
        }
    }
    // whose unit it is: a solid outline for the player's own units, dashed for the computer's
    let cpu = battle.players.iter().any(|p| Some(p.id) == unit.owner_id && p.kind == PlayerKind::Cpu);
    team_frame(&mut f.px, f.w, f.h, px, py, s, k.max(3), cpu);
    if !unit.is_active && battle.active_player == unit.owner_id {
        // spent units are drawn faded, like the original's grey-out
        for yy in py..py + s {
            for xx in px..px + s {
                if (xx + yy) % 2 == 0 {
                    if let Some(v) = f.get(xx, yy) {
                        f.set(xx, yy, 255 - (255 - v) / 2);
                    }
                }
            }
        }
    }
    if unit.health < 100 {
        draw_number(f, assets, unit.health, px, py + s - s / 3, s / 4, s / 3);
    }
    if unit.level > 0 {
        draw_number(f, assets, unit.level, px + s - s / 4 - s / 8, py + s - s / 3, s / 4, s / 3);
    }
    if unit.poison_count > 0 {
        if let Some(sp) = assets.poison() {
            f.blit(sp, px + s - s / 3, py, s / 3, s / 2);
        }
    }
    if unit.under_wisp_aura {
        if let Some(sp) = assets.aura() {
            f.blit(sp, px, py, s / 3, s / 3);
        }
    }
}

/// The owner's flag on a farm or castle, in the square's top-right corner: a black flag for the
/// player's own buildings, a white one for the computer's, as the units' solid and dashed
/// outlines. Team greys alone do not tell a taken farm from a neutral one on e-ink.
fn owner_flag(f: &mut Frame, px: i32, py: i32, s: i32, k: i32, cpu: bool) {
    let h = (s * 3 / 8).max(6);
    let w = (s / 4).max(4);
    let pole = k.max(1);
    let x = px + s - w - pole - 2 * k;
    let y = py + 2 * k;
    let cloth = h * 3 / 5;
    // white edge, so the flag stands out on dark art
    f.fill(x - k, y - k, pole + 2 * k, h + 2 * k, 255);
    f.fill(x + pole, y - k, w + k, cloth + 2 * k, 255);
    f.fill(x, y, pole, h, 0);
    f.fill(x + pole, y, w, cloth, 0);
    if cpu {
        f.fill(x + pole + k, y + k, w - 2 * k, cloth - 2 * k, 255);
    }
}

fn terrain_for(assets: &Assets, battle: &Battle) -> Option<std::rc::Rc<Sprite>> {
    let sprite = assets.terrain(&battle.js_map_key, &battle.map)?;
    let expected = battle.map.size.width as u32 * BASE;
    (sprite.w == expected).then_some(sprite)
}

fn sub_sprite(src: &Sprite, x: u32, y: u32, w: u32, h: u32) -> Sprite {
    let mut gray = Vec::with_capacity((w * h) as usize);
    let mut alpha = Vec::with_capacity((w * h) as usize);
    for yy in y..y + h {
        for xx in x..x + w {
            let i = (yy.min(src.h - 1) * src.w + xx.min(src.w - 1)) as usize;
            gray.push(src.gray[i]);
            alpha.push(src.alpha[i]);
        }
    }
    Sprite { w, h, gray, alpha }
}

/// Health or level in the game's own digit font, each digit `w` × `h`, right after `x`.
fn draw_number(f: &mut Frame, assets: &Assets, value: i32, x: i32, y: i32, w: i32, h: i32) {
    let text = value.to_string();
    let n = text.len() as i32;
    // white backing keeps digits legible on any terrain
    f.fill(x, y, w * n, h, 255);
    for (i, c) in text.chars().enumerate() {
        if let Some(sp) = assets.digit(&c.to_string()) {
            f.blit(sp, x + i as i32 * w, y, w, h);
        }
    }
}
