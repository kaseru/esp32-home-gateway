//! Pin setup of a Wi-Fi device board (device-fw), written as text on the board's setup page so one firmware fits every
//! board: which GPIO drives each relay, which one reads each input. One line per endpoint, endpoints numbered from 1
//! in line order unless `ep=` says otherwise:
//!
//! ```text
//! switch 8 low btn=9      relay on GPIO 8, on when the pin is low; push button on GPIO 9 toggles it
//! switch 10 ep=3          relay kept as endpoint 3 after the line before it was removed
//! contact 4               door contact on GPIO 4 (reed switch to GND: open door = pin high = active)
//! water 5 low             water probe module on GPIO 5, wet = pin low
//! dust 3                  Winsen ZPH02 fine dust sensor in PWM mode, its PM2.5 output on GPIO 3
//! dust 5 uart             Plantower PMS7003 fine dust sensor, its TX pin on GPIO 5 (one per board)
//! dust 5 uart tx=6        the same with its RX pin on GPIO 6: it rests between readings, which makes it last longer
//! climate 4               DHT11 temperature / humidity sensor, data on GPIO 4
//! gas 1 analog            MQ-2 module, analog output on GPIO 1 through a 10k/10k divider
//! fan 10 power=7          12 V fans, PWM speed wire on GPIO 10, MOSFET that feeds them on GPIO 7 (one per board)
//! ir 0                    infrared LED module on GPIO 0: remote control of a Daikin air purifier (one per board)
//! auto off                do not look for sensors on the free auto pins (ESP32-C3, see `auto_eps`)
//! name 4 Front door       name of whatever is on GPIO 4, also of a sensor found by itself (optional)
//! model Garden gate       model name shown on the gateway (optional)
//! gateway 192.168.1.57    gateway address, when broadcast does not reach it (optional)
//! ```
//!
//! Inputs use the internal pull-up. Buttons connect the pin to GND. Lines starting with `#` are comments.

