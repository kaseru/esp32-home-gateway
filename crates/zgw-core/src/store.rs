//! Format of data stored in NVS, byte-identical to the C version so flashing back and forth loses nothing.
//!
//! - Namespace "zbdev", key "devs" (version "ver" = 1): array of 111-byte records, C struct `__attribute__((packed))`:
//!   ieee[8], short_addr u16 LE, name[32], manufacturer[33], model[33], power_source u8, type u8, interviewed u8.
//! - Key "eps" (version "eps_ver" = 1): array of 121-byte records: ieee[8], ep_count u8, eps[4] of 28 bytes each
//!   (ep u8, n_in u8, n_out u8, 1 padding byte, cl[12] u16 LE).
//! - Key "hide" (version "hide_ver" = 1): 10-byte records ieee[8], hidden widgets u16 LE, only for devices with
//!   hidden widgets.
//! - Key "wpos" (version "wpos_ver" = 1): 9-byte records ieee[8], place on the Widgets page u8, only for placed devices.
//! - Key "last" (version "last_ver" = 1): 17-byte records of the last sensor values: ieee[8], flags u8 (bit = value
//!   present, in the order that follows), temperature i16 LE, humidity u16 LE, battery u8, battery voltage u8,
//!   zone status u16 LE. Only for devices that have any.
//! - Namespace "auth", key "sess": 4 sessions, 40 bytes each: token[33] (hex string with terminator),
//!   3 padding bytes, last_used_s u32 LE.
//! - Namespace "auth", key "keys": API keys for other controllers (Rust build only): version byte 1, then up to 4
//!   records of 72 bytes: label[32] (UTF-8, NUL padded), SHA-256 of the key[32], created_s u32 LE, used_s u32 LE.

use crate::device::{DevType, Device, Last, Ep, DEV_MAX, EP_CL_MAX, EP_MAX};

pub const DEVS_VERSION: u8 = 1;
pub const EPS_VERSION: u8 = 1;
pub const DEV_REC: usize = 111;
pub const EP_REC: usize = 28;
pub const EPS_REC: usize = 9 + EP_MAX * EP_REC;

fn put_str(out: &mut Vec<u8>, s: &str, size: usize) {
    let b = s.as_bytes();
    let n = b.len().min(size - 1);
    out.extend_from_slice(&b[..n]);
    out.resize(out.len() + size - n, 0);
}

