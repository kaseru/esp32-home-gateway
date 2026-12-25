//! Fine dust sensor Winsen ZPH02 in PWM mode (MOD pin left open): once a second the output goes low, for longer the
//! more dust there is. Turns that low time into µg/m³ of PM2.5.

/// (low time in % of the period, µg/m³), read off the curve "PM2.5 low pulse rate" (figure 8) in the ZPH02 manual.
/// The sensor never goes below 0.5 %, so 5 µg/m³ means "5 or less".
const ZPH02: [(f32, f32); 19] = [
    (0.5, 5.0),
    (1.6, 20.0),
    (2.4, 30.0),
    (4.4, 50.0),
    (7.4, 75.0),
    (10.4, 100.0),
    (13.9, 125.0),
    (17.2, 150.0),
    (19.9, 175.0),
    (21.8, 200.0),
    (24.3, 225.0),
    (26.0, 250.0),
    (28.0, 275.0),
    (30.5, 300.0),
    (34.0, 325.0),
    (38.8, 350.0),
    (43.9, 375.0),
    (47.1, 390.0),
    (50.0, 410.0),
];

/// µg/m³ of PM2.5 for the low time in % of the period, held at both ends of the curve.
pub fn zph02_ugm3(low_pct: f32) -> f32 {
    let (first, last) = (ZPH02[0], ZPH02[ZPH02.len() - 1]);
    if low_pct <= first.0 {
        return first.1;
    }
    match ZPH02.windows(2).find(|w| low_pct <= w[1].0) {
        Some(w) => w[0].1 + (low_pct - w[0].0) * (w[1].1 - w[0].1) / (w[1].0 - w[0].0),
        None => last.1,
    }
}

/// Reading of a measuring window: `low_us` spent low in `pulses` complete pulses over `window_ms`. None when the pulses
/// do not come once a second (sensor unplugged, noise on the wire).
pub fn zph02_reading(low_us: u32, pulses: u32, window_ms: u64) -> Option<f32> {
    let expected = (window_ms / 1000) as u32;
    if pulses == 0 || pulses + 2 < expected || pulses > expected + 2 {
        return None;
    }
    let low_pct = low_us as f32 / pulses as f32 / 10_000.0;
    // Longest valid pulse is 50 %; leave room for the ±1 % period
    (low_pct <= 55.0).then(|| zph02_ugm3(low_pct))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve() {
        assert_eq!(zph02_ugm3(0.0), 5.0);
        assert_eq!(zph02_ugm3(0.5), 5.0);
        assert_eq!(zph02_ugm3(10.4), 100.0);
        assert!((zph02_ugm3(3.4) - 40.0).abs() < 0.01);
        assert_eq!(zph02_ugm3(60.0), 410.0);
        assert!(ZPH02.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
    }

    #[test]
    fn reading_needs_one_pulse_a_second() {
        // Measured on a real sensor in clean air: 4.9 ms low every second
        assert_eq!(zph02_reading(49_000, 10, 10_000), Some(5.0));
        assert_eq!(zph02_reading(1_040_000, 10, 10_000), Some(100.0));
        assert_eq!(zph02_reading(0, 0, 10_000), None);
        assert_eq!(zph02_reading(15_000, 3, 10_000), None);
        assert_eq!(zph02_reading(400_000, 500, 10_000), None);
        assert_eq!(zph02_reading(9_000_000, 10, 10_000), None);
    }
}
