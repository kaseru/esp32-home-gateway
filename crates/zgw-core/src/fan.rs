//! Fan of a home-made air purifier (12 V fans with a PWM speed wire): which speed it runs at. In auto mode the speed
//! follows the PM2.5 reading of the dust sensor on the same board.

use crate::wdev::SwitchCmd;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FanMode {
    Off,
    Low,
    Medium,
    High,
    Auto,
}

impl FanMode {
    const ALL: [Self; 5] = [Self::Off, Self::Low, Self::Medium, Self::High, Self::Auto];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Auto => "auto",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.as_str() == s)
    }

    /// Number kept in flash
    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(c: u8) -> Option<Self> {
        Self::ALL.get(c as usize).copied()
    }
}

/// Speeds of low, medium and high, in %. Most PC fans do not turn reliably under about 30 %.
const SPEED: [u8; 3] = [35, 60, 100];
/// PM2.5 (µg/m³) above which auto runs medium and high: the "Good" and "Poor" steps of the gateway web
const UP: [f32; 2] = [25.0, 80.0];
/// It slows down again only under this share of the step, so that it does not hunt around it
const DOWN: f32 = 0.8;
/// Full speed this long when starting: a dusty fan may not start at low speed
const KICK_MS: u64 = 1500;

pub struct FanCtl {
    pub mode: FanMode,
    /// Mode that "on" goes back to
    last: FanMode,
    /// Auto: index in SPEED
    step: usize,
    kick_until: u64,
}

impl FanCtl {
    pub fn new(mode: FanMode, now: u64) -> Self {
        let last = if mode == FanMode::Off { FanMode::Medium } else { mode };
        Self { mode, last, step: 0, kick_until: now + KICK_MS }
    }

    pub fn command(&mut self, cmd: SwitchCmd, now: u64) {
        let was = self.mode;
        self.mode = match cmd {
            SwitchCmd::Fan(m) => m,
            _ if cmd.apply(was != FanMode::Off) => if was == FanMode::Off { self.last } else { was },
            _ => FanMode::Off,
        };
        if self.mode != FanMode::Off {
            self.last = self.mode;
            if was == FanMode::Off {
                self.kick_until = now + KICK_MS;
            }
        }
    }

    /// New dust reading. Without one (no sensor, or it stopped answering) auto runs low.
    pub fn dust(&mut self, pm25: Option<f32>) {
        let Some(v) = pm25 else {
            self.step = 0;
            return;
        };
        while self.step < UP.len() && v > UP[self.step] {
            self.step += 1;
        }
        while self.step > 0 && v < UP[self.step - 1] * DOWN {
            self.step -= 1;
        }
    }

    /// Chosen speed in %, 0 = off
    pub fn speed(&self) -> u8 {
        match self.mode {
            FanMode::Off => 0,
            FanMode::Low => SPEED[0],
            FanMode::Medium => SPEED[1],
            FanMode::High => SPEED[2],
            FanMode::Auto => SPEED[self.step],
        }
    }

    /// What to send to the fan right now, in %
    pub fn output(&self, now: u64) -> u8 {
        match self.speed() {
            0 => 0,
            _ if now < self.kick_until => 100,
            s => s,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use FanMode::*;

    #[test]
    fn buttons() {
        let mut f = FanCtl::new(Off, 0);
        assert_eq!((f.speed(), f.output(0)), (0, 0));
        f.command(SwitchCmd::On, 10_000);
        assert_eq!((f.mode, f.speed()), (Medium, 60));
        f.command(SwitchCmd::Fan(Low), 20_000);
        assert_eq!(f.speed(), 35);
        f.command(SwitchCmd::On, 21_000);
        assert_eq!(f.mode, Low, "on does not change a running fan");
        f.command(SwitchCmd::Toggle, 22_000);
        assert_eq!((f.mode, f.output(22_000)), (Off, 0));
        f.command(SwitchCmd::Toggle, 23_000);
        assert_eq!(f.mode, Low, "back to the last speed");
        f.command(SwitchCmd::Fan(Off), 24_000);
        assert_eq!(f.mode, Off);
    }

    #[test]
    fn starts_at_full_speed() {
        let mut f = FanCtl::new(Off, 0);
        f.command(SwitchCmd::Fan(Low), 5_000);
        assert_eq!((f.output(5_000), f.output(6_499), f.output(6_500)), (100, 100, 35));
        f.command(SwitchCmd::Fan(Medium), 9_000);
        assert_eq!(f.output(9_000), 60, "already turning");
        // After a power cut
        assert_eq!(FanCtl::new(Low, 100).output(200), 100);
    }

    #[test]
    fn auto_follows_the_dust() {
        let mut f = FanCtl::new(Auto, 0);
        let mut at = |v| {
            f.dust(v);
            f.speed()
        };
        assert_eq!(at(Some(10.0)), 35);
        assert_eq!(at(Some(26.0)), 60);
        assert_eq!(at(Some(22.0)), 60, "not right under the step");
        assert_eq!(at(Some(19.0)), 35);
        assert_eq!(at(Some(200.0)), 100, "straight to high");
        assert_eq!(at(Some(70.0)), 100);
        assert_eq!(at(Some(63.0)), 60);
        assert_eq!(at(Some(200.0)), 100);
        assert_eq!(at(Some(5.0)), 35);
        assert_eq!(at(None), 35);
    }

    #[test]
    fn names_and_codes() {
        for m in FanMode::ALL {
            assert_eq!((FanMode::parse(m.as_str()), FanMode::from_code(m.code())), (Some(m), Some(m)));
        }
        assert_eq!((FanMode::parse("turbo"), FanMode::from_code(5)), (None, None));
    }
}
