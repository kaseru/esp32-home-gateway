//! IEEE address (EUI-64). Zigbee stores it little-endian; the display string puts the high byte first, e.g. "a4:c1:38:..".

pub fn format(le: &[u8; 8]) -> String {
    let mut s = String::with_capacity(23);
    for (i, b) in le.iter().rev().enumerate() {
        if i > 0 {
            s.push(':');
        }
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Parse "aa:bb:..:hh" (8 bytes, high byte first) into a little-endian array.
pub fn parse(s: &str) -> Option<[u8; 8]> {
    let mut out = [0u8; 8];
    let mut n = 0;
    for part in s.split(':') {
        if n >= 8 || part.is_empty() || part.len() > 2 {
            return None;
        }
        out[7 - n] = u8::from_str_radix(part, 16).ok()?;
        n += 1;
    }
    (n == 8).then_some(out)
}

pub fn is_zero(le: &[u8; 8]) -> bool {
    le.iter().all(|&b| b == 0)
}

/// A real device address: not all zeros and not all 0xFF (what routers report when they do not know it).
pub fn is_valid(le: &[u8; 8]) -> bool {
    !is_zero(le) && le != &[0xFF; 8]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let le = [0x6d, 0x29, 0xde, 0x17, 0x46, 0x54, 0xc1, 0xa4];
        let s = format(&le);
        assert_eq!(s, "a4:c1:54:46:17:de:29:6d");
        assert_eq!(parse(&s), Some(le));
    }

    #[test]
    fn rejects_bad() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("a4:c1:54:46:17:de:29"), None);
        assert_eq!(parse("a4:c1:54:46:17:de:29:6d:00"), None);
        assert_eq!(parse("zz:c1:54:46:17:de:29:6d"), None);
        assert_eq!(parse("a4c:1:54:46:17:de:29:6d"), None);
    }
}