fn get_str(b: &[u8]) -> String {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

/// Device list → "devs" blob.
pub fn encode_devs(devs: &[Device]) -> Vec<u8> {
    let mut out = Vec::with_capacity(devs.len() * DEV_REC);
    for d in devs {
        out.extend_from_slice(&d.ieee);
        out.extend_from_slice(&d.short_addr.to_le_bytes());
        put_str(&mut out, &d.name, 32);
        put_str(&mut out, &d.manufacturer, 33);
        put_str(&mut out, &d.model, 33);
        out.push(d.power_source);
        out.push(d.dev_type as u8);
        out.push(d.interviewed as u8);
    }
    out
}

/// "devs" blob → device list (RAM-only fields get defaults). Returns None on a wrong length.
pub fn decode_devs(b: &[u8]) -> Option<Vec<Device>> {
    if b.len() % DEV_REC != 0 || b.len() / DEV_REC > DEV_MAX {
        return None;
    }
    Some(
        b.chunks_exact(DEV_REC)
            .map(|r| {
                let mut d = Device::new(r[0..8].try_into().unwrap(), u16::from_le_bytes([r[8], r[9]]));
                d.name = get_str(&r[10..42]);
                d.manufacturer = get_str(&r[42..75]);
                d.model = get_str(&r[75..108]);
                d.power_source = r[108];
                d.dev_type = DevType::from_u8(r[109]);
                d.interviewed = r[110] != 0;
                d
            })
            .collect(),
    )
}

/// Endpoints of fully interviewed devices → "eps" blob.
pub fn encode_eps(devs: &[Device]) -> Vec<u8> {
    let mut out = Vec::new();
    for d in devs.iter().filter(|d| d.eps_done) {
        out.extend_from_slice(&d.ieee);
        let n = d.eps.len().min(EP_MAX);
        out.push(n as u8);
        for i in 0..EP_MAX {
            let e = d.eps.get(i).filter(|_| i < n).copied().unwrap_or_default();
            out.extend_from_slice(&[e.ep, e.n_in, e.n_out, 0]);
            for c in e.cl {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
    }
    out
}

/// "eps" blob → list of (ieee, endpoints). Malformed records are dropped.
pub fn decode_eps(b: &[u8]) -> Option<Vec<([u8; 8], Vec<Ep>)>> {
    if b.len() % EPS_REC != 0 {
        return None;
    }
    Some(
        b.chunks_exact(EPS_REC)
            .filter(|r| r[8] as usize <= EP_MAX)
            .map(|r| {
                let ieee: [u8; 8] = r[0..8].try_into().unwrap();
                let eps = (0..r[8] as usize)
                    .map(|i| {
                        let e = &r[9 + i * EP_REC..9 + (i + 1) * EP_REC];
                        let mut cl = [0u16; EP_CL_MAX];
                        for (k, c) in cl.iter_mut().enumerate() {
                            *c = u16::from_le_bytes([e[4 + 2 * k], e[5 + 2 * k]]);
                        }
                        Ep { ep: e[0], n_in: e[1], n_out: e[2], cl }
                    })
                    .collect();
                (ieee, eps)
            })
            .collect(),
    )
}

pub const HIDE_VERSION: u8 = 1;
const HIDE_REC: usize = 10;

/// Hidden widgets of the devices that have any → "hide" blob.
pub fn encode_hidden(devs: &[Device]) -> Vec<u8> {
    let mut out = Vec::new();
    for d in devs.iter().filter(|d| d.hidden != 0) {
        out.extend_from_slice(&d.ieee);
        out.extend_from_slice(&d.hidden.to_le_bytes());
    }
    out
}

/// "hide" blob → list of (ieee, hidden widgets). None on a wrong length.
pub fn decode_hidden(b: &[u8]) -> Option<Vec<([u8; 8], u16)>> {
    if b.len() % HIDE_REC != 0 || b.len() / HIDE_REC > DEV_MAX {
        return None;
    }
    Some(b.chunks_exact(HIDE_REC).map(|r| (r[0..8].try_into().unwrap(), u16::from_le_bytes([r[8], r[9]]))).collect())
}

pub const WPOS_VERSION: u8 = 1;
const WPOS_REC: usize = 9;

/// Places on the Widgets page of the devices that have one → "wpos" blob.
pub fn encode_wpos(devs: &[Device]) -> Vec<u8> {
    let mut out = Vec::new();
    for d in devs {
        if let Some(p) = d.wpos {
            out.extend_from_slice(&d.ieee);
            out.push(p);
        }
    }
    out
}

/// "wpos" blob → list of (ieee, place). None on a wrong length.
pub fn decode_wpos(b: &[u8]) -> Option<Vec<([u8; 8], u8)>> {
    if b.len() % WPOS_REC != 0 || b.len() / WPOS_REC > DEV_MAX {
        return None;
    }
    Some(b.chunks_exact(WPOS_REC).map(|r| (r[0..8].try_into().unwrap(), r[8])).collect())
}

pub const LAST_VERSION: u8 = 1;
const LAST_REC: usize = 17;

/// Last sensor values of the devices that have any → "last" blob.
pub fn encode_last(devs: &[Device]) -> Vec<u8> {
    let mut out = Vec::new();
    for d in devs {
        let l = d.last();
        if l == Last::default() {
            continue;
        }
        let has = [l.temp_c100.is_some(), l.hum_c100.is_some(), l.batt_pct2.is_some(), l.batt_mv100.is_some(), l.zone_status.is_some()];
        out.extend_from_slice(&d.ieee);
        out.push(has.iter().enumerate().fold(0, |f, (i, &h)| f | (h as u8) << i));
        out.extend_from_slice(&l.temp_c100.unwrap_or(0).to_le_bytes());
        out.extend_from_slice(&l.hum_c100.unwrap_or(0).to_le_bytes());
        out.extend_from_slice(&[l.batt_pct2.unwrap_or(0), l.batt_mv100.unwrap_or(0)]);
        out.extend_from_slice(&l.zone_status.unwrap_or(0).to_le_bytes());
    }
    out
}

/// "last" blob → list of (ieee, values). None on a wrong length.
pub fn decode_last(b: &[u8]) -> Option<Vec<([u8; 8], Last)>> {
    if b.len() % LAST_REC != 0 || b.len() / LAST_REC > DEV_MAX {
        return None;
    }
    Some(
        b.chunks_exact(LAST_REC)
            .map(|r| {
                let has = |i: u8| r[8] >> i & 1 != 0;
                let l = Last {
                    temp_c100: has(0).then(|| i16::from_le_bytes([r[9], r[10]])),
                    hum_c100: has(1).then(|| u16::from_le_bytes([r[11], r[12]])),
                    batt_pct2: has(2).then_some(r[13]),
                    batt_mv100: has(3).then_some(r[14]),
                    zone_status: has(4).then(|| u16::from_le_bytes([r[15], r[16]])),
                };
                (r[0..8].try_into().unwrap(), l)
            })
            .collect(),
    )
}

pub const SESSIONS: usize = 4;
pub const TOKEN_LEN: usize = 32;
const SESSION_REC: usize = 40;

/// Web login session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Session {
    /// 32-char hex string, empty = free slot
    pub token: String,
    /// Cumulative uptime seconds (across boots) when last used
    pub last_used_s: u32,
}

pub fn encode_sessions(s: &[Session; SESSIONS]) -> Vec<u8> {
    let mut out = Vec::with_capacity(SESSIONS * SESSION_REC);
    for x in s {
        put_str(&mut out, &x.token, TOKEN_LEN + 1);
        out.extend_from_slice(&[0, 0, 0]);
        out.extend_from_slice(&x.last_used_s.to_le_bytes());
    }
    out
}

pub fn decode_sessions(b: &[u8]) -> Option<[Session; SESSIONS]> {
    if b.len() != SESSIONS * SESSION_REC {
        return None;
    }
    let mut out: [Session; SESSIONS] = Default::default();
    for (o, r) in out.iter_mut().zip(b.chunks_exact(SESSION_REC)) {
        o.token = get_str(&r[..TOKEN_LEN + 1]);
        o.last_used_s = u32::from_le_bytes(r[36..40].try_into().unwrap());
    }
    Some(out)
}

pub const KEYS_VERSION: u8 = 1;
pub const KEYS_MAX: usize = 4;
pub const KEY_LABEL_MAX: usize = 31;
const KEY_REC: usize = 72;

/// API key for another controller. Only the SHA-256 of the key is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApiKey {
    pub label: String,
    pub hash: [u8; 32],
    /// Cumulative uptime seconds (across boots) when created / last used (0 = never used)
    pub created_s: u32,
    pub used_s: u32,
}

impl ApiKey {
    /// Short public id: the first 4 bytes of the hash as hex (does not reveal the key).
    pub fn id(&self) -> String {
        self.hash[..4].iter().map(|b| format!("{b:02x}")).collect()
    }
}

pub fn encode_keys(keys: &[ApiKey]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + keys.len() * KEY_REC);
    out.push(KEYS_VERSION);
    for k in keys.iter().take(KEYS_MAX) {
        put_str(&mut out, &k.label, KEY_LABEL_MAX + 1);
        out.extend_from_slice(&k.hash);
        out.extend_from_slice(&k.created_s.to_le_bytes());
        out.extend_from_slice(&k.used_s.to_le_bytes());
    }
    out
}

