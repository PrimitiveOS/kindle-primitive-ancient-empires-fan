//! Terrain pictures composed from the 24-pixel tiles, for maps that have no
//! pre-drawn picture: user maps in battle, in the editor and in the map list.
//!
//! This follows `drawMap` in the original's battle and editor views: every
//! square gets its tile, then road and water squares get border pieces where a
//! neighbour is of another kind (bridges count as the same kind), with the
//! road's rule for the map's edges.

use std::collections::HashMap;

use ae2_core::data::BuildingType;
use ae2_core::MapDef;

use crate::assets::{Assets, Sprite, BASE};

/// The terrain tiles the editor offers, in the original's order (`map.terrainTypes`).
pub const TERRAIN_TYPES: [&str; 16] = [
    "bridge-1", "bridge-2", "forest-1", "forest-2", "hill-1", "road-1", "stone-1", "stone-2", "terra-1", "terra-2",
    "terra-3", "terra-4", "terra-5", "water-1", "water-2", "water-3",
];

/// Names of the border pieces, `a-<type>-<n>` in the original.
pub const ANGLE_PIECES: [&str; 12] = ["1", "2", "3", "4", "6", "7", "8", "9", "1-s", "3-s", "7-s", "9-s"];

/// Parse `x3y7`. Keys with a negative part are left out: they lie outside the map.
pub fn parse_key(key: &str) -> Option<(i32, i32)> {
    let rest = key.strip_prefix('x')?;
    let (x, y) = rest.split_once('y')?;
    let (x, y) = (x.parse::<i32>().ok()?, y.parse::<i32>().ok()?);
    (x >= 0 && y >= 0).then_some((x, y))
}

/// A map's terrain by square, with the squares under buildings changed as the
/// battle view does before drawing: farms stand on grass, other buildings on road.
pub fn battle_grid(map: &MapDef) -> HashMap<(i32, i32), String> {
    let mut grid: HashMap<(i32, i32), String> =
        map.terrain.iter().filter_map(|(k, v)| parse_key(k).map(|xy| (xy, v.clone()))).collect();
    for b in &map.buildings {
        if let Some(t) = grid.get_mut(&(b.x, b.y)) {
            *t = if b.kind == BuildingType::Farm { "terra-1" } else { "road-1" }.to_string();
        }
    }
    grid
}

struct Canvas24 {
    w: u32,
    h: u32,
    gray: Vec<u8>,
}

impl Canvas24 {
    /// Draw `sprite` at (`x`, `y`) at its own size, blending by its alpha.
    fn draw(&mut self, sprite: &Sprite, x: i32, y: i32) {
        for sy in 0..sprite.h as i32 {
            let ty = y + sy;
            if ty < 0 || ty >= self.h as i32 {
                continue;
            }
            for sx in 0..sprite.w as i32 {
                let tx = x + sx;
                if tx < 0 || tx >= self.w as i32 {
                    continue;
                }
                let i = (sy as u32 * sprite.w + sx as u32) as usize;
                let a = u32::from(sprite.alpha[i]);
                if a == 0 {
                    continue;
                }
                let t = (ty as u32 * self.w + tx as u32) as usize;
                let dst = u32::from(self.gray[t]);
                self.gray[t] = ((u32::from(sprite.gray[i]) * a + dst * (255 - a)) / 255) as u8;
            }
        }
    }
}

