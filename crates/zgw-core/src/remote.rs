//! Wireless buttons (battery remotes / scene switches such as the Tuya TS0041–TS0044) and the actions assigned to them.
//!
//! A remote has no relay: each press is a command it sends to the gateway on the On/Off cluster (0x0006), from the
//! endpoint of the button that was pressed:
//! - Tuya scene switches: manufacturer command 0xFD with one byte, 0 = pressed once, 1 = pressed twice, 2 = held.
//!   Source: zigbee-herdsman-converters, src/converters/fromZigbee.ts (tuya_on_off_action).
//! - Standard remotes: Off (0x00), On (0x01), Toggle (0x02).
//!
//! Actions ("when button 2 is pressed twice, toggle the living room plug") are stored in NVS, namespace "zbdev", key
//! "rules" (version "rules_ver" = 1): array of 20-byte records: remote ieee[8], button u8, press u8, target ieee[8],
//! target endpoint u8, command u8 (0 off, 1 on, 2 toggle, 3 open, 4 close, 5 stop).
//!
//! Alarm sensors (door contact, water leak, smoke…) reuse the same rules: "remote" is the sensor, button 1, press
//! `Alarm` (door opened, water / smoke detected) or `Clear` (back to rest).

/// What the user did on a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Press {
    Single = 0,
    Double = 1,
    Hold = 2,
    /// Standard remotes: the button sends On / Off / Toggle
    On = 3,
    Off = 4,
    Toggle = 5,
    /// Alarm sensor triggered (door opened, water / smoke detected…)
    Alarm = 6,
    /// Alarm sensor back to rest (door closed, dry…)
    Clear = 7,
}

pub const PRESS_ALL: [Press; 8] =
    [Press::Single, Press::Double, Press::Hold, Press::On, Press::Off, Press::Toggle, Press::Alarm, Press::Clear];
/// Kinds a wireless button can send (not the alarm sensor ones)
pub const PRESS_BUTTON: [Press; 6] = [Press::Single, Press::Double, Press::Hold, Press::On, Press::Off, Press::Toggle];
/// Press kinds of Tuya scene switches
pub const PRESS_TUYA: [Press; 3] = [Press::Single, Press::Double, Press::Hold];

impl Press {
    pub fn from_u8(v: u8) -> Option<Self> {
        PRESS_ALL.get(v as usize).copied()
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Double => "double",
            Self::Hold => "hold",
            Self::On => "on",
            Self::Off => "off",
            Self::Toggle => "toggle",
            Self::Alarm => "alarm",
            Self::Clear => "clear",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        PRESS_ALL.into_iter().find(|p| p.as_str() == s)
    }
}

/// Command an action sends to the target endpoint: On/Off (same values as the ZCL commands) or window covering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Off = 0,
    On = 1,
    Toggle = 2,
    /// Roller shutter / curtain: open, close, stop
    Open = 3,
    Close = 4,
    Stop = 5,
}

const CMD_ALL: [Cmd; 6] = [Cmd::Off, Cmd::On, Cmd::Toggle, Cmd::Open, Cmd::Close, Cmd::Stop];

impl Cmd {
    pub fn from_u8(v: u8) -> Option<Self> {
        CMD_ALL.get(v as usize).copied()
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::On => "on",
            Self::Toggle => "toggle",
            Self::Open => "open",
            Self::Close => "close",
            Self::Stop => "stop",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        CMD_ALL.into_iter().find(|c| c.as_str() == s)
    }

    /// Needs a window covering endpoint (otherwise an On/Off one).
    pub fn is_cover(self) -> bool {
        matches!(self, Self::Open | Self::Close | Self::Stop)
    }
}

/// A press on the On/Off cluster, or None if the frame is something else (attribute report, response…).
/// `fc` is the ZCL frame control: the press must be cluster-specific and sent client → server (from the remote).
pub fn decode_press(fc: u8, cmd: u8, payload: &[u8]) -> Option<Press> {
    if fc & 0x03 != 0x01 || fc & 0x08 != 0 {
        return None;
    }
    match cmd {
        0xFD => match payload.first() {
            Some(0) => Some(Press::Single),
            Some(1) => Some(Press::Double),
            Some(2) => Some(Press::Hold),
            _ => None,
        },
        0x00 => Some(Press::Off),
        0x01 => Some(Press::On),
        0x02 => Some(Press::Toggle),
        _ => None,
    }
}

