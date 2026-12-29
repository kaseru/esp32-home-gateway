//! MQ-2 gas sensor (analog output): decides when there is gas. Modules differ a lot, so the level is compared with what
//! this very sensor shows in clean air, learned while it runs. Not a certified gas alarm.
//!
//! The sensor's resistance falls when there is gas. Its output is Vcc·RL/(RL+Rs), so Rs/RL = Vcc/Vout − 1.

/// The heater needs this long before readings mean anything
pub const WARM_UP_MS: u64 = 5 * 60_000;
const VCC_MV: f32 = 5000.0;
/// Gas: resistance under this share of clean air; over again above `CLEAR`
const ALARM: f32 = 0.4;
const CLEAR: f32 = 0.6;
/// Above this output there is gas whatever was learned (first start in a room already full of gas)
const ALWAYS_MV: f32 = 3500.0;
/// Samples (one a second) in a row needed to raise and to clear
const RAISE_N: u8 = 3;
const CLEAR_N: u8 = 10;
/// Clean air follows a rising resistance within minutes, a falling one over a day, so a slow leak is not learned
const UP: f32 = 1.0 / 600.0;
const DOWN: f32 = 1.0 / 86_400.0;

pub struct Gas {
    /// Rs/RL in clean air
    pub clean: Option<f32>,
    /// None while warming up
    pub active: Option<bool>,
    streak: u8,
}

pub fn ratio(out_mv: f32) -> f32 {
    VCC_MV / out_mv.clamp(10.0, VCC_MV - 10.0) - 1.0
}

impl Gas {
    pub fn new(clean: Option<f32>) -> Self {
        Self { clean: clean.filter(|c| c.is_finite() && *c > 0.0), active: None, streak: 0 }
    }

    /// One sample a second: output of the module in mV, and how long it has been powered. True when `active` changed.
    pub fn sample(&mut self, out_mv: f32, on_ms: u64) -> bool {
        if on_ms < WARM_UP_MS {
            return false;
        }
        let r = ratio(out_mv);
        let clean = *self.clean.get_or_insert(r);
        let was = self.active.unwrap_or(false);
        let flip = if was { r > clean * CLEAR && out_mv < ALWAYS_MV } else { r < clean * ALARM || out_mv >= ALWAYS_MV };
        self.streak = if flip { self.streak + 1 } else { 0 };
        let now = if self.streak >= if was { CLEAR_N } else { RAISE_N } {
            self.streak = 0;
            !was
        } else {
            was
        };
        if !now && !flip {
            self.clean = Some(clean + (r - clean) * if r > clean { UP } else { DOWN });
        }
        let changed = self.active != Some(now);
        self.active = Some(now);
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u64 = WARM_UP_MS;

    fn run(g: &mut Gas, mv: f32, n: u32) {
        for _ in 0..n {
            g.sample(mv, T);
        }
    }

    #[test]
    fn silent_while_warming_up() {
        let mut g = Gas::new(None);
        assert!(!g.sample(4500.0, T - 1));
        assert_eq!((g.active, g.clean), (None, None));
    }

    #[test]
    fn raises_and_clears() {
        let mut g = Gas::new(None);
        assert!(g.sample(400.0, T));
        run(&mut g, 400.0, 60);
        assert_eq!(g.active, Some(false));
        run(&mut g, 1200.0, 2);
        assert_eq!(g.active, Some(false), "a short spike is ignored");
        run(&mut g, 400.0, 1);
        run(&mut g, 1200.0, 3);
        assert_eq!(g.active, Some(true));
        run(&mut g, 1200.0, 100_000);
        assert_eq!(g.active, Some(true), "gas is never learned as clean air");
        run(&mut g, 420.0, 9);
        assert_eq!(g.active, Some(true));
        run(&mut g, 420.0, 1);
        assert_eq!(g.active, Some(false));
    }

    #[test]
    fn small_drift_is_no_alarm_and_a_leak_at_start_is() {
        let mut g = Gas::new(None);
        run(&mut g, 400.0, 10);
        run(&mut g, 600.0, 3600);
        assert_eq!(g.active, Some(false));
        // Saved clean air from before the restart
        let mut g = Gas::new(Some(ratio(400.0)));
        run(&mut g, 1500.0, 3);
        assert_eq!(g.active, Some(true));
        // Nothing learned yet
        let mut g = Gas::new(None);
        run(&mut g, 4000.0, 3);
        assert_eq!(g.active, Some(true));
    }
}
