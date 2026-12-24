//! `util.PathFinder`: a depth-first walk that spends movement points per square.
//!
//! The order of the squares it returns matters (the CPU rates them in that
//! order), so the walk is the original's: right, left, down, up, revisiting a
//! square only with more points left than before. Squares off the map cost one
//! point; the callers drop them afterwards, as the original does.

use crate::data::{RunType, Terrain, WATER_FLOW_RESISTANCE};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct Xy {
    pub x: i32,
    pub y: i32,
}

impl Xy {
    pub const fn new(x: i32, y: i32) -> Xy {
        Xy { x, y }
    }
}

struct Finder<'a> {
    terrain: Option<&'a dyn Fn(i32, i32) -> Option<Terrain>>,
    run: RunType,
    path: Vec<Xy>,
    done: Vec<(i32, i32, f64)>,
}

impl Finder<'_> {
    fn in_done(&self, x: i32, y: i32, mov: f64) -> bool {
        self.done.iter().any(|&(dx, dy, dm)| dx == x && dy == y && mov <= dm)
    }

    fn point(&mut self, x: i32, y: i32, mov: f64) {
        if self.in_done(x, y, mov) {
            return;
        }
        self.done.push((x, y, mov));
        if !self.path.iter().any(|p| p.x == x && p.y == y) {
            self.path.push(Xy::new(x, y));
        }
        self.go(x.wrapping_add(1), y, mov);
        self.go(x.wrapping_sub(1), y, mov);
        self.go(x, y.wrapping_add(1), mov);
        self.go(x, y.wrapping_sub(1), mov);
    }

    fn go(&mut self, x: i32, y: i32, mov: f64) {
        let mut resistance = 1.0;
        if let Some(terrain) = self.terrain {
            if let Some(square) = terrain(x, y) {
                match self.run {
                    RunType::Fly => resistance = 1.0,
                    RunType::Flow => {
                        if square == Terrain::Water {
                            resistance = WATER_FLOW_RESISTANCE;
                        }
                    }
                    RunType::Walk => resistance = square.path_resistance(),
                }
            }
        }
        if mov >= resistance {
            self.point(x, y, mov - resistance);
        }
    }
}

/// Squares reachable from (`x`, `y`) with `mov` points. With `terrain` each
/// square costs its path resistance; without it every square costs one.
pub fn find(terrain: Option<&dyn Fn(i32, i32) -> Option<Terrain>>, run: RunType, x: i32, y: i32, mov: f64) -> Vec<Xy> {
    let mut f = Finder { terrain, run, path: Vec::new(), done: Vec::new() };
    f.point(x, y, mov);
    f.path
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_range_is_a_diamond_in_walk_order() {
        let p = find(None, RunType::Walk, 0, 0, 1.0);
        assert_eq!(p, vec![Xy::new(0, 0), Xy::new(1, 0), Xy::new(-1, 0), Xy::new(0, 1), Xy::new(0, -1)]);
        assert_eq!(find(None, RunType::Walk, 0, 0, 2.0).len(), 13);
    }
}
