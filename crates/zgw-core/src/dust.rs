//! Fine dust sensors: the messages of a Plantower PMS7003 (`Pms`), and the Winsen ZPH02 in PWM mode (MOD pin left open): once a second the output goes low, for longer the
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

/// Length of a PMS7003 message
const PMS_LEN: usize = 32;

/// Finds the PMS7003 messages in its serial output (9600 baud): "BM", length 28, 13 values, checksum, all big endian.
#[derive(Default)]
pub struct Pms([u8; PMS_LEN]);

impl Pms {
    /// Take the next byte; PM1.0, PM2.5 and PM10 in µg/m³ (the "atmospheric environment" values) when it completes a
    /// valid message.
    pub fn feed(&mut self, b: u8) -> Option<[u16; 3]> {
        // Always the last 32 bytes, so a lost or extra byte costs one message only
        self.0.rotate_left(1);
        self.0[PMS_LEN - 1] = b;
        let word = |i: usize| u16::from_be_bytes([self.0[i], self.0[i + 1]]);
        if !self.0.starts_with(&[0x42, 0x4d, 0, 28]) {
            return None;
        }
        let sum: u16 = self.0[..PMS_LEN - 2].iter().map(|&x| x as u16).sum();
        (sum == word(PMS_LEN - 2)).then(|| [word(10), word(12), word(14)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pms_msg(pm25: u16) -> Vec<u8> {
        let mut m = vec![0x42, 0x4d, 0, 28];
        for v in [140, 208, 245, 95, pm25, 164, 26238, 7000, 1500, 90, 20, 5, 0x9700] {
            m.extend(u16::to_be_bytes(v));
        }
        let sum: u16 = m.iter().map(|&x| x as u16).sum();
        m.extend(sum.to_be_bytes());
        m
    }

    #[test]
    fn pms_messages() {
        let run = |bytes: &[u8]| {
            let mut p = Pms::default();
            bytes.iter().filter_map(|&b| p.feed(b)).collect::<Vec<_>>()
        };
        let (a, b) = (pms_msg(139), pms_msg(300));
        assert_eq!(a.len(), PMS_LEN);
        assert_eq!(run(&[&a[..], &b].concat()), [[95, 139, 164], [95, 300, 164]]);
        // Starts in the middle of a message; a byte is lost; a byte is wrong
        assert_eq!(run(&[&a[9..], &b].concat()), [[95, 300, 164]]);
        assert_eq!(run(&[&a[..7], &a[8..], &b].concat()), [[95, 300, 164]]);
        let mut bad = a.clone();
        bad[13] ^= 1;
        assert_eq!(run(&[&bad[..], &b].concat()), [[95, 300, 164]]);
        assert_eq!(run(&[0; 100]), [[0u16; 3]; 0]);
    }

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
