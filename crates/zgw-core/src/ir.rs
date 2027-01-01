//! Infrared remote of Daikin air purifiers: one code per button, as sent by the remote ARC458A7 of the MC70L. Older
//! models (remote ARC457A2) are expected to be close relatives, which is not confirmed.
//!
//! Codes from github.com/maraswrona/Daikin-MC70L-IR-Remote, same as the recordings in
//! github.com/GregKolod/Daikin-MC70L-IR-Codes-ESPHOME. Bytes go out lowest bit first, the last one is the sum of the
//! others. The remote sends a fixed frame, a pause, then the frame with the button.

pub const CARRIER_HZ: u32 = 38_000;
const LEAD: (u16, u16) = (3500, 1715);
const MARK: u16 = 450;
const ZERO: u16 = 425;
const ONE: u16 = 1285;
const PAUSE: u16 = 29_800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrKey {
    /// Turns on and off: the purifier does not say which
    Power,
    Auto,
    /// Next fan speed
    Fan,
    Turbo,
    Pollen,
    Sleep,
    Timer,
    Brightness,
    Lock,
}

impl IrKey {
    pub const ALL: [Self; 9] =
        [Self::Power, Self::Auto, Self::Fan, Self::Turbo, Self::Pollen, Self::Sleep, Self::Timer, Self::Brightness, Self::Lock];

    /// Name of the command in messages
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Power => "ir-power",
            Self::Auto => "ir-auto",
            Self::Fan => "ir-fan",
            Self::Turbo => "ir-turbo",
            Self::Pollen => "ir-pollen",
            Self::Sleep => "ir-sleep",
            Self::Timer => "ir-timer",
            Self::Brightness => "ir-brightness",
            Self::Lock => "ir-lock",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }

    fn code(self) -> u8 {
        match self {
            Self::Power => 0x01,
            Self::Auto => 0x02,
            Self::Timer => 0x03,
            Self::Turbo => 0x08,
            Self::Pollen => 0x09,
            Self::Fan => 0x10,
            Self::Lock => 0x14,
            Self::Sleep => 0x17,
            Self::Brightness => 0x38,
        }
    }

    pub fn frames(self) -> [[u8; 8]; 2] {
        [[0xf0, 0, 0, 0], [0, 0x8f, self.code(), 0]].map(|b| {
            let mut f = [0x11, 0xda, 0x97, b[0], b[1], b[2], b[3], 0];
            f[7] = f.iter().fold(0, |a: u8, x| a.wrapping_add(*x));
            f
        })
    }

    /// The whole signal: (light on, light off) in µs
    pub fn pulses(self) -> Vec<(u16, u16)> {
        let mut out = Vec::with_capacity(132);
        for f in self.frames() {
            out.push(LEAD);
            out.extend(f.iter().flat_map(|b| (0..8).map(move |i| (MARK, if b >> i & 1 == 1 { ONE } else { ZERO }))));
            out.push((MARK, PAUSE));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_match_the_recordings() {
        let cmd = |k: IrKey| k.frames()[1];
        assert_eq!(IrKey::Power.frames()[0], [0x11, 0xda, 0x97, 0xf0, 0, 0, 0, 0x72]);
        assert_eq!(cmd(IrKey::Power), [0x11, 0xda, 0x97, 0, 0x8f, 0x01, 0, 0x12]);
        for (k, c, sum) in [
            (IrKey::Auto, 0x02, 0x13),
            (IrKey::Timer, 0x03, 0x14),
            (IrKey::Turbo, 0x08, 0x19),
            (IrKey::Pollen, 0x09, 0x1a),
            (IrKey::Fan, 0x10, 0x21),
            (IrKey::Lock, 0x14, 0x25),
            (IrKey::Sleep, 0x17, 0x28),
            (IrKey::Brightness, 0x38, 0x49),
        ] {
            assert_eq!((cmd(k)[5], cmd(k)[7]), (c, sum), "{k:?}");
        }
    }

    #[test]
    fn pulses() {
        let p = IrKey::Power.pulses();
        assert_eq!(p.len(), 2 * 66);
        // 0x11, lowest bit first: 1000 1000
        let bits: Vec<bool> = p[1..9].iter().map(|x| x.1 == ONE).collect();
        assert_eq!(bits, [true, false, false, false, true, false, false, false]);
        assert!(p.iter().all(|x| x.0 < 0x8000 && x.1 < 0x8000), "fits the 15 bits of the hardware");
    }

    #[test]
    fn names() {
        for k in IrKey::ALL {
            assert_eq!(IrKey::parse(k.as_str()), Some(k));
        }
    }
}
