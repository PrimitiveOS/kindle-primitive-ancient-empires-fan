//! The battle map, composed into one grey picture.
//!
//! Terrain follows the original's `drawMap`: grass-based squares (grass,
//! forest, hill, stone) are drawn on grass, with grass edges spilling over
//! lower neighbours (road, water, bridges). Units show their health in a small
//! pixel font, their level badge, the wisp aura and the poison colour, as the
//! original's unit layer does.

use ae1_core::battle::{Battle, PlayerKind};
use ae1_core::{MapDef, Terrain, Xy};
use ae2_render::board::{team_frame, Camera};
use primitive_ui::GrayImage;

use crate::assets::{team_level, Assets, Sprite, BASE};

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

    /// Draw `sprite` scaled to `w` × `h` at (`x`, `y`), blending by alpha.
    fn blit(&mut self, sprite: &Sprite, x: i32, y: i32, w: i32, h: i32) {
        if sprite.w == 0 || sprite.h == 0 || w <= 0 || h <= 0 {
            return;
        }
        for yy in y.max(0)..(y + h).min(self.h) {
            let sy = (((yy - y) as u32 * sprite.h) / h as u32).min(sprite.h - 1);
            for xx in x.max(0)..(x + w).min(self.w) {
                let sx = (((xx - x) as u32 * sprite.w) / w as u32).min(sprite.w - 1);
                let i = (sy * sprite.w + sx) as usize;
                let a = u32::from(sprite.alpha[i]);
                if a == 0 {
                    continue;
                }
                let t = (yy * self.w + xx) as usize;
                let dst = u32::from(self.px[t]);
                self.px[t] = ((u32::from(sprite.gray[i]) * a + dst * (255 - a)) / 255) as u8;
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
            for i in 0..t {
                for j in 0..len {
                    self.set(cx + dx * j, cy + dy * i, v);
                    self.set(cx + dx * i, cy + dy * j, v);
                }
            }
        }
    }
}

/// `drawMap` at 24 pixels a square.
pub fn compose_terrain(assets: &Assets, map: &MapDef) -> Sprite {
    let (w, h) = (map.size.width.max(0) as u32 * BASE, map.size.height.max(0) as u32 * BASE);
    let mut f = Frame { w: w as i32, h: h as i32, px: vec![255; (w * h) as usize] };
    let grid = map.terrain_grid();
    let size = BASE as i32;
    let half = size / 2;
    for (key, terrain) in &map.terrain {
        let Some((x, y)) = ae1_core::map::parse_key(key) else { continue };
        let (px, py) = (x * size, y * size);
        let draw = |f: &mut Frame, s: Option<&Sprite>, dx: i32, dy: i32| {
            if let Some(s) = s {
                f.blit(s, px + dx, py + dy, s.w as i32, s.h as i32);
            }
        };
        if terrain.on_green() {
            draw(&mut f, assets.tile(Terrain::Green), 0, 0);
            let near = |dx: i32, dy: i32| grid.get(&(x + dx, y + dy)).copied();
            let level = terrain.level();
            let lower = |t: Option<Terrain>| t.is_some_and(|t| t.level() < level);
            let (up, down, left, right) = (near(0, -1), near(0, 1), near(-1, 0), near(1, 0));
            for n in [2u8, 4, 6, 8, 1, 3, 7, 9] {
                let place = match n {
                    1 => near(-1, -1),
                    2 => up,
                    3 => near(1, -1),
                    4 => left,
                    6 => right,
                    7 => near(-1, 1),
                    8 => down,
                    _ => near(1, 1),
                };
                if place.is_none() {
                    continue;
                }
                let (show, dx, dy) = match n {
                    1 => (lower(up) && lower(left), 0, 0),
                    2 => (lower(place), 0, 0),
                    3 => (lower(up) && lower(right), half, 0),
                    4 => (lower(place), 0, 0),
                    6 => (lower(place), half, 0),
                    7 => (lower(down) && lower(left), 0, half),
                    8 => (lower(place), 0, half),
                    _ => (lower(down) && lower(right), half, half),
                };
                if show {
                    draw(&mut f, assets.angle(n), dx, dy);
                }
            }
        }
        if *terrain != Terrain::Green {
            draw(&mut f, assets.tile(*terrain), 0, 0);
        }
    }
    Sprite { w, h, alpha: vec![255; f.px.len()], gray: f.px }
}

/// Marks shown after an action: health changes, and the attack under way.
#[derive(Clone, Debug, Default)]
pub struct Marks {
    pub deltas: Vec<(Xy, f64)>,
    /// A unit gliding to its square: its id and how far it still is from it, in squares.
    pub slide: Option<(u32, f32, f32)>,
    /// The skull in flight, in squares.
    pub skull: Option<(f32, f32)>,
}

