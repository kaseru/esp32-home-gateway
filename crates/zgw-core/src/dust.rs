//! Fine dust sensors: the messages of a Plantower PMS7003 (`Pms`), and the Winsen ZPH02 in PWM mode (MOD pin left open): once a second the output goes low, for longer the
//! more dust there is. Turns that low time into µg/m³ of PM2.5.

use crate::wdev::Measure;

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

/// Commands to the PMS7003: fan and laser off / on
pub const PMS_SLEEP: [u8; 7] = [0x42, 0x4d, 0xe4, 0, 0, 0x01, 0x73];
pub const PMS_WAKE: [u8; 7] = [0x42, 0x4d, 0xe4, 0, 1, 0x01, 0x74];

/// The fan needs 30 s after a start for stable values
const WARMUP_MS: u64 = 30_000;
/// One reading every 5 minutes: warm up, measure, rest
const MEASURE_MS: u64 = 30_000;
const REST_MS: u64 = 240_000;
/// Averaging window, and a shorter one while someone watches
const WINDOW_MS: u64 = 10_000;
const LIVE_WINDOW_MS: u64 = 3_000;
/// Live measuring ends by itself
const LIVE_MS: u64 = 180_000;
/// Messages this long after the sleep command mean that the sensor did not get it
const GRACE_MS: u64 = 5_000;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    /// Until this time
    Warmup(u64),
    /// Until this time, then rest
    Measure(u64),
    /// Since this time; messages heard although it should be silent
    Rest(u64, u32),
}

/// Runs a PMS7003: averages its messages, lets it rest between readings when its RX is wired, measures live on request.
pub struct PmsCtl {
    msgs: Pms,
    /// We can send to the sensor
    tx: bool,
    phase: Phase,
    live_until: Option<u64>,
    /// Current averaging window
    since: u64,
    sum: [u32; 3],
    count: u32,
    /// The sensor ignores the sleep command (wire missing): it then just measures all the time
    pub deaf: bool,
    /// PM1.0, PM2.5 and PM10 in whole µg/m³, kept while it rests; None = no valid message comes
    pub value: Option<[f32; 3]>,
    /// Command to send now
    pub send: Option<&'static [u8]>,
}

impl PmsCtl {
    pub fn new(now: u64, tx: bool) -> Self {
        Self {
            msgs: Pms::default(),
            tx,
            phase: Phase::Warmup(now + WARMUP_MS),
            live_until: None,
            since: now,
            sum: [0; 3],
            count: 0,
            deaf: false,
            value: None,
            // It may still sleep from before a restart of the board
            send: tx.then_some(&PMS_WAKE),
        }
    }

    /// None: it cannot be controlled, it measures all the time
    pub fn mode(&self) -> Option<Measure> {
        if !self.tx || self.deaf {
            return None;
        }
        Some(match (self.live_until, self.phase) {
            (None, _) => Measure::Idle,
            (_, Phase::Measure(_)) => Measure::Live,
            _ => Measure::Warmup,
        })
    }

    /// Start or stop live measuring.
    pub fn live(&mut self, now: u64, on: bool) {
        self.live_until = on.then_some(now + LIVE_MS);
        match self.phase {
            Phase::Rest(..) if on => self.wake(now),
            Phase::Measure(_) if !on => self.phase = Phase::Measure(now),
            _ => {}
        }
    }

    fn wake(&mut self, now: u64) {
        self.send = Some(&PMS_WAKE);
        self.phase = Phase::Warmup(now + WARMUP_MS);
    }

    fn window(&mut self, now: u64) {
        (self.since, self.sum, self.count) = (now, [0; 3], 0);
    }

