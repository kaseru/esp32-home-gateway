//! DHT11 temperature / humidity sensor: decodes the 40 bits of one answer.

/// A high pulse longer than this is a 1 (0: 26–28 µs, 1: 70 µs)
const ONE_US: u32 = 48;

/// (°C, % RH) from the lengths of the 40 high pulses in µs; None when the checksum or the values are wrong.
pub fn dht11_reading(high_us: &[u32; 40]) -> Option<(f32, f32)> {
    let mut d = [0u8; 5];
    for (i, &h) in high_us.iter().enumerate() {
        d[i / 8] = d[i / 8] << 1 | (h > ONE_US) as u8;
    }
    let sum = d[..4].iter().fold(0u8, |a, &b| a.wrapping_add(b));
    // All zero passes the checksum but is a line stuck low, not a reading
    if sum != d[4] || d == [0; 5] {
        return None;
    }
    let hum = d[0] as f32 + d[1] as f32 / 10.0;
    let t = d[2] as f32 + (d[3] & 0x7F) as f32 / 10.0;
    let t = if d[3] & 0x80 != 0 { -t } else { t };
    (hum <= 100.0 && (-25.0..=65.0).contains(&t)).then_some((t, hum))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pulses(d: [u8; 5]) -> [u32; 40] {
        std::array::from_fn(|i| if d[i / 8] >> (7 - i % 8) & 1 == 1 { 70 } else { 26 })
    }

    #[test]
    fn readings() {
        // Read from a real sensor
        assert_eq!(dht11_reading(&pulses([46, 7, 22, 9, 84])), Some((22.9, 46.7)));
        assert_eq!(dht11_reading(&pulses([40, 0, 3, 0x85, 176])), Some((-3.5, 40.0)));
    }

    #[test]
    fn bad_answers() {
        assert_eq!(dht11_reading(&pulses([46, 7, 22, 9, 85])), None);
        assert_eq!(dht11_reading(&[26; 40]), None);
        assert_eq!(dht11_reading(&[70; 40]), None);
        assert_eq!(dht11_reading(&pulses([120, 0, 22, 0, 142])), None);
    }
}
