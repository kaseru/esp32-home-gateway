//! HTTP Basic login of the Wi-Fi boards' setup page: only the password counts, any user name is accepted.

fn base64(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for c in s.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The `Authorization` header carries this password. An empty password never matches.
pub fn password_ok(header: &str, want: &str) -> bool {
    let Some((scheme, data)) = header.trim().split_once(' ') else { return false };
    if want.is_empty() || !scheme.eq_ignore_ascii_case("basic") {
        return false;
    }
    let Some(b) = base64(data.trim()) else { return false };
    let Some(i) = b.iter().position(|&c| c == b':') else { return false };
    let got = &b[i + 1..];
    // Same time for every wrong password of the right length
    got.len() == want.len() && got.iter().zip(want.bytes()).fold(0, |a, (x, y)| a | (x ^ y)) == 0
}

/// A form post comes from the page itself, not from another web site using the browser's saved login.
pub fn same_origin(origin: Option<&str>, host: Option<&str>) -> bool {
    match origin {
        None => true, // not a browser
        Some(o) => o.strip_prefix("http://").is_some_and(|o| Some(o) == host),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords() {
        // "admin:open sesame", ":a:b" (no user name, colon in the password)
        assert!(password_ok("Basic YWRtaW46b3BlbiBzZXNhbWU=", "open sesame"));
        assert!(password_ok("basic OmE6Yg==", "a:b"));
        assert!(!password_ok("Basic YWRtaW46b3BlbiBzZXNhbWU=", "open sesamf"));
        assert!(!password_ok("Basic YWRtaW46b3BlbiBzZXNhbWU=", "open"));
        assert!(!password_ok("Basic YWRtaW46", ""));
        assert!(!password_ok("Bearer YWRtaW46b3BlbiBzZXNhbWU=", "open sesame"));
        assert!(!password_ok("Basic ???", "open sesame"));
        assert!(!password_ok("", "open sesame"));
    }

    #[test]
    fn origins() {
        assert!(same_origin(None, Some("192.168.1.26")));
        assert!(same_origin(Some("http://192.168.1.26"), Some("192.168.1.26")));
        assert!(!same_origin(Some("https://evil.example"), Some("192.168.1.26")));
        assert!(!same_origin(Some("null"), Some("192.168.1.26")));
    }
}
