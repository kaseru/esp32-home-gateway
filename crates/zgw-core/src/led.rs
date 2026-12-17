//! Status LED: which colour the board's RGB LED shows at a given moment. The firmware sends the colour to the LED.
//!
//! - Every start (power plugged in or restart): 3 green blinks, so you can see the board has power and the firmware runs.
//! - Then, depending on the mode chosen on the web: dark (default), status colours, or fully off (no boot blinks either).
//! - "Find the board" on the web blinks white quickly for a few seconds, whatever the mode.
//! - Optional traffic blink (off by default, its own switch on the web): a short flash each time the gateway receives
//!   or sends a Zigbee packet, in a colour chosen for each direction. Works in every mode, after the boot blinks.

pub type Rgb = (u8, u8, u8);

pub const BLACK: Rgb = (0, 0, 0);
const GREEN: Rgb = (0, 255, 0);
const AMBER: Rgb = (255, 110, 0);
const RED: Rgb = (255, 0, 0);
const BLUE: Rgb = (0, 60, 255);
const WHITE: Rgb = (255, 255, 255);

/// Boot blinks: 3 × (250 ms on, 250 ms off).
const BOOT_BLINKS: u64 = 3;
const BOOT_PERIOD_MS: u64 = 500;
pub const BOOT_MS: u64 = BOOT_BLINKS * BOOT_PERIOD_MS;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Never lights up, not even at boot
    Off = 0,
    /// Blinks green at boot, then stays off (default)
    Boot = 1,
    /// Blinks green at boot, then shows the gateway status
    Status = 2,
}

impl Mode {
    pub const DEFAULT: Mode = Mode::Boot;

    pub fn from_u8(v: u8) -> Option<Self> {
        [Mode::Off, Mode::Boot, Mode::Status].into_iter().find(|m| *m as u8 == v)
    }
    pub fn parse(s: &str) -> Option<Self> {
        [Mode::Off, Mode::Boot, Mode::Status].into_iter().find(|m| m.as_str() == s)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Boot => "boot",
            Mode::Status => "status",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Low = 0,
    Medium = 1,
    High = 2,
}

impl Level {
    pub const DEFAULT: Level = Level::Medium;

    pub fn from_u8(v: u8) -> Option<Self> {
        [Level::Low, Level::Medium, Level::High].into_iter().find(|l| *l as u8 == v)
    }
    pub fn parse(s: &str) -> Option<Self> {
        [Level::Low, Level::Medium, Level::High].into_iter().find(|l| l.as_str() == s)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Low => "low",
            Level::Medium => "medium",
            Level::High => "high",
        }
    }
    /// Share of full brightness, in percent. A WS2812 at full power is glaring, so the default is well below it.
    pub fn pct(self) -> u16 {
        match self {
            Level::Low => 5,
            Level::Medium => 25,
            Level::High => 100,
        }
    }
}

/// Traffic blink: one flash lasts this long...
pub const FLASH_MS: u64 = 80;
/// ...and a new one starts at most this often, so busy traffic still shows as separate blinks instead of a steady light.
pub const FLASH_GAP_MS: u64 = 200;

pub const DEFAULT_RX: Rgb = (0, 200, 255); // cyan
pub const DEFAULT_TX: Rgb = (180, 0, 255); // purple

/// Everything chosen on the web.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub mode: Mode,
    pub level: Level,
    /// Flash on each Zigbee packet
    pub activity: bool,
    /// Flash colour for a received packet
    pub rx: Rgb,
    /// Flash colour for a sent packet
    pub tx: Rgb,
}

impl Settings {
    pub const DEFAULT: Settings =
        Settings { mode: Mode::DEFAULT, level: Level::DEFAULT, activity: false, rx: DEFAULT_RX, tx: DEFAULT_TX };
}

