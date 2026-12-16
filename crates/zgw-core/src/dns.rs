//! DNS for the setup WiFi: answers every domain with the gateway IP so phones open the setup page automatically.

/// Turn the DNS query in `buf[..len]` into a reply (overwritten in place). A-record queries are answered with `ip`,
/// other queries get an empty answer. Returns the reply length, or None if it is not a valid query.
pub fn build_reply(buf: &mut [u8], len: usize, ip: [u8; 4]) -> Option<usize> {
    let len = len.min(buf.len());
    if len < 12 || buf[2] & 0x80 != 0 {
        return None; // not a query
    }
    let qdcount = u16::from_be_bytes([buf[4], buf[5]]);
    if qdcount < 1 {
        return None;
    }
    // Skip the domain name in the question
    let mut p = 12;
    while p < len && buf[p] != 0 {
        if buf[p] & 0xC0 == 0xC0 {
            p += 1;
            break;
        }
        p += buf[p] as usize + 1;
    }
    p += 1;
    if p + 4 > len {
        return None;
    }
    let qtype = u16::from_be_bytes([buf[p], buf[p + 1]]);
    let qend = p + 4;

    buf[2] = 0x84 | (buf[2] & 0x01); // QR=1, AA=1, keep RD
    buf[3] = 0x80; // RA=1, RCODE=0
    buf[4..6].copy_from_slice(&[0, 1]); // 1 question
    buf[8..12].fill(0);
    if qtype != 1 {
        buf[6..8].fill(0); // only answer A, other types get an empty answer
        return Some(qend);
    }
    let ans = [0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, ip[0], ip[1], ip[2], ip[3]];
    if qend + ans.len() > buf.len() {
        return None;
    }
    buf[6..8].copy_from_slice(&[0, 1]); // 1 answer
    buf[qend..qend + ans.len()].copy_from_slice(&ans);
    Some(qend + ans.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(name: &[&str], qtype: u16) -> Vec<u8> {
        let mut q = vec![0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0];
        for part in name {
            q.push(part.len() as u8);
            q.extend_from_slice(part.as_bytes());
        }
        q.push(0);
        q.extend_from_slice(&qtype.to_be_bytes());
        q.extend_from_slice(&[0, 1]);
        q
    }

    #[test]
    fn answers_a_record() {
        let q = query(&["connectivitycheck", "gstatic", "com"], 1);
        let mut buf = [0u8; 512];
        buf[..q.len()].copy_from_slice(&q);
        let n = build_reply(&mut buf, q.len(), [192, 168, 4, 1]).unwrap();
        assert_eq!(n, q.len() + 16);
        assert_eq!(&buf[0..2], &[0x12, 0x34]);
        assert_eq!(buf[2], 0x85); // QR, AA, RD
        assert_eq!(&buf[6..8], &[0, 1]);
        assert_eq!(&buf[n - 4..n], &[192, 168, 4, 1]);
    }

    #[test]
    fn empty_answer_for_aaaa() {
        let q = query(&["example", "com"], 28);
        let mut buf = [0u8; 512];
        buf[..q.len()].copy_from_slice(&q);
        assert_eq!(build_reply(&mut buf, q.len(), [192, 168, 4, 1]), Some(q.len()));
        assert_eq!(&buf[6..8], &[0, 0]);
    }

    #[test]
    fn ignores_responses_and_garbage() {
        let mut q = query(&["a"], 1);
        q[2] |= 0x80;
        let n = q.len();
        assert_eq!(build_reply(&mut q, n, [1, 2, 3, 4]), None);
        let mut short = [0u8; 8];
        assert_eq!(build_reply(&mut short, 8, [1, 2, 3, 4]), None);
        let mut trunc = query(&["abc"], 1);
        trunc.truncate(15);
        let n = trunc.len();
        assert_eq!(build_reply(&mut trunc, n, [1, 2, 3, 4]), None);
    }
}