/// 3 × 5 digits for the health shown on units.
fn glyph(c: char) -> Option<[u8; 5]> {
    Some(match c {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        '+' => [0b000, 0b010, 0b111, 0b010, 0b000],
        _ => return None,
    })
}

/// Text in the pixel font, centred on `cx`, with an outline (`text-shadow`).
fn pixel_text(f: &mut Frame, text: &str, cx: i32, bottom: i32, k: i32, ink: u8, outline: u8) {
    let cell = 4 * k;
    let width = text.chars().count() as i32 * cell - k;
    let x0 = cx - width / 2;
    let y0 = bottom - 5 * k;
    for pass in 0..2 {
        for (i, c) in text.chars().enumerate() {
            let Some(rows) = glyph(c) else { continue };
            for (r, bits) in rows.iter().enumerate() {
                for col in 0..3 {
                    if bits & (0b100 >> col) == 0 {
                        continue;
                    }
                    let (x, y) = (x0 + i as i32 * cell + col * k, y0 + r as i32 * k);
                    if pass == 0 {
                        let o = (k / 2).max(1);
                        f.fill(x - o, y - o, k + 2 * o, k + 2 * o, outline);
                    } else {
                        f.fill(x, y, k, k, ink);
                    }
                }
            }
        }
    }
}

/// `util.round(n, 1)` written as the original writes numbers.
pub fn number(n: f64) -> String {
    let r = ae1_core::battle::round1(n);
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r:.1}")
    }
}