/// Colour as `#rrggbb`.
pub fn to_hex((r, g, b): Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Parse `#rrggbb` (the `#` is optional).
pub fn parse_hex(s: &str) -> Option<Rgb> {
    let h = s.strip_prefix('#').unwrap_or(s);
    if h.len() != 6 || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some((byte(0)?, byte(2)?, byte(4)?))
}

/// Packed as 0x00RRGGBB, for storage.
pub fn to_u32((r, g, b): Rgb) -> u32 {
    (r as u32) << 16 | (g as u32) << 8 | b as u32
}

pub fn from_u32(v: u32) -> Rgb {
    ((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Last traffic flash: when it started and which way the packet went.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Flash {
    pub ms: u64,
    /// true = received, false = sent
    pub rx: bool,
}

/// Whether a packet at `now_ms` starts a new flash, given the last one. Packets closer than `FLASH_GAP_MS` are folded in.
pub fn starts_flash(last: Option<Flash>, now_ms: u64) -> bool {
    last.is_none_or(|f| now_ms.saturating_sub(f.ms) >= FLASH_GAP_MS)
}

/// What the gateway is doing right now.
#[derive(Clone, Copy, Default, Debug)]
pub struct Inputs {
    /// Milliseconds since the LED started (≈ since power-on)
    pub ms: u64,
    /// "Find the board" requested from the web
    pub identify: bool,
    /// Setup WiFi `ZGW-xxxx` is being broadcast
    pub setup_ap: bool,
    /// Connected to the home WiFi
    pub wifi_ok: bool,
    /// Pairing is open
    pub permit: bool,
    /// Last traffic flash (same clock as `ms`)
    pub flash: Option<Flash>,
}

/// `on_ms` on, then off for the rest of `period_ms`.
fn blink(ms: u64, on_ms: u64, period_ms: u64, c: Rgb) -> Rgb {
    if ms % period_ms < on_ms {
        c
    } else {
        BLACK
    }
}

fn scale((r, g, b): Rgb, pct: u16) -> Rgb {
    let s = |c: u8| if c == 0 { 0 } else { ((c as u16 * pct / 100) as u8).max(1) };
    (s(r), s(g), s(b))
}

/// Colour to show now (already dimmed to the chosen brightness).
pub fn color(s: &Settings, i: &Inputs) -> Rgb {
    let (mode, level) = (s.mode, s.level);
    if i.identify {
        // Always at least medium brightness, so the board can be spotted
        return scale(blink(i.ms, 120, 240, WHITE), level.pct().max(Level::Medium.pct()));
    }
    let base = match mode {
        Mode::Off => BLACK,
        _ if i.ms < BOOT_MS => blink(i.ms, BOOT_PERIOD_MS / 2, BOOT_PERIOD_MS, GREEN),
        Mode::Boot => BLACK,
        Mode::Status if i.setup_ap => blink(i.ms, 1000, 2000, AMBER),
        Mode::Status if !i.wifi_ok => blink(i.ms, 500, 2000, RED),
        Mode::Status if i.permit => blink(i.ms, 500, 1000, BLUE),
        Mode::Status => GREEN,
    };
    let c = match i.flash {
        Some(f) if s.activity && i.ms >= BOOT_MS && i.ms.saturating_sub(f.ms) < FLASH_MS => {
            let fc = if f.rx { s.rx } else { s.tx };
            // Same colour as the light already shows: dip to dark instead, so the flash is still visible
            if fc == base { BLACK } else { fc }
        }
        _ => base,
    };
    scale(c, level.pct())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: u64) -> Inputs {
        Inputs { ms, wifi_ok: true, ..Default::default() }
    }

    fn color(mode: Mode, level: Level, i: &Inputs) -> Rgb {
        super::color(&Settings { mode, level, ..Settings::DEFAULT }, i)
    }

    fn act(mode: Mode) -> Settings {
        Settings { mode, level: Level::High, activity: true, ..Settings::DEFAULT }
    }

    #[test]
    fn traffic_flash_uses_direction_colour_and_ends() {
        let s = act(Mode::Boot);
        let rx = Inputs { flash: Some(Flash { ms: 5000, rx: true }), ..at(5000) };
        let tx = Inputs { flash: Some(Flash { ms: 5000, rx: false }), ..at(5040) };
        assert_eq!(super::color(&s, &rx), DEFAULT_RX);
        assert_eq!(super::color(&s, &tx), DEFAULT_TX);
        assert_eq!(super::color(&s, &Inputs { flash: rx.flash, ..at(5000 + FLASH_MS) }), BLACK);
        // Switched off: no flash
        assert_eq!(super::color(&Settings { activity: false, ..s }, &rx), BLACK);
        // Works even in off mode, but not during the boot blinks
        assert_eq!(super::color(&act(Mode::Off), &rx), DEFAULT_RX);
        let early = Inputs { flash: Some(Flash { ms: 100, rx: true }), ..at(100) };
        assert_eq!(super::color(&s, &early), GREEN);
    }

    #[test]
    fn traffic_flash_in_the_status_colour_dips_to_dark() {
        let s = Settings { rx: GREEN, ..act(Mode::Status) };
        let i = Inputs { flash: Some(Flash { ms: 4000, rx: true }), ..at(4000) };
        assert_eq!(super::color(&s, &i), BLACK);
        assert_eq!(super::color(&s, &at(4000)), GREEN);
    }

    #[test]
    fn busy_traffic_is_folded_into_separate_flashes() {
        assert!(starts_flash(None, 0));
        let f = Some(Flash { ms: 1000, rx: true });
        assert!(!starts_flash(f, 1000 + FLASH_GAP_MS - 1));
        assert!(starts_flash(f, 1000 + FLASH_GAP_MS));
    }

    #[test]
    fn hex_colours() {
        assert_eq!(parse_hex("#00c8ff"), Some((0, 200, 255)));
        assert_eq!(parse_hex("FF0000"), Some((255, 0, 0)));
        assert_eq!(parse_hex("#fff"), None);
        assert_eq!(parse_hex("#gg0000"), None);
        assert_eq!(to_hex((0, 200, 255)), "#00c8ff");
        assert_eq!(from_u32(to_u32(DEFAULT_TX)), DEFAULT_TX);
    }

    #[test]
    fn boot_blinks_three_times_then_default_mode_goes_dark() {
        let on: Vec<bool> = (0..BOOT_MS + 1000).step_by(50).map(|ms| color(Mode::Boot, Level::High, &at(ms)) != BLACK).collect();
        let rises = on.windows(2).filter(|w| !w[0] && w[1]).count() + on[0] as usize;
        assert_eq!(rises, 3);
        assert_eq!(color(Mode::Boot, Level::High, &at(0)), GREEN);
        assert_eq!(color(Mode::Boot, Level::High, &at(BOOT_MS + 10)), BLACK);
        assert_eq!(color(Mode::Boot, Level::High, &at(60_000)), BLACK);
    }

    #[test]
    fn off_mode_never_lights_except_identify() {
        for ms in (0..BOOT_MS + 1000).step_by(50) {
            assert_eq!(color(Mode::Off, Level::High, &at(ms)), BLACK);
        }
        let i = Inputs { identify: true, ..at(4800) };
        assert_ne!(color(Mode::Off, Level::Low, &i), BLACK);
    }

    #[test]
    fn status_mode_priorities() {
        let ms = 4000; // past the boot blinks, at the start of every blink period: every blinking colour is on
        assert_eq!(color(Mode::Status, Level::High, &at(ms)), GREEN);
        assert_eq!(color(Mode::Status, Level::High, &Inputs { permit: true, ..at(ms) }), BLUE);
        assert_eq!(color(Mode::Status, Level::High, &Inputs { wifi_ok: false, permit: true, ..at(ms) }), RED);
        assert_eq!(color(Mode::Status, Level::High, &Inputs { setup_ap: true, wifi_ok: false, ..at(ms) }), AMBER);
        // The boot blinks come first in status mode too
        assert_eq!(color(Mode::Status, Level::High, &Inputs { setup_ap: true, ..at(0) }), GREEN);
    }

    #[test]
    fn brightness_scales_but_never_rounds_a_lit_channel_to_zero() {
        assert_eq!(color(Mode::Status, Level::Medium, &at(4000)), (0, 63, 0));
        assert_eq!(scale((255, 2, 0), Level::Low.pct()), (12, 1, 0));
    }

    #[test]
    fn names_round_trip() {
        for m in [Mode::Off, Mode::Boot, Mode::Status] {
            assert_eq!(Mode::parse(m.as_str()), Some(m));
            assert_eq!(Mode::from_u8(m as u8), Some(m));
        }
        for l in [Level::Low, Level::Medium, Level::High] {
            assert_eq!(Level::parse(l.as_str()), Some(l));
            assert_eq!(Level::from_u8(l as u8), Some(l));
        }
        assert_eq!(Mode::from_u8(9), None);
        assert_eq!(Level::parse("max"), None);
    }
}