/// Rule trigger for an alarm sensor whose alarm bit is now `now` (`before`: previous bit, None if not known yet).
/// None when nothing changed. With no previous state (first report after a restart) only an alarm counts, so a
/// "door closed" action does not fire every time the gateway restarts.
pub fn zone_press(before: Option<bool>, now: bool) -> Option<Press> {
    match before {
        Some(b) if b == now => None,
        None if !now => None,
        _ => Some(if now { Press::Alarm } else { Press::Clear }),
    }
}

/// Number of buttons of known Tuya scene switch models (TS0041 = 1 … TS0044 = 4, TS004F = 4).
pub fn model_buttons(model: &str) -> Option<u8> {
    match model {
        "TS0041" | "TS0041A" => Some(1),
        "TS0042" => Some(2),
        "TS0043" => Some(3),
        "TS0044" | "TS004F" => Some(4),
        _ => None,
    }
}

pub const RULE_MAX: usize = 32;
pub const RULES_VERSION: u8 = 1;
pub const RULE_REC: usize = 20;

/// "When `button` of `remote` gets `press`, send `cmd` to endpoint `target_ep` of `target`".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub remote: [u8; 8],
    pub button: u8,
    pub press: Press,
    pub target: [u8; 8],
    pub target_ep: u8,
    pub cmd: Cmd,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RuleErr {
    Full,
}

/// Set (Some) or clear (None) the action of one (remote, button, press). Each press has at most one action.
pub fn set_rule(
    rules: &mut Vec<Rule>,
    remote: [u8; 8],
    button: u8,
    press: Press,
    action: Option<([u8; 8], u8, Cmd)>,
) -> Result<(), RuleErr> {
    let pos = rules.iter().position(|r| r.remote == remote && r.button == button && r.press == press);
    match (pos, action) {
        (Some(i), None) => {
            rules.remove(i);
        }
        (None, None) => {}
        (Some(i), Some((target, target_ep, cmd))) => rules[i] = Rule { remote, button, press, target, target_ep, cmd },
        (None, Some((target, target_ep, cmd))) => {
            if rules.len() >= RULE_MAX {
                return Err(RuleErr::Full);
            }
            rules.push(Rule { remote, button, press, target, target_ep, cmd });
        }
    }
    Ok(())
}

/// The action to run for a press, if any.
pub fn find_rule(rules: &[Rule], remote: &[u8; 8], button: u8, press: Press) -> Option<Rule> {
    rules.iter().find(|r| &r.remote == remote && r.button == button && r.press == press).copied()
}

pub fn encode_rules(rules: &[Rule]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rules.len() * RULE_REC);
    for r in rules {
        out.extend_from_slice(&r.remote);
        out.push(r.button);
        out.push(r.press as u8);
        out.extend_from_slice(&r.target);
        out.push(r.target_ep);
        out.push(r.cmd as u8);
    }
    out
}

