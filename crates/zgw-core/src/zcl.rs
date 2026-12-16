//! Decoding of the ZCL payload (without the ZCL header).

/// One attribute read from a Report Attributes / Read Attributes Response frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attr<'a> {
    pub id: u16,
    pub typ: u8,
    pub value: &'a [u8],
}

/// General command (neither cluster-specific nor manufacturer-specific).
pub fn is_general(fc: u8) -> bool {
    fc & 0x07 == 0
}

/// Value length for a ZCL data type. `None` if the type is unknown (stop decoding) or data is missing.
pub fn value_len(typ: u8, p: &[u8]) -> Option<usize> {
    if (0x08..=0x0f).contains(&typ) || (0x18..=0x1f).contains(&typ) || (0x20..=0x2f).contains(&typ) {
        return Some((typ & 0x07) as usize + 1);
    }
    match typ {
        0x10 | 0x30 => Some(1),
        0x31 | 0x38 | 0xe8 | 0xe9 => Some(2),
        0x39 | 0xe0 | 0xe1 | 0xe2 | 0xea => Some(4),
        0x3a | 0xf0 => Some(8),
        0xf1 => Some(16),
        // Octet / character string: first byte is the length, 0xff = no value
        0x41 | 0x42 => p.first().map(|&n| 1 + if n == 0xff { 0 } else { n as usize }),
        0x43 | 0x44 => {
            if p.len() < 2 {
                return None;
            }
            let n = u16::from_le_bytes([p[0], p[1]]);
            Some(2 + if n == 0xffff { 0 } else { n as usize })
        }
        _ => None,
    }
}

/// Decode Report Attributes (0x0A) and Read Attributes Response (0x01). Other frames return empty.
/// Attributes with a read error (non-zero status) are skipped.
pub fn parse_attrs(fc: u8, cmd_id: u8, payload: &[u8]) -> Vec<Attr<'_>> {
    let mut out = Vec::new();
    if fc & 0x03 != 0 || fc & 0x04 != 0 {
        return out; // cluster-specific or manufacturer-specific command
    }
    let is_read_rsp = match cmd_id {
        0x0A => false,
        0x01 => true,
        _ => return out,
    };
    let mut p = payload;
    while p.len() >= 3 {
        let id = u16::from_le_bytes([p[0], p[1]]);
        p = &p[2..];
        if is_read_rsp {
            let status = p[0];
            p = &p[1..];
            if status != 0 {
                continue;
            }
            if p.is_empty() {
                break;
            }
        }
        let typ = p[0];
        p = &p[1..];
        let Some(len) = value_len(typ, p) else { break };
        if len > p.len() {
            break;
        }
        out.push(Attr { id, typ, value: &p[..len] });
        p = &p[len..];
    }
    out
}

/// ZCL character string (first byte is the length) to a String of at most `max` bytes. Drops everything from the first
/// control character onward and trailing spaces (some vendors pad with 0x00 / spaces).
pub fn zcl_string(v: &[u8], max: usize) -> String {
    let Some(&n) = v.first() else { return String::new() };
    let len = if n == 0xff { 0 } else { (n as usize).min(max).min(v.len() - 1) };
    let raw = &v[1..1 + len];
    let end = raw.iter().position(|&b| b < 0x20).unwrap_or(raw.len());
    let s = String::from_utf8_lossy(&raw[..end]);
    s.trim_end_matches(' ').to_string()
}

/// Little-endian unsigned integer (up to 8 bytes).
pub fn le_uint(v: &[u8]) -> u64 {
    v.iter().rev().fold(0u64, |x, &b| (x << 8) | b as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_temperature() {
        // TS0201 report: attribute 0x0000, int16 (0x29), 0x097c = 2428 → 24.28 °C
        let a = parse_attrs(0x18, 0x0A, &[0x00, 0x00, 0x29, 0x7c, 0x09]);
        assert_eq!(a, vec![Attr { id: 0, typ: 0x29, value: &[0x7c, 0x09] }]);
    }

    #[test]
    fn report_two_attrs() {
        // Battery: 0x0021 uint8 = 200 (100 %), 0x0020 uint8 = 30 (3.0 V)
        let a = parse_attrs(0x18, 0x0A, &[0x21, 0x00, 0x20, 0xc8, 0x20, 0x00, 0x20, 0x1e]);
        assert_eq!(a.len(), 2);
        assert_eq!(a[0], Attr { id: 0x21, typ: 0x20, value: &[0xc8] });
        assert_eq!(a[1], Attr { id: 0x20, typ: 0x20, value: &[0x1e] });
    }

    #[test]
    fn read_rsp_skips_failed() {
        // 0x0021 unsupported (0x86), 0x0020 = 29
        let a = parse_attrs(0x18, 0x01, &[0x21, 0x00, 0x86, 0x20, 0x00, 0x00, 0x20, 0x1d]);
        assert_eq!(a, vec![Attr { id: 0x20, typ: 0x20, value: &[0x1d] }]);
    }

    #[test]
    fn rejects_cluster_specific_and_manufacturer() {
        assert!(parse_attrs(0x19, 0x0A, &[0, 0, 0x10, 1]).is_empty());
        assert!(parse_attrs(0x1c, 0x0A, &[0, 0, 0x10, 1]).is_empty());
        assert!(parse_attrs(0x18, 0x0B, &[0, 0, 0x10, 1]).is_empty());
    }

    #[test]
    fn stops_on_unknown_or_short() {
        // Unknown type 0x99: stop, keep what was already read
        let a = parse_attrs(0x18, 0x0A, &[0x00, 0x00, 0x10, 0x01, 0x01, 0x00, 0x99, 0x01]);
        assert_eq!(a.len(), 1);
        // Missing value bytes
        assert!(parse_attrs(0x18, 0x0A, &[0x00, 0x00, 0x21, 0x01]).is_empty());
    }

    #[test]
    fn strings() {
        assert_eq!(value_len(0x42, &[5, b'a']), Some(6));
        assert_eq!(value_len(0x42, &[0xff]), Some(1));
        assert_eq!(value_len(0x42, &[]), None);
        assert_eq!(value_len(0x44, &[3, 0, 1, 2, 3]), Some(5));
        let a = parse_attrs(0x18, 0x01, &[0x05, 0x00, 0x00, 0x42, 0x06, b'T', b'S', b'0', b'2', b'0', b'1']);
        assert_eq!(a[0].value, b"\x06TS0201");
        assert_eq!(zcl_string(a[0].value, 32), "TS0201");
    }

    #[test]
    fn zcl_string_cleanup() {
        assert_eq!(zcl_string(b"\x08_TZ3000_\x00", 32), "_TZ3000_");
        assert_eq!(zcl_string(b"\x06abc\x00xy", 32), "abc");
        assert_eq!(zcl_string(b"\x05ab   ", 32), "ab");
        assert_eq!(zcl_string(b"\xff", 32), "");
        assert_eq!(zcl_string(b"\x0aabc", 32), "abc"); // declared length exceeds available data
        assert_eq!(zcl_string(b"\x04abcd", 2), "ab");
    }

    #[test]
    fn uint48() {
        assert_eq!(le_uint(&[0x10, 0x27, 0, 0, 0, 0]), 10000);
        assert_eq!(value_len(0x25, &[]), Some(6));
    }
}
