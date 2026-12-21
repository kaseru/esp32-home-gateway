//! Alarm sensors on the IAS Zone cluster (0x0500): door/window contact, water leak, smoke, motion, gas…
//!
//! - Zone Type (attribute 0x0001) says what the sensor is; Zone Status (attribute 0x0002) holds the state bits.
//! - The sensor sends a Zone Status Change Notification (command 0x00, server → client) on every change.
//! - Enrollment: the gateway writes its own IEEE address into IAS_CIE_Address (attribute 0x0010); the sensor then
//!   sends a Zone Enroll Request (command 0x01) and the gateway answers with an Enroll Response. Many sensors only
//!   send notifications once enrolled.
//!
//! Zone types are stored in NVS (namespace "zbdev", key "ias", version "ias_ver" = 1): 10-byte records,
//! ieee[8] + zone type u16 LE. Sleepy sensors may not answer a read for hours, so the type is kept across restarts.

use crate::device::{Device, DEV_MAX};

pub const CL_IAS_ZONE: u16 = 0x0500;
pub const ATTR_ZONE_STATE: u16 = 0x0000;
pub const ATTR_ZONE_TYPE: u16 = 0x0001;
pub const ATTR_ZONE_STATUS: u16 = 0x0002;
pub const ATTR_CIE_ADDR: u16 = 0x0010;

pub const IAS_VERSION: u8 = 1;
pub const IAS_REC: usize = 10;

/// What the sensor detects, for the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Contact,
    Water,
    Smoke,
    Motion,
    Gas,
    Co,
    Vibration,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 8] =
        [Self::Contact, Self::Water, Self::Smoke, Self::Motion, Self::Gas, Self::Co, Self::Vibration, Self::Other];

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Contact => "contact",
            Self::Water => "water",
            Self::Smoke => "smoke",
            Self::Motion => "motion",
            Self::Gas => "gas",
            Self::Co => "co",
            Self::Vibration => "vibration",
            Self::Other => "other",
        }
    }

    /// Dangerous when active: the web raises a warning for these.
    pub fn is_hazard(self) -> bool {
        matches!(self, Self::Water | Self::Smoke | Self::Gas | Self::Co)
    }
}

/// Zone Type value (ZCL spec table 8-5) → kind.
pub fn kind_of_zone_type(t: u16) -> Kind {
    match t {
        0x0015 => Kind::Contact,
        0x002A => Kind::Water,
        0x0028 => Kind::Smoke,
        0x000D => Kind::Motion,
        0x002B => Kind::Gas,
        0x002D => Kind::Vibration,
        // Carbon monoxide sensors use 0x002B/0x002C on some vendors; 0x0227 is not standard, skip
        _ => Kind::Other,
    }
}

/// Kind guessed from the model while the Zone Type is not known yet. Only for battery devices: Tuya reuses some
/// model names (TS0207 is both a water sensor and a mains repeater).
pub fn kind_of_model(model: &str) -> Option<Kind> {
    match model {
        "TS0203" | "SNZB-04" | "DS01" => Some(Kind::Contact),
        "TS0207" | "SNZB-05" | "SQ510A" => Some(Kind::Water),
        "TS0205" => Some(Kind::Smoke),
        "TS0202" | "SNZB-03" | "MS01" => Some(Kind::Motion),
        "TS0204" => Some(Kind::Gas),
        "TS0210" => Some(Kind::Vibration),
        _ => None,
    }
}

/// Decoded Zone Status bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Status {
    /// Alarm 1 or 2: door open, water present, smoke, motion…
    pub alarm: bool,
    /// Case opened / sensor removed
    pub tamper: bool,
    pub battery_low: bool,
    /// The sensor reports a fault
    pub trouble: bool,
}

pub fn decode_status(bits: u16) -> Status {
    Status { alarm: bits & 0x0003 != 0, tamper: bits & 0x0004 != 0, battery_low: bits & 0x0008 != 0, trouble: bits & 0x0040 != 0 }
}