pub fn render(assets: &Assets, battle: &Battle, camera: &Camera, marks: &Marks, w: i32, h: i32) -> GrayImage {
    let s = camera.square();
    let k = camera.k();
    let mut f = Frame { w, h, px: vec![255; (w.max(0) * h.max(0)) as usize] };
    let (mw, mh) = (battle.map.size.width, battle.map.size.height);
    let at = |xy: Xy| (xy.x * s - camera.x, xy.y * s - camera.y);
    let terrain = assets.terrain(&battle.map);
    for y in 0..mh {
        for x in 0..mw {
            let (px, py) = at(Xy::new(x, y));
            if px + s < 0 || py + s < 0 || px >= w || py >= h {
                continue;
            }
            let tile = crop(&terrain, x as u32 * BASE, y as u32 * BASE);
            f.blit(&tile, px, py, s, s);
        }
    }
    // buildings (castles stand two squares tall)
    for b in &battle.buildings {
        let (px, py) = at(b.xy());
        if let Some(sp) = assets.building(b.kind, b.color) {
            let tall = (sp.h / sp.w.max(1)) as i32;
            f.blit(sp, px, py - s * (tall - 1), s, s * tall);
        }
    }
    // the reachable squares, tinted (`available-path-square`)
    let hl = &battle.highlight;
    for xy in &hl.path {
        let (px, py) = at(*xy);
        let inset = s / 20;
        let tint = hl.path_color.map_or(200, |c| team_level(Some(c)));
        for yy in py + inset..py + s - inset {
            for xx in px + inset..px + s - inset {
                if let Some(v) = f.get(xx, yy) {
                    let mixed = ((u32::from(v) + u32::from(tint.max(150))) / 2) as u8;
                    let dot = (xx - px) % (6 * k) == 3 * k && (yy - py) % (6 * k) == 3 * k;
                    f.set(xx, yy, if dot { 0 } else { 255 - (255 - mixed) / 2 });
                }
            }
        }
        f.frame_rect(px + inset, py + inset, s - 2 * inset, s - 2 * inset, 1.max(k / 2), 90);
    }
    // graves, then units
    for g in battle.graves.values() {
        let (px, py) = at(g.xy());
        if let Some(sp) = assets.plain("grave") {
            f.blit(sp, px, py, s, s);
        }
    }
    let sliding = marks.slide.map(|(id, ..)| id);
    let mut order: Vec<&ae1_core::battle::Unit> = battle.units.values().filter(|u| Some(u.id) != sliding).collect();
    // the moving unit goes over the others
    order.extend(battle.units.values().filter(|u| Some(u.id) == sliding));
    for u in order {
        let (mut px, mut py) = at(u.xy());
        if let Some((_, dx, dy)) = marks.slide.filter(|(id, ..)| *id == u.id) {
            px += (dx * s as f32) as i32;
            py += (dy * s as f32) as i32;
        }
        if let Some(sp) = assets.unit(u.kind, u.color) {
            f.blit(sp, px, py, s, s);
        }
        // team flag: the original tells teams by colour alone
        let t = s / 4;
        for dy in 0..t {
            for dx in 0..t - dy {
                let edge = dx == 0 || dy == 0 || dx + dy >= t - k;
                f.set(px + dx, py + dy, if edge { 0 } else { team_level(Some(u.color)) });
            }
        }
        // whose unit it is: a solid outline for the player's own units, dashed for the computer's
        let cpu = battle.player(u.player_id).is_some_and(|p| p.kind == PlayerKind::Cpu);
        team_frame(&mut f.px, f.w, f.h, px, py, s, k.max(3), cpu);
        if battle.ended.contains(&u.id) {
            // `.unit-end-turn`: half see-through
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
        if u.level > 0 {
            if let Some(sp) = assets.plain(&format!("level-{}", u.level.min(3))) {
                let lh = s / 4;
                let lw = lh * sp.w as i32 / sp.h.max(1) as i32;
                f.blit(sp, px + t, py, lw, lh);
            }
        }
        if u.under_wisp_aura {
            if let Some(sp) = assets.plain("aura") {
                f.blit(sp, px + s / 2, py, s / 2, s / 2);
            }
        }
        // health: white with a black outline; poisoned units show it inverted
        let (ink, outline) = if u.was_poisoned { (0, 255) } else { (255, 0) };
        pixel_text(&mut f, &number(u.shown_health), px + s / 2, py + s - k, k, ink, outline);
    }
    for xy in &hl.attack {
        let (px, py) = at(*xy);
        f.corners(px, py, s, 2 * k, s / 3, 255);
        f.corners(px + k, py + k, s - 2 * k, 2 * k, s / 3 - k, 0);
    }
    for xy in &hl.graves {
        let (px, py) = at(*xy);
        f.frame_rect(px + k, py + k, s - 2 * k, s - 2 * k, 2 * k, 0);
        if let Some(sp) = assets.plain("skull") {
            f.blit(sp, px + s / 4, py + s / 4, s / 2, s / 2);
        }
    }
    if let Some(xy) = hl.get_building {
        let (px, py) = at(xy);
        let color = battle.units.values().find(|u| u.xy() == xy).map(|u| u.color);
        if let Some(bi) = battle.building_at(xy) {
            if let Some(sp) = assets.getting(battle.buildings[bi].kind, color) {
                f.fill(px + s / 4 - k, py + s / 4 - k, s / 2 + 2 * k, s / 2 + 2 * k, 0);
                f.blit(sp, px + s / 4, py + s / 4, s / 2, s / 2);
            }
        }
    }
    if let Some(xy) = hl.go_to_store {
        let (px, py) = at(xy);
        // `.go-to-store-by-unit`: a coin mark; tap the castle again for the store
        if let Some(sp) = assets.plain("gold") {
            let bw = s / 2;
            let bh = bw * sp.h as i32 / sp.w.max(1) as i32;
            let (bx, by) = (px + s - bw - k, py + k);
            f.fill(bx - k, by - k, bw + 2 * k, bh + 2 * k, 0);
            f.fill(bx, by, bw, bh, 255);
            f.blit(sp, bx, by, bw, bh);
        }
    }
    if let Some(id) = hl.unit {
        if let Some(u) = battle.units.get(&id) {
            let (px, py) = at(u.xy());
            f.frame_rect(px, py, s, s, 2 * k, 0);
            f.frame_rect(px + 2 * k, py + 2 * k, s - 4 * k, s - 4 * k, k, 255);
        }
    }
    if let Some((sx, sy)) = marks.skull {
        let (px, py) = ((sx * s as f32) as i32 - camera.x, (sy * s as f32) as i32 - camera.y);
        if let Some(sp) = assets.plain("skull") {
            f.blit(sp, px + s / 8, py + s / 8, s * 3 / 4, s * 3 / 4);
        }
    }
    for &(xy, delta) in &marks.deltas {
        let (px, py) = at(xy);
        let text = if delta > 0.0 { format!("+{}", number(delta)) } else { number(delta) };
        pixel_text(&mut f, &text, px + s / 2, py + s / 2, k + 1, 0, 255);
    }
    GrayImage { width: w.max(0) as u32, height: h.max(0) as u32, pixels: f.px }
}

fn crop(src: &Sprite, x: u32, y: u32) -> Sprite {
    let mut gray = Vec::with_capacity((BASE * BASE) as usize);
    let mut alpha = Vec::with_capacity((BASE * BASE) as usize);
    for yy in y..y + BASE {
        for xx in x..x + BASE {
            let i = (yy.min(src.h.saturating_sub(1)) * src.w + xx.min(src.w.saturating_sub(1))) as usize;
            gray.push(src.gray.get(i).copied().unwrap_or(255));
            alpha.push(255);
        }
    }
    Sprite { w: BASE, h: BASE, gray, alpha }
}

/// One square of a map's terrain, for the status bar.
pub fn terrain_square(assets: &Assets, map: &MapDef, xy: Xy) -> Sprite {
    crop(&assets.terrain(map), xy.x.max(0) as u32 * BASE, xy.y.max(0) as u32 * BASE)
}
