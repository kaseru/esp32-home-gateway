//! External API for other controllers (wall panels, other gateways): which "things" a device exposes.
//!
//! A thing is one controllable or readable endpoint of a device, with a stable id `<ieee as 16 hex digits>-<ep>`
//! (e.g. `a4c138d7e1f20b3c-2` for the second button of a wall switch). Renaming a device does not change its ids.

use crate::device::{Device, CL_COVER, CL_HUMIDITY, CL_ONOFF, CL_TEMP};
use crate::ias::{self, CL_IAS_ZONE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// On/off relay: plug, wall switch button, light
    Switch,
    /// Roller shutter / curtain
    Cover,
    /// Alarm sensor: door contact, water leak, smoke, motion…
    Alarm(ias::Kind),
    /// Temperature / humidity sensor
    Climate,
    /// Fine dust (PM2.5) sensor, on Wi-Fi boards
    Dust,
    /// Fan with speeds, on Wi-Fi boards
    Fan,
    /// Infrared remote control, on Wi-Fi boards
    Ir,
    /// Wireless buttons (scene switch, remote)
    Button,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Switch => "switch",
            Self::Cover => "cover",
            Self::Alarm(k) => k.as_str(),
            Self::Climate => "climate",
            Self::Dust => "dust",
            Self::Fan => "fan",
            Self::Ir => "ir",
            Self::Button => "button",
        }
    }

    /// Commands accepted by `POST /api/v1/things/<id>/command`.
    pub fn commands(self) -> &'static [&'static str] {
        match self {
            Self::Switch => &["on", "off", "toggle"],
            Self::Cover => &["open", "close", "stop", "position"],
            Self::Fan => &["on", "off", "toggle", "low", "medium", "high", "auto"],
            _ => &[],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Thing {
    pub ep: u8,
    pub kind: Kind,
}

/// Things exposed by a device, in endpoint order. One thing per endpoint: when two features share an endpoint, the
/// first in this order wins: cover, switch, alarm, climate, buttons.
pub fn things(d: &Device) -> Vec<Thing> {
    let mut out: Vec<Thing> = Vec::new();
    let mut add = |ep: u8, kind: Kind| {
        if !out.iter().any(|t| t.ep == ep) {
            out.push(Thing { ep, kind });
        }
    };
    for e in &d.eps {
        if e.has_in(CL_COVER) {
            add(e.ep, Kind::Cover);
        } else if e.has_in(CL_ONOFF) {
            add(e.ep, Kind::Switch);
        }
    }
    let fallback = d.eps.first().map_or(1, |e| e.ep);
    if let Some(k) = d.ias_kind() {
        add(d.first_ep_with(CL_IAS_ZONE).unwrap_or(fallback), Kind::Alarm(k));
    }
    if d.temp_c100.is_some() || d.hum_c100.is_some() || d.is_climate() {
        let ep = d.first_ep_with(CL_TEMP).or(d.first_ep_with(CL_HUMIDITY)).unwrap_or(fallback);
        add(ep, Kind::Climate);
    }
    if d.is_remote() {
        add(fallback, Kind::Button);
    }
    out.sort_by_key(|t| t.ep);
    out
}

pub fn thing_id(ieee: &[u8; 8], ep: u8) -> String {
    let hex: String = ieee.iter().rev().map(|b| format!("{b:02x}")).collect();
    format!("{hex}-{ep}")
}

/// Parse `<16 hex digits>-<ep>` (case-insensitive; colons in the address are accepted too).
pub fn parse_thing_id(id: &str) -> Option<([u8; 8], u8)> {
    let (addr, ep) = id.rsplit_once('-')?;
    let ep: u8 = ep.parse().ok().filter(|e| (1..=240).contains(e))?;
    let hex: String = addr.chars().filter(|&c| c != ':').collect();
    if hex.len() != 16 || !hex.is_ascii() {
        return None;
    }
    let mut ieee = [0u8; 8];
    for i in 0..8 {
        ieee[7 - i] = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some((ieee, ep))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device::{DevType, Ep, CL_METER};

    fn ep(n: u8, inputs: &[u16]) -> Ep {
        let mut e = Ep::new(n);
        e.set_clusters(inputs, &[]);
        e
    }

    #[test]
    fn ids_roundtrip() {
        let ieee = [0x3c, 0x0b, 0xf2, 0xe1, 0xd7, 0x38, 0xc1, 0xa4];
        let id = thing_id(&ieee, 2);
        assert_eq!(id, "a4c138d7e1f20b3c-2");
        assert_eq!(parse_thing_id(&id), Some((ieee, 2)));
        assert_eq!(parse_thing_id("A4:C1:38:D7:E1:F2:0B:3C-2"), Some((ieee, 2)));
        assert_eq!(parse_thing_id("a4c138d7e1f20b3c-0"), None);
        assert_eq!(parse_thing_id("a4c138d7e1f20b3c"), None);
        assert_eq!(parse_thing_id("a4c138d7e1f20b-1"), None);
        assert_eq!(parse_thing_id("é4c138d7e1f20b3c-1"), None);
    }

    #[test]
    fn wall_switch_with_meter() {
        let mut d = Device::new([1; 8], 0x1234);
        d.dev_type = DevType::Router;
        d.eps = vec![ep(1, &[CL_ONOFF, CL_METER]), ep(2, &[CL_ONOFF]), ep(242, &[])];
        let t = things(&d);
        assert_eq!(t, vec![Thing { ep: 1, kind: Kind::Switch }, Thing { ep: 2, kind: Kind::Switch }]);
    }

    #[test]
    fn shutter_wins_over_onoff() {
        let mut d = Device::new([2; 8], 0x1);
        d.eps = vec![ep(1, &[CL_ONOFF, CL_COVER])];
        assert_eq!(things(&d), vec![Thing { ep: 1, kind: Kind::Cover }]);
        assert_eq!(Kind::Cover.commands(), &["open", "close", "stop", "position"]);
    }

    #[test]
    fn battery_sensors() {
        let mut door = Device::new([3; 8], 0x2);
        door.dev_type = DevType::EndDevice;
        door.eps = vec![ep(1, &[CL_IAS_ZONE])];
        door.zone_type = Some(0x0015);
        assert_eq!(things(&door), vec![Thing { ep: 1, kind: Kind::Alarm(ias::Kind::Contact) }]);
        assert_eq!(things(&door)[0].kind.as_str(), "contact");

        let mut th = Device::new([4; 8], 0x3);
        th.temp_c100 = Some(2150);
        // Endpoints not known yet: falls back to endpoint 1
        assert_eq!(things(&th), vec![Thing { ep: 1, kind: Kind::Climate }]);
    }
}