/// "rules" blob → rules. None on a wrong length; records with unknown values are dropped.
pub fn decode_rules(b: &[u8]) -> Option<Vec<Rule>> {
    if b.len() % RULE_REC != 0 || b.len() / RULE_REC > RULE_MAX {
        return None;
    }
    Some(
        b.chunks_exact(RULE_REC)
            .filter_map(|r| {
                Some(Rule {
                    remote: r[0..8].try_into().unwrap(),
                    button: r[8],
                    press: Press::from_u8(r[9])?,
                    target: r[10..18].try_into().unwrap(),
                    target_ep: r[18],
                    cmd: Cmd::from_u8(r[19])?,
                })
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zone_presses() {
        assert_eq!(zone_press(Some(false), true), Some(Press::Alarm));
        assert_eq!(zone_press(Some(true), false), Some(Press::Clear));
        assert_eq!(zone_press(Some(true), true), None);
        assert_eq!(zone_press(None, true), Some(Press::Alarm));
        assert_eq!(zone_press(None, false), None);
        assert_eq!(Press::parse("clear"), Some(Press::Clear));
        assert_eq!(Press::from_u8(6), Some(Press::Alarm));
    }

    #[test]
    fn tuya_presses() {
        // Captured from a TS0043: fc 0x01, cmd 0xFD, data 00
        assert_eq!(decode_press(0x01, 0xFD, &[0x00]), Some(Press::Single));
        assert_eq!(decode_press(0x01, 0xFD, &[0x01]), Some(Press::Double));
        assert_eq!(decode_press(0x01, 0xFD, &[0x02]), Some(Press::Hold));
        assert_eq!(decode_press(0x01, 0xFD, &[0x03]), None);
        assert_eq!(decode_press(0x01, 0xFD, &[]), None);
        // Disable-default-response bit set: still a press
        assert_eq!(decode_press(0x11, 0xFD, &[0x00]), Some(Press::Single));
    }

    #[test]
    fn standard_presses_and_rejects() {
        assert_eq!(decode_press(0x01, 0x02, &[]), Some(Press::Toggle));
        assert_eq!(decode_press(0x01, 0x01, &[]), Some(Press::On));
        assert_eq!(decode_press(0x01, 0x00, &[]), Some(Press::Off));
        // General command (attribute report from a plug), server → client, unknown command
        assert_eq!(decode_press(0x18, 0x0A, &[0, 0, 0x10, 1]), None);
        assert_eq!(decode_press(0x09, 0x01, &[]), None);
        assert_eq!(decode_press(0x01, 0x40, &[]), None);
    }

    #[test]
    fn names_roundtrip() {
        for p in PRESS_ALL {
            assert_eq!(Press::parse(p.as_str()), Some(p));
            assert_eq!(Press::from_u8(p as u8), Some(p));
        }
        assert_eq!(Cmd::parse("toggle"), Some(Cmd::Toggle));
        for c in CMD_ALL {
            assert_eq!(Cmd::from_u8(c as u8), Some(c));
            assert_eq!(Cmd::parse(c.as_str()), Some(c));
        }
        assert!(Cmd::Stop.is_cover() && !Cmd::On.is_cover());
        assert_eq!(Cmd::parse("blink"), None);
        assert_eq!(model_buttons("TS0043"), Some(3));
        assert_eq!(model_buttons("TS011F"), None);
    }

    #[test]
    fn set_replace_clear() {
        let (a, plug) = ([1; 8], [9; 8]);
        let mut r = Vec::new();
        set_rule(&mut r, a, 1, Press::Single, Some((plug, 1, Cmd::Toggle))).unwrap();
        set_rule(&mut r, a, 1, Press::Double, Some((plug, 1, Cmd::On))).unwrap();
        set_rule(&mut r, a, 1, Press::Single, Some((plug, 2, Cmd::Off))).unwrap();
        assert_eq!(r.len(), 2);
        let hit = find_rule(&r, &a, 1, Press::Single).unwrap();
        assert_eq!((hit.target_ep, hit.cmd), (2, Cmd::Off));
        assert!(find_rule(&r, &a, 2, Press::Single).is_none());
        set_rule(&mut r, a, 1, Press::Single, None).unwrap();
        set_rule(&mut r, a, 3, Press::Hold, None).unwrap(); // clearing nothing is fine
        assert_eq!(r.len(), 1);
        for b in 0..RULE_MAX as u8 {
            let _ = set_rule(&mut r, [2; 8], b, Press::Single, Some((plug, 1, Cmd::Toggle)));
        }
        assert_eq!(r.len(), RULE_MAX);
        assert_eq!(set_rule(&mut r, [3; 8], 1, Press::Single, Some((plug, 1, Cmd::Toggle))), Err(RuleErr::Full));
        // Replacing an existing rule still works when full
        assert!(set_rule(&mut r, a, 1, Press::Double, Some((plug, 1, Cmd::Off))).is_ok());
    }

    #[test]
    fn store_roundtrip() {
        let r = vec![
            Rule { remote: [1; 8], button: 2, press: Press::Hold, target: [9; 8], target_ep: 3, cmd: Cmd::On },
            Rule { remote: [1; 8], button: 1, press: Press::Toggle, target: [8; 8], target_ep: 1, cmd: Cmd::Toggle },
        ];
        let b = encode_rules(&r);
        assert_eq!(b.len(), 2 * RULE_REC);
        assert_eq!(&b[8..10], &[2, 2]);
        assert_eq!(&b[18..20], &[3, 1]);
        assert_eq!(decode_rules(&b).unwrap(), r);
        assert!(decode_rules(&b[..19]).is_none());
        // Unknown press kind: record dropped
        let mut bad = b.clone();
        bad[9] = 77;
        assert_eq!(decode_rules(&bad).unwrap().len(), 1);
    }
}
