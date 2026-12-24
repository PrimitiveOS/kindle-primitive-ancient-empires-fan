//! Source of `Math.random()` values.
//!
//! The parity harness replaces `Math.random` in the original JavaScript with the
//! same Mulberry32 generator, so both programs draw identical sequences.

pub trait Random {
    /// A value in `[0, 1)`, like `Math.random()`.
    fn random(&mut self) -> f64;
}

#[derive(Clone, Debug)]
pub struct Mulberry32 {
    state: u32,
}

impl Mulberry32 {
    pub fn new(seed: u32) -> Self {
        Self { state: seed }
    }
}

impl Random for Mulberry32 {
    fn random(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6D2B_79F5);
        let a = self.state;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

/// Generator seeded from the clock, for ordinary play.
pub fn from_time() -> Mulberry32 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u32)
        .unwrap_or(0x5EED);
    Mulberry32::new(nanos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_reference_sequence() {
        // node -e 'mulberry32(1)' printed by scripts/js-reference/harness.mjs --rng-check
        let mut r = Mulberry32::new(1);
        let first: Vec<f64> = (0..3).map(|_| r.random()).collect();
        assert_eq!(first, vec![0.6270739405881613, 0.002735721180215478, 0.5274470399599522]);
    }
}