use crate::ias;
use crate::wdev::{EpInfo, EpKind, EP_NAME_MAX, MAX_EPS};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Io {
    /// Relay output; `on_low`: the relay is on when the pin is low; `button`: push button that toggles it
    Relay { pin: u8, on_low: bool, button: Option<u8> },
    /// Digital input; `active_low`: active when the pin reads low
    Input { pin: u8, active_low: bool },
    /// Winsen ZPH02 PWM output
    Dust { pin: u8 },
    /// Plantower PMS7003 serial output; `tx`: GPIO wired to its RX, to put it to sleep
    Pms { pin: u8, tx: Option<u8> },
    /// Fans: PWM speed wire, and the MOSFET that switches their power (on when high)
    Fan { pin: u8, power: Option<u8> },
    /// Infrared LED module
    Ir { pin: u8 },
    /// DHT11
    Dht { pin: u8 },
    /// MQ-2 analog output, halved by a divider
    Gas { pin: u8 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpCfg {
    pub ep: u8,
    pub kind: EpKind,
    pub io: Io,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cfg {
    pub eps: Vec<EpCfg>,
    pub model: Option<String>,
    pub gateway: Option<[u8; 4]>,
    /// "auto off": only the endpoints written in the setup
    pub no_auto: bool,
    /// Names by GPIO
    pub names: Vec<(u8, String)>,
}

impl Cfg {
    pub fn ep_infos(&self) -> Vec<EpInfo> {
        self.eps.iter().map(|e| EpInfo { ep: e.ep, kind: e.kind, name: self.name(e.io.pin()) }).collect()
    }

    /// Name of what is on a GPIO, "" when it has none
    pub fn name(&self, pin: u8) -> String {
        self.names.iter().find(|(p, _)| *p == pin).map(|(_, n)| n.clone()).unwrap_or_default()
    }

    /// Every GPIO used, for the duplicate check
    fn pins(&self) -> Vec<u8> {
        let mut v = Vec::new();
        for e in &self.eps {
            match e.io {
                Io::Relay { pin, button, .. } => {
                    v.push(pin);
                    v.extend(button);
                }
                Io::Pms { pin, tx } => {
                    v.push(pin);
                    v.extend(tx);
                }
                Io::Fan { pin, power } => {
                    v.push(pin);
                    v.extend(power);
                }
                Io::Input { pin, .. } | Io::Dust { pin } | Io::Ir { pin } | Io::Dht { pin } | Io::Gas { pin } => v.push(pin),
            }
        }
        v
    }

    /// Sensors the board looks for by itself, on the pins the setup leaves free. They become endpoints once found, with
    /// fixed numbers, so editing the setup never renumbers them.
    pub fn auto_eps(&self) -> Vec<EpCfg> {
        if self.no_auto {
            return Vec::new();
        }
        let used = self.pins();
        AUTO.iter()
            .filter(|(_, _, io)| !used.contains(&io.pin()))
            .take(MAX_EPS.saturating_sub(self.eps.len()))
            .map(|(ep, kind, io)| EpCfg { ep: *ep, kind: *kind, io: io.clone() })
            .collect()
    }
}

/// Auto pins of the ESP32-C3 boards
const AUTO: [(u8, EpKind, Io); 3] = [
    (11, EpKind::Climate, Io::Dht { pin: 4 }),
    (12, EpKind::Alarm(ias::Kind::Motion), Io::Input { pin: 3, active_low: false }),
    (13, EpKind::Alarm(ias::Kind::Gas), Io::Gas { pin: 1 }),
];

impl Io {
    /// Main GPIO
    pub fn pin(&self) -> u8 {
        match *self {
            Io::Relay { pin, .. } | Io::Input { pin, .. } | Io::Dust { pin } | Io::Pms { pin, .. } | Io::Fan { pin, .. } | Io::Ir { pin } | Io::Dht { pin } | Io::Gas { pin } => pin,
        }
    }
}

/// Setup of a board nobody configured yet: ESP32-C3 SuperMini, the blue LED (GPIO 8, lit when low) as the "relay" and
/// the BOOT button (GPIO 9) to toggle it, so a bare board already works end to end.
pub const DEFAULT: &str = "switch 8 low btn=9\n";

/// Highest GPIO number accepted (ESP32-S3 has up to 48)
pub const PIN_MAX: u8 = 48;

/// Active level of an input when the line does not say: a door contact (reed switch to GND, closed when the door is
/// closed) and a PIR motion output read high when active; water probes and smoke modules usually pull low.
fn default_active_low(k: ias::Kind) -> bool {
    !matches!(k, ias::Kind::Contact | ias::Kind::Motion | ias::Kind::Vibration)
}

fn pin(s: &str) -> Result<u8, String> {
    s.parse::<u8>().ok().filter(|&p| p <= PIN_MAX).ok_or_else(|| format!("“{s}” is not a GPIO number (0–{PIN_MAX})"))
}

/// Parse the setup text. Errors name the line, for the setup page.
pub fn parse(text: &str) -> Result<Cfg, String> {
    let mut c = Cfg::default();
    for (i, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let err = |m: String| format!("Line {}: {m}", i + 1);
        let mut words = line.split_whitespace();
        let first = words.next().unwrap_or("");
        match first {
            "model" => {
                let m = line[5..].trim();
                if m.is_empty() || m.len() > 31 {
                    return Err(err("model name must be 1–31 bytes".into()));
                }
                c.model = Some(m.to_string());
                continue;
            }
            "name" => {
                let p = pin(words.next().ok_or_else(|| err("missing GPIO number".into()))?).map_err(err)?;
                let n = words.collect::<Vec<_>>().join(" ");
                // Quotes and backslashes would grow in JSON, past the size of a datagram
                if n.is_empty() || n.len() > EP_NAME_MAX || n.contains(|c: char| c == '"' || c == '\\' || c.is_control()) {
                    return Err(err(format!("a name must be 1–{EP_NAME_MAX} bytes, without quotes or \\")));
                }
                if c.names.iter().any(|(q, _)| *q == p) {
                    return Err(err(format!("GPIO {p} already has a name")));
                }
                c.names.push((p, n));
                continue;
            }
            "gateway" => {
                let ip: Vec<u8> = words.next().unwrap_or("").split('.').filter_map(|x| x.parse().ok()).collect();
                let ip: [u8; 4] = ip.try_into().map_err(|_| err("gateway must be an IPv4 address like 192.168.1.57".into()))?;
                c.gateway = Some(ip);
                continue;
            }
            "auto" => {
                c.no_auto = match words.next() {
                    Some("off") => true,
                    Some("on") => false,
                    _ => return Err(err("auto must be on or off".into())),
                };
                continue;
            }
            _ => {}
        }
        let kind = EpKind::parse(first).ok_or_else(|| err(format!("unknown kind “{first}” (switch, fan, ir, contact, water, motion, smoke, gas, co, vibration, climate, dust, other)")))?;
        if c.eps.len() >= MAX_EPS {
            return Err(err(format!("at most {MAX_EPS} endpoints")));
        }
        let p = pin(words.next().ok_or_else(|| err("missing GPIO number".into()))?).map_err(err)?;
        let (mut low, mut high, mut analog, mut uart, mut button, mut tx, mut power, mut ep) = (false, false, false, false, None, None, None, None);
        for w in words {
            match w {
                "low" => low = true,
                "high" => high = true,
                "analog" => analog = true,
                "uart" => uart = true,
                _ if w.starts_with("ep=") => {
                    let n = w[3..].parse::<u8>().ok().filter(|n| (1..=MAX_EPS as u8).contains(n));
                    ep = Some(n.ok_or_else(|| err(format!("ep= must be 1 to {MAX_EPS}")))?);
                }
                _ if w.starts_with("tx=") => tx = Some(pin(&w[3..]).map_err(err)?),
                _ if w.starts_with("power=") => power = Some(pin(&w[6..]).map_err(err)?),
                _ => match w.strip_prefix("btn=") {
                    Some(b) => button = Some(pin(b).map_err(err)?),
                    None => return Err(err(format!("unknown option “{w}” (low, high, analog, uart, btn=<GPIO>, tx=<GPIO>, power=<GPIO>)"))),
                },
            }
        }
        if low && high {
            return Err(err("pick low or high, not both".into()));
        }
        if analog && (kind != EpKind::Alarm(ias::Kind::Gas) || low || high) {
            return Err(err("analog is for gas only, without low or high".into()));
        }
        if uart && kind != EpKind::Dust {
            return Err(err("uart is for dust only".into()));
        }
        if tx.is_some() && !uart {
            return Err(err("tx= goes with dust … uart only".into()));
        }
        if power.is_some() && kind != EpKind::Fan {
            return Err(err("power= is for fans only".into()));
        }
        let io = match kind {
            EpKind::Switch => Io::Relay { pin: p, on_low: low, button },
            EpKind::Alarm(k) => {
                if button.is_some() {
                    return Err(err("btn= is for relays only".into()));
                }
                if analog {
                    Io::Gas { pin: p }
                } else {
                    Io::Input { pin: p, active_low: if low || high { low } else { default_active_low(k) } }
                }
            }
            EpKind::Dust => {
                if low || high || button.is_some() {
                    return Err(err("dust takes only a GPIO number, and uart for a PMS7003".into()));
                }
                // The ESP32-C3 has a single serial port besides the console
                if uart && c.eps.iter().any(|e| matches!(e.io, Io::Pms { .. })) {
                    return Err(err("only one PMS7003 per board".into()));
                }
                if uart {
                    Io::Pms { pin: p, tx }
                } else {
                    Io::Dust { pin: p }
                }
            }
            EpKind::Fan => {
                if low || high || button.is_some() {
                    return Err(err("fan takes only a GPIO number and power=".into()));
                }
                if c.eps.iter().any(|e| e.kind == EpKind::Fan) {
                    return Err(err("only one fan output per board".into()));
                }
                Io::Fan { pin: p, power }
            }
            EpKind::Ir => {
                if low || high || button.is_some() {
                    return Err(err("ir takes only a GPIO number".into()));
                }
                if c.eps.iter().any(|e| e.kind == EpKind::Ir) {
                    return Err(err("only one infrared sender per board".into()));
                }
                Io::Ir { pin: p }
            }
            EpKind::Climate => {
                if low || high || button.is_some() {
                    return Err(err("climate takes only a GPIO number".into()));
                }
                Io::Dht { pin: p }
            }
        };
        let ep = ep.unwrap_or(c.eps.len() as u8 + 1);
        if c.eps.iter().any(|e| e.ep == ep) {
            return Err(err(format!("endpoint {ep} is used twice")));
        }
        c.eps.push(EpCfg { ep, kind, io });
    }
    let mut pins = c.pins();
    pins.sort_unstable();
    if let Some(w) = pins.windows(2).find(|w| w[0] == w[1]) {
        return Err(format!("GPIO {} is used twice", w[0]));
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_board() {
        let c = parse(DEFAULT).unwrap();
        assert_eq!(c.eps, vec![EpCfg { ep: 1, kind: EpKind::Switch, io: Io::Relay { pin: 8, on_low: true, button: Some(9) } }]);
        assert_eq!(c.ep_infos(), vec![EpInfo { ep: 1, kind: EpKind::Switch, name: String::new() }]);
    }

    #[test]
    fn full_example() {
        let c = parse("# garden\nswitch 4 btn=9\nswitch 5\ncontact 6\nwater 7 high  # module pulls high when wet\nmodel Garden gate\ngateway 192.168.1.57\n").unwrap();
        assert_eq!(c.eps.len(), 4);
        assert_eq!(c.eps[1], EpCfg { ep: 2, kind: EpKind::Switch, io: Io::Relay { pin: 5, on_low: false, button: None } });
        assert_eq!(c.eps[2].io, Io::Input { pin: 6, active_low: false });
        assert_eq!(c.eps[3], EpCfg { ep: 4, kind: EpKind::Alarm(ias::Kind::Water), io: Io::Input { pin: 7, active_low: false } });
        assert_eq!(c.model.as_deref(), Some("Garden gate"));
        assert_eq!(c.gateway, Some([192, 168, 1, 57]));
        assert_eq!(parse("dust 4").unwrap().eps[0], EpCfg { ep: 1, kind: EpKind::Dust, io: Io::Dust { pin: 4 } });
        assert_eq!(parse("dust 5 uart").unwrap().eps[0], EpCfg { ep: 1, kind: EpKind::Dust, io: Io::Pms { pin: 5, tx: None } });
        assert_eq!(parse("dust 5 uart tx=6").unwrap().eps[0].io, Io::Pms { pin: 5, tx: Some(6) });
        // Defaults per kind
        assert_eq!(parse("water 3").unwrap().eps[0].io, Io::Input { pin: 3, active_low: true });
        assert_eq!(parse("motion 3").unwrap().eps[0].io, Io::Input { pin: 3, active_low: false });
    }

    #[test]
    fn errors_name_the_line() {
        assert_eq!(parse("switch 4\ndimmer 5").unwrap_err(), "Line 2: unknown kind “dimmer” (switch, fan, ir, contact, water, motion, smoke, gas, co, vibration, climate, dust, other)");
        assert!(parse("switch").unwrap_err().contains("missing GPIO"));
        assert!(parse("switch 99").unwrap_err().contains("not a GPIO"));
        assert!(parse("switch 4 btn=x").unwrap_err().contains("not a GPIO"));
        assert!(parse("switch 4 fast").unwrap_err().contains("unknown option"));
        assert!(parse("contact 4 btn=5").unwrap_err().contains("relays only"));
        assert!(parse("contact 4 low high").unwrap_err().contains("not both"));
        assert!(parse("dust 4 low").unwrap_err().contains("only a GPIO"));
        assert!(parse("dust 4 uart low").unwrap_err().contains("only a GPIO"));
        assert!(parse("contact 4 uart").unwrap_err().contains("dust only"));
        assert!(parse("dust 4 uart\ndust 5 uart").unwrap_err().contains("only one PMS7003"));
        assert!(parse("dust 4\ndust 5 uart").is_ok());
        assert!(parse("dust 5 tx=6").unwrap_err().contains("uart only"));
        assert_eq!(parse("dust 5 uart tx=6\ncontact 6").unwrap_err(), "GPIO 6 is used twice");
        assert_eq!(parse("dust 5 uart\ncontact 5").unwrap_err(), "GPIO 5 is used twice");
        assert!(parse("climate 4 low").unwrap_err().contains("only a GPIO"));
        assert!(parse("smoke 1 analog").unwrap_err().contains("gas only"));
        assert!(parse("auto maybe").unwrap_err().contains("on or off"));
        assert!(parse("gateway zgw.local").unwrap_err().contains("IPv4"));
        assert_eq!(parse("switch 4 btn=5\ncontact 5").unwrap_err(), "GPIO 5 is used twice");
        assert!(parse(&"contact 1\n".repeat(9).lines().enumerate().map(|(i, _)| format!("contact {i}\n")).collect::<String>()).unwrap_err().contains("at most 8"));
    }

    #[test]
    fn fans() {
        assert_eq!(parse("fan 10 power=7").unwrap().eps[0], EpCfg { ep: 1, kind: EpKind::Fan, io: Io::Fan { pin: 10, power: Some(7) } });
        assert_eq!(parse("fan 10").unwrap().eps[0].io, Io::Fan { pin: 10, power: None });
        assert!(parse("fan 10 low").unwrap_err().contains("only a GPIO"));
        assert!(parse("fan 10\nfan 7").unwrap_err().contains("only one fan"));
        assert!(parse("switch 10 power=7").unwrap_err().contains("fans only"));
        assert_eq!(parse("fan 10 power=7\ncontact 7").unwrap_err(), "GPIO 7 is used twice");
        // Next to a relay and a dust sensor, as on an air purifier
        assert_eq!(parse("switch 8 low btn=9\ndust 5 uart tx=6 ep=3\nfan 10 power=7 ep=2").unwrap().eps.len(), 3);
    }

    #[test]
    fn infrared() {
        assert_eq!(parse("ir 0").unwrap().eps[0], EpCfg { ep: 1, kind: EpKind::Ir, io: Io::Ir { pin: 0 } });
        assert!(parse("ir 0 low").unwrap_err().contains("only a GPIO"));
        assert!(parse("ir 0\nir 1").unwrap_err().contains("only one infrared"));
        assert_eq!(parse("ir 1").unwrap().auto_eps().len(), 2, "no gas sensor is looked for on its pin");
    }

    #[test]
    fn auto_sensors() {
        assert_eq!(parse("climate 4").unwrap().eps[0].io, Io::Dht { pin: 4 });
        assert_eq!(parse("gas 1 analog").unwrap().eps[0].io, Io::Gas { pin: 1 });
        assert_eq!(parse("gas 1").unwrap().eps[0].io, Io::Input { pin: 1, active_low: true });
        let nums = |t: &str| parse(t).unwrap().auto_eps().iter().map(|e| e.ep).collect::<Vec<_>>();
        assert_eq!(nums(DEFAULT), [11, 12, 13]);
        assert_eq!(nums("switch 8 low btn=9\ndust 4"), [12, 13]);
        assert_eq!(nums("switch 8 btn=3"), [11, 13]);
        assert_eq!(nums("auto off"), [0u8; 0]);
        let seven: String = [0, 2, 5, 6, 7, 8, 10].iter().map(|p| format!("contact {p}\n")).collect();
        assert_eq!(nums(&seven), [11]);
    }

    #[test]
    fn names_and_numbers() {
        let c = parse("switch 8 low btn=9\ncontact 5 ep=3\nname 5 Cửa  trước # front\nname 4 Phòng khách").unwrap();
        assert_eq!(c.eps[1].ep, 3);
        assert_eq!(c.ep_infos()[1].name, "Cửa trước");
        assert_eq!(c.ep_infos()[0].name, "");
        assert_eq!(c.name(4), "Phòng khách"); // a sensor found by itself
        assert_eq!(c.auto_eps().len(), 3); // a name does not take the pin
        assert!(parse("name 4").unwrap_err().contains("1–48 bytes"));
        assert!(parse("name 4 a\"b").unwrap_err().contains("quotes"));
        assert!(parse(&format!("name 4 {}", "a".repeat(49))).unwrap_err().contains("1–48 bytes"));
        assert!(parse("name 4 a\nname 4 b").unwrap_err().contains("already"));
        assert!(parse("contact 4 ep=2\ncontact 5").unwrap_err().contains("used twice"));
        assert!(parse("contact 4 ep=9").unwrap_err().contains("1 to 8"));
    }

    #[test]
    fn empty_is_allowed() {
        assert_eq!(parse("# nothing yet\n\n").unwrap(), Cfg::default());
    }
}