    /// Take the bytes received since the last call; true when the reading or the mode changed.
    pub fn poll(&mut self, now: u64, bytes: &[u8]) -> bool {
        let before = (self.value, self.mode());
        for &b in bytes {
            let Some(v) = self.msgs.feed(b) else { continue };
            match &mut self.phase {
                Phase::Measure(_) => {
                    self.count += 1;
                    for (s, v) in self.sum.iter_mut().zip(v) {
                        *s += v as u32;
                    }
                }
                Phase::Rest(since, heard) if now >= *since + GRACE_MS => *heard += 1,
                _ => {}
            }
        }
        if self.live_until.is_some_and(|t| now >= t) {
            self.live(now, false);
        }
        match self.phase {
            Phase::Warmup(until) if now >= until => {
                self.window(now);
                self.phase = Phase::Measure(now + MEASURE_MS);
            }
            Phase::Rest(_, heard) if heard >= 3 => {
                self.deaf = true;
                self.window(now);
                self.phase = Phase::Measure(now + REST_MS); // then try again: the wire may be there by then
            }
            Phase::Rest(since, _) if now >= since + REST_MS => {
                self.deaf = false;
                self.wake(now);
            }
            Phase::Rest(since, 0) if now >= since + 2 * GRACE_MS => self.deaf = false,
            Phase::Measure(until) => {
                let len = if self.live_until.is_some() { LIVE_WINDOW_MS } else { WINDOW_MS };
                if now >= self.since + len {
                    let n = self.count as f32;
                    self.value = (self.count > 0).then(|| self.sum.map(|s| (s as f32 / n).round()));
                    self.window(now);
                    if self.tx && self.value.is_none() {
                        self.send = Some(&PMS_WAKE); // the last one may have been lost
                    } else if self.tx && self.live_until.is_none() && now >= until {
                        self.send = Some(&PMS_SLEEP);
                        self.phase = Phase::Rest(now, 0);
                    }
                }
            }
            _ => {}
        }
        (self.value, self.mode()) != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sensor that sends once a second while awake; `wired`: it gets our commands
    struct Sim {
        c: PmsCtl,
        now: u64,
        awake: bool,
        wired: bool,
        awake_s: u64,
    }

    impl Sim {
        fn new(tx: bool, wired: bool) -> Self {
            Self { c: PmsCtl::new(0, tx), now: 0, awake: true, wired, awake_s: 0 }
        }

        fn run(&mut self, secs: u64) {
            for _ in 0..secs {
                self.now += 1000;
                self.awake_s += self.awake as u64;
                let m = if self.awake { pms_msg((self.now / 1000) as u16) } else { vec![] };
                self.c.poll(self.now, &m);
                if let Some(s) = self.c.send.take().filter(|_| self.wired) {
                    self.awake = s == PMS_WAKE;
                }
            }
        }
    }

    #[test]
    fn pms_rests_between_readings() {
        let mut s = Sim::new(true, true);
        s.run(29);
        assert_eq!((s.c.value, s.c.mode()), (None, Some(Measure::Idle)));
        s.run(33);
        assert!(!s.awake && s.c.value.is_some());
        let first = s.c.value;
        s.run(200);
        assert_eq!((s.awake, s.c.value), (false, first)); // the reading stays
        s.run(3600);
        assert!(s.c.value != first);
        assert!((s.awake_s as f32 / (s.now / 1000) as f32) < 0.25, "{} of {}", s.awake_s, s.now / 1000);
    }

    #[test]
    fn pms_live() {
        let mut s = Sim::new(true, true);
        s.run(100);
        assert!(!s.awake);
        s.c.live(s.now, true);
        assert_eq!(s.c.mode(), Some(Measure::Warmup));
        s.run(35);
        assert_eq!(s.c.mode(), Some(Measure::Live));
        let v = s.c.value;
        s.run(4);
        assert!(s.c.value != v); // a new value every 3 s
        s.run(180);
        assert!(!s.awake && s.c.mode() == Some(Measure::Idle));
        // Stopped by hand
        s.c.live(s.now, true);
        s.run(40);
        assert!(s.awake);
        s.c.live(s.now, false);
        s.run(12);
        assert!(!s.awake);
    }

    #[test]
    fn pms_without_the_wire_measures_all_the_time() {
        for tx in [false, true] {
            let mut s = Sim::new(tx, false);
            s.run(90);
            assert_eq!((s.c.mode(), s.c.deaf), (None, tx));
            for _ in 0..40 {
                let v = s.c.value;
                s.run(25);
                assert!(s.c.value.is_some() && s.c.value != v);
            }
            // Wire fitted later
            s.wired = true;
            s.run(300);
            assert_eq!(s.c.mode(), tx.then_some(Measure::Idle));
        }
    }

    #[test]
    fn pms_unplugged() {
        let mut s = Sim::new(true, true);
        s.run(45);
        (s.awake, s.wired) = (false, false);
        s.run(600);
        assert_eq!(s.c.value, None);
    }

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