pub fn decode_keys(b: &[u8]) -> Option<Vec<ApiKey>> {
    let (&ver, rest) = b.split_first()?;
    if ver != KEYS_VERSION || rest.len() % KEY_REC != 0 || rest.len() / KEY_REC > KEYS_MAX {
        return None;
    }
    Some(
        rest.chunks_exact(KEY_REC)
            .map(|r| ApiKey {
                label: get_str(&r[..32]),
                hash: r[32..64].try_into().unwrap(),
                created_s: u32::from_le_bytes(r[64..68].try_into().unwrap()),
                used_s: u32::from_le_bytes(r[68..72].try_into().unwrap()),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn hidden_roundtrip() {
        let mut a = Device::new([1; 8], 0x1234);
        a.hidden = 0x0103;
        let b = Device::new([2; 8], 0x2345);
        let blob = encode_hidden(&[a, b]);
        assert_eq!(blob.len(), 10);
        assert_eq!(decode_hidden(&blob).unwrap(), vec![([1; 8], 0x0103)]);
        assert_eq!(decode_hidden(&[]).unwrap(), vec![]);
        assert!(decode_hidden(&blob[..9]).is_none());
    }

    #[test]
    fn wpos_roundtrip() {
        let mut a = Device::new([1; 8], 0x1234);
        a.wpos = Some(3);
        let b = Device::new([2; 8], 0x2345);
        let blob = encode_wpos(&[a, b]);
        assert_eq!(blob.len(), 9);
        assert_eq!(decode_wpos(&blob).unwrap(), vec![([1; 8], 3)]);
        assert!(decode_wpos(&blob[..8]).is_none());
    }

    #[test]
    fn last_roundtrip() {
        let mut a = Device::new([1; 8], 0x1234);
        a.temp_c100 = Some(-523);
        a.saved = Last { temp_c100: Some(100), hum_c100: Some(5500), ..Default::default() }; // live wins, the rest is kept
        let b = Device::new([2; 8], 0x2345); // nothing known: not stored
        let mut c = Device::new([3; 8], 0x3456);
        c.zone_type = Some(0x0015); // contact
        c.zone_status = Some(0);
        let mut m = Device::new([4; 8], 0x4567);
        m.zone_type = Some(0x000D); // motion: state not stored
        m.zone_status = Some(1);
        let blob = encode_last(&[a, b, c, m]);
        assert_eq!(blob.len(), 2 * 17);
        assert_eq!(
            decode_last(&blob).unwrap(),
            vec![
                ([1; 8], Last { temp_c100: Some(-523), hum_c100: Some(5500), ..Default::default() }),
                ([3; 8], Last { zone_status: Some(0), ..Default::default() }),
            ]
        );
        assert!(decode_last(&blob[..16]).is_none());
    }

    #[test]
    fn keys_roundtrip() {
        let k = |n: u8| ApiKey { label: format!("Bảng {n}"), hash: [n; 32], created_s: 100 + n as u32, used_s: n as u32 };
        let keys = vec![k(1), k(2)];
        let b = encode_keys(&keys);
        assert_eq!(b.len(), 1 + 2 * 72);
        assert_eq!(decode_keys(&b).unwrap(), keys);
        assert_eq!(keys[0].id(), "01010101");
        assert_eq!(decode_keys(&encode_keys(&[])).unwrap(), vec![]);
        assert!(decode_keys(&b[..b.len() - 1]).is_none());
        assert!(decode_keys(&[2]).is_none());
        assert!(decode_keys(&[]).is_none());
    }

    use super::*;
    use crate::device::CL_ONOFF;

    #[test]
    fn devs_layout_matches_c() {
        let mut d = Device::new([1, 2, 3, 4, 5, 6, 7, 8], 0x1DD1);
        // Non-ASCII name on purpose: checks multi-byte UTF-8 is stored byte-for-byte
        d.name = "Phòng khách".into();
        d.manufacturer = "_TZ3000_nkkl7uzv".into();
        d.model = "TS0207".into();
        d.power_source = 4;
        d.dev_type = DevType::Router;
        d.interviewed = true;
        let b = encode_devs(&[d.clone()]);
        assert_eq!(b.len(), DEV_REC);
        assert_eq!(&b[8..10], &[0xD1, 0x1D]);
        assert_eq!(&b[10..10 + d.name.len()], d.name.as_bytes());
        assert_eq!(b[42], b'_');
        assert_eq!(b[75], b'T');
        assert_eq!(&b[108..], &[4, 1, 1]);
        let back = decode_devs(&b).unwrap();
        assert_eq!(back[0].name, d.name);
        assert_eq!(back[0].model, "TS0207");
        assert_eq!(back[0].dev_type, DevType::Router);
        assert!(back[0].interviewed);
        assert_eq!(back[0].parent, crate::device::NO_ADDR);
        assert!(decode_devs(&b[..110]).is_none());
    }

    #[test]
    fn long_strings_are_cut() {
        let mut d = Device::new([0; 8], 1);
        d.model = "x".repeat(50);
        let b = encode_devs(&[d]);
        assert_eq!(b.len(), DEV_REC);
        assert_eq!(decode_devs(&b).unwrap()[0].model.len(), 32);
    }

    #[test]
    fn eps_roundtrip() {
        let mut d = Device::new([7; 8], 2);
        let mut e = Ep::new(1);
        e.set_clusters(&[0, CL_ONOFF], &[0x19]);
        d.eps = vec![e, Ep::new(2)];
        d.eps_done = true;
        let other = Device::new([8; 8], 3); // endpoints not interviewed yet: not stored
        let b = encode_eps(&[d.clone(), other]);
        assert_eq!(b.len(), EPS_REC);
        assert_eq!(&b[9..13], &[1, 2, 1, 0]);
        assert_eq!(&b[13..15], &[0, 0]);
        assert_eq!(&b[15..17], &[6, 0]);
        let back = decode_eps(&b).unwrap();
        assert_eq!(back[0].0, [7; 8]);
        assert_eq!(back[0].1, d.eps);
    }

    #[test]
    fn sessions_roundtrip() {
        let mut s: [Session; SESSIONS] = Default::default();
        s[1] = Session { token: "0123456789abcdef0123456789abcdef".into(), last_used_s: 123456 };
        let b = encode_sessions(&s);
        assert_eq!(b.len(), 160);
        assert_eq!(b[40], b'0');
        assert_eq!(b[72], 0);
        assert_eq!(&b[76..80], &123456u32.to_le_bytes());
        assert_eq!(decode_sessions(&b).unwrap(), s);
    }
}