/// Compose a `w` × `h` map at 24 pixels a square. With `angles` off only the
/// tiles are drawn, as the original's map previews do.
pub fn compose(assets: &Assets, w: i32, h: i32, grid: &HashMap<(i32, i32), String>, angles: bool) -> Sprite {
    let (pw, ph) = (w.max(0) as u32 * BASE, h.max(0) as u32 * BASE);
    let mut c = Canvas24 { w: pw, h: ph, gray: vec![255; (pw * ph) as usize] };
    let size = BASE as i32;
    for (&(x, y), name) in grid {
        if let Some(tile) = assets.tile(name) {
            c.draw(tile, x * size, y * size);
        }
    }
    if !angles {
        return Sprite { w: pw, h: ph, alpha: vec![255; c.gray.len()], gray: c.gray };
    }
    let inside = |x: i32, y: i32| x >= 0 && y >= 0 && x < w && y < h;
    let half = size / 2;
    for kind in ["road", "water"] {
        for (&(x, y), value) in grid {
            if !value.contains(kind) {
                continue;
            }
            let real = |dx: i32, dy: i32| {
                let (nx, ny) = (x + dx, y + dy);
                if inside(nx, ny) {
                    grid.get(&(nx, ny)).map(String::as_str)
                } else {
                    None
                }
            };
            // `terrainN.indexOf(type) && terrainN.indexOf('bridge')`: true when the neighbour differs
            let differs = |t: Option<&str>| {
                let t = t.unwrap_or(value);
                t.find(kind) != Some(0) && t.find("bridge") != Some(0)
            };
            let (r1, r2, r3, r4, r6, r7, r8, r9) =
                (real(-1, -1), real(0, -1), real(1, -1), real(-1, 0), real(1, 0), real(-1, 1), real(0, 1), real(1, 1));
            let (t1, mut t2, t3, mut t4, mut t6, t7, mut t8, t9) =
                (differs(r1), differs(r2), differs(r3), differs(r4), differs(r6), differs(r7), differs(r8), differs(r9));
            if kind == "road" {
                if r2.is_none() {
                    t2 = !t4 || !t6;
                }
                if r4.is_none() {
                    t4 = !t2 || !t8;
                }
                if r6.is_none() {
                    t6 = !t2 || !t8;
                }
                if r8.is_none() {
                    t8 = !t4 || !t6;
                }
            }
            let (px, py) = (x * size, y * size);
            let mut piece = |name: &str, dx: i32, dy: i32| {
                if let Some(s) = assets.tile(&format!("a-{kind}-{name}")) {
                    c.draw(s, px + dx, py + dy);
                }
            };
            if t2 {
                piece("2", 0, 0);
            }
            if t4 {
                piece("4", 0, 0);
            }
            if t6 {
                piece("6", half, 0);
            }
            if t8 {
                piece("8", 0, half);
            }
            if t2 && t4 {
                piece("1", 0, 0);
            }
            if t2 && t6 {
                piece("3", half, 0);
            }
            if t4 && t8 {
                piece("7", 0, half);
            }
            if t6 && t8 {
                piece("9", half, half);
            }
            if !t2 && !t4 && t1 {
                piece("1-s", 0, 0);
            }
            if !t2 && !t6 && t3 {
                piece("3-s", half, 0);
            }
            if !t4 && !t8 && t7 {
                piece("7-s", 0, half);
            }
            if !t6 && !t8 && t9 {
                piece("9-s", half, half);
            }
        }
    }
    Sprite { w: pw, h: ph, alpha: vec![255; c.gray.len()], gray: c.gray }
}

/// A user map's list picture (`getPreviewFromData`): tiles, then buildings.
pub fn preview(assets: &Assets, map: &MapDef) -> Sprite {
    let grid: HashMap<(i32, i32), String> =
        map.terrain.iter().filter_map(|(k, v)| parse_key(k).map(|xy| (xy, v.clone()))).collect();
    let mut sprite = compose(assets, map.size.width, map.size.height, &grid, false);
    let mut c = Canvas24 { w: sprite.w, h: sprite.h, gray: std::mem::take(&mut sprite.gray) };
    let size = BASE as i32;
    for b in &map.buildings {
        let color = b.owner_id.and_then(|o| ae2_core::data::Color::PLAYER_COLORS.get(o as usize).copied());
        let destroyed = b.state == "destroyed";
        if let Some(s) = assets.building(b.kind, color, destroyed) {
            let tall = (s.h / s.w.max(1)) as i32;
            let top = if b.kind == BuildingType::Castle { b.y - (tall - 1) } else { b.y };
            c.draw(s, b.x * size, top * size);
        }
    }
    sprite.gray = c.gray;
    sprite
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_square_keys() {
        assert_eq!(parse_key("x3y17"), Some((3, 17)));
        assert_eq!(parse_key("x-1y2"), None);
        assert_eq!(parse_key("y2"), None);
    }
}
