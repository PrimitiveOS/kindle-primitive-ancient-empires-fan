//! `PathFinder` from `base-unit.js`.
//!
//! A depth-first flood that tries left, right, up, down from each square and
//! revisits a square only with more movement left than before. The order of
//! the returned squares matters to the CPU player, so the search order is kept.

use crate::data::{MoveType, TerrainType, WATER_FLOW_PATH_RESISTANCE};
use crate::map::{TerrainGrid, Xy};

pub struct PathQuery<'a> {
    /// Terrain costs apply when set (`relativeTypeSpace: true`); every step costs 1 otherwise.
    pub terrain: Option<&'a TerrainGrid>,
    pub move_type: MoveType,
    pub mov: i32,
    pub start: Xy,
    pub width: i32,
    pub height: i32,
    /// Squares that cannot be entered (`blackWholes`).
    pub blocked: &'a [Xy],
}

struct Search<'a> {
    q: &'a PathQuery<'a>,
    best_mov: Vec<i32>,
    seen: Vec<bool>,
    path: Vec<Xy>,
}

impl Search<'_> {
    fn idx(&self, x: i32, y: i32) -> usize {
        (y * self.q.width + x) as usize
    }

    fn run(&mut self, x: i32, y: i32, mov: i32) {
        let i = self.idx(x, y);
        if self.best_mov[i] >= mov {
            return;
        }
        self.best_mov[i] = mov;
        if !self.seen[i] {
            self.seen[i] = true;
            self.path.push(Xy::new(x, y));
        }
        self.try_square(x - 1, y, mov);
        self.try_square(x + 1, y, mov);
        self.try_square(x, y - 1, mov);
        self.try_square(x, y + 1, mov);
    }

    fn try_square(&mut self, x: i32, y: i32, mov: i32) {
        let q = self.q;
        if x > q.width - 1 || x < 0 || y > q.height - 1 || y < 0 {
            return;
        }
        if q.blocked.iter().any(|b| b.x == x && b.y == y) {
            return;
        }
        let resistance = match q.terrain {
            None => 1,
            Some(grid) => {
                let square = grid.get(x, y).unwrap_or(TerrainType::Terra);
                match q.move_type {
                    MoveType::Fly => 1,
                    MoveType::Flow if square == TerrainType::Water => WATER_FLOW_PATH_RESISTANCE,
                    _ => square.path_resistance(),
                }
            }
        };
        if mov >= resistance {
            self.run(x, y, mov - resistance);
        }
    }
}

/// `PathFinder.getAvailablePath`: reachable squares in discovery order, without the start.
pub fn available_path(q: &PathQuery) -> Vec<Xy> {
    let n = (q.width * q.height).max(0) as usize;
    let mut s = Search { q, best_mov: vec![i32::MIN; n], seen: vec![false; n], path: Vec::new() };
    if q.start.x >= 0 && q.start.y >= 0 && q.start.x < q.width && q.start.y < q.height {
        s.run(q.start.x, q.start.y, q.mov);
    }
    if !s.path.is_empty() {
        s.path.remove(0);
    }
    s.path
}

/// Squares within `range - 1` steps, ignoring terrain (attack, raise and aura reach).
pub fn diamond(start: Xy, range: i32, width: i32, height: i32) -> Vec<Xy> {
    available_path(&PathQuery {
        terrain: None,
        move_type: MoveType::Walk,
        mov: range - 1,
        start,
        width,
        height,
        blocked: &[],
    })
}