/// Cluster-specific command sent by the sensor (server → client).
fn from_server(fc: u8) -> bool {
    fc & 0x03 == 0x01 && fc & 0x08 != 0
}

/// Zone Status Change Notification → zone status bits.
pub fn decode_notification(fc: u8, cmd: u8, payload: &[u8]) -> Option<u16> {
    (from_server(fc) && cmd == 0x00 && payload.len() >= 2).then(|| u16::from_le_bytes([payload[0], payload[1]]))
}

/// Zone Enroll Request → zone type.
pub fn decode_enroll_request(fc: u8, cmd: u8, payload: &[u8]) -> Option<u16> {
    (from_server(fc) && cmd == 0x01 && payload.len() >= 2).then(|| u16::from_le_bytes([payload[0], payload[1]]))
}

/// Zone types of known sensors → "ias" blob.
pub fn encode_types(devs: &[Device]) -> Vec<u8> {
    let mut out = Vec::new();
    for d in devs {
        if let Some(t) = d.zone_type {
            out.extend_from_slice(&d.ieee);
            out.extend_from_slice(&t.to_le_bytes());
        }
    }
    out
}

pub fn decode_types(b: &[u8]) -> Option<Vec<([u8; 8], u16)>> {
    if b.len() % IAS_REC != 0 || b.len() / IAS_REC > DEV_MAX {
        return None;
    }
    Some(b.chunks_exact(IAS_REC).map(|r| (r[0..8].try_into().unwrap(), u16::from_le_bytes([r[8], r[9]]))).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_and_enroll() {
        // TS0203 door opened: fc 0x09 (cluster-specific, server → client, no default response), status 0x0001
        assert_eq!(decode_notification(0x09, 0x00, &[0x01, 0x00, 0x00, 0x01, 0x00, 0x00]), Some(1));
        assert_eq!(decode_notification(0x19, 0x00, &[0x08, 0x00]), Some(8));
        // Wrong direction / general command / too short
        assert_eq!(decode_notification(0x01, 0x00, &[0x01, 0x00]), None);
        assert_eq!(decode_notification(0x18, 0x00, &[0x01, 0x00]), None);
        assert_eq!(decode_notification(0x09, 0x00, &[0x01]), None);
        // Enroll request from a water sensor: zone type 0x002A, manufacturer code
        assert_eq!(decode_enroll_request(0x09, 0x01, &[0x2A, 0x00, 0x02, 0x10]), Some(0x002A));
        assert_eq!(decode_enroll_request(0x09, 0x00, &[0x2A, 0x00]), None);
    }

    #[test]
    fn status_bits_and_kinds() {
        assert_eq!(decode_status(0x0001), Status { alarm: true, ..Default::default() });
        assert_eq!(decode_status(0x000C), Status { tamper: true, battery_low: true, ..Default::default() });
        assert!(decode_status(0x0002).alarm);
        assert_eq!(kind_of_zone_type(0x0015), Kind::Contact);
        assert_eq!(kind_of_zone_type(0x002A), Kind::Water);
        assert_eq!(kind_of_zone_type(0x0028), Kind::Smoke);
        assert_eq!(kind_of_zone_type(0x1234), Kind::Other);
        assert!(Kind::Smoke.is_hazard() && !Kind::Contact.is_hazard());
        assert_eq!(kind_of_model("TS0207"), Some(Kind::Water));
        assert_eq!(kind_of_model("TS011F"), None);
    }

    #[test]
    fn store_roundtrip() {
        let mut a = Device::new([1; 8], 1);
        a.zone_type = Some(0x0015);
        let b = Device::new([2; 8], 2);
        let mut c = Device::new([3; 8], 3);
        c.zone_type = Some(0x002A);
        let blob = encode_types(&[a, b, c]);
        assert_eq!(blob.len(), 2 * IAS_REC);
        assert_eq!(decode_types(&blob).unwrap(), vec![([1; 8], 0x0015), ([3; 8], 0x002A)]);
        assert!(decode_types(&blob[..9]).is_none());
    }
}
