//! Pick a Zigbee channel that stays clear of nearby WiFi networks.
//!
//! Zigbee and 2.4 GHz WiFi share the same band. A WiFi channel is ~20 MHz wide, a Zigbee channel only 2 MHz, so a
//! Zigbee channel sitting inside a busy WiFi channel loses packets. We score each candidate Zigbee channel by the
//! WiFi power that falls on it (from a WiFi scan) and move only when another channel is clearly quieter.

/// Channels tried, in order of preference on a tie. These four sit between the common WiFi channels 1/6/11 and are
/// supported by all Zigbee devices (26 is avoided: some devices transmit weaker or not at all there).
pub const CANDIDATES: [u8; 4] = [15, 20, 25, 11];

/// Switch only if the best channel has this many times less WiFi power than the current one (10 dB).
const SWITCH_RATIO: f64 = 10.0;
/// Networks weaker than this on the current channel are not worth a channel change.
const MIN_RSSI: f64 = -85.0;

pub fn zigbee_mhz(ch: u8) -> i32 {
    2405 + 5 * (ch as i32 - 11)
}

pub fn wifi_mhz(ch: u8) -> i32 {
    if ch == 14 { 2484 } else { 2407 + 5 * ch as i32 }
}

/// Share of a WiFi network's power that lands on a Zigbee channel, by the distance between their centre frequencies.
/// The WiFi signal fills about ±9 MHz around its centre; just outside that a little still leaks (about -20 dB).
fn overlap(df_mhz: i32) -> f64 {
    match df_mhz.abs() {
        0..=IN_BAND_MHZ => 1.0,
        10..=12 => 0.01,
        _ => 0.0,
    }
}

const IN_BAND_MHZ: i32 = 9;

/// True if a network at least as strong as -85 dBm sits right on top of Zigbee channel `zb`.
fn in_band(zb: u8, aps: &[(u8, i8)]) -> bool {
    aps.iter().any(|&(ch, rssi)| {
        (1..=14).contains(&ch) && rssi as f64 >= MIN_RSSI && (zigbee_mhz(zb) - wifi_mhz(ch)).abs() <= IN_BAND_MHZ
    })
}

/// WiFi power (mW, summed over networks) falling on Zigbee channel `zb`. `aps` = (WiFi channel, RSSI dBm).
pub fn wifi_load(zb: u8, aps: &[(u8, i8)]) -> f64 {
    aps.iter()
        .filter(|(ch, _)| (1..=14).contains(ch))
        .map(|&(ch, rssi)| 10f64.powf(rssi as f64 / 10.0) * overlap(zigbee_mhz(zb) - wifi_mhz(ch)))
        .sum()
}

/// Quietest candidate channel.
pub fn best(aps: &[(u8, i8)]) -> u8 {
    let mut best = CANDIDATES[0];
    for &c in &CANDIDATES[1..] {
        if wifi_load(c, aps) < wifi_load(best, aps) {
            best = c;
        }
    }
    best
}

/// Channel to move to, or None to stay. Moving the network has a cost (sleepy devices may need a while to follow),
/// so only move when a real WiFi network sits right on the current channel and the best one is at least 10 dB quieter.
pub fn should_move(current: u8, aps: &[(u8, i8)]) -> Option<u8> {
    if !in_band(current, aps) {
        return None;
    }
    let b = best(aps);
    (b != current && wifi_load(b, aps) * SWITCH_RATIO <= wifi_load(current, aps)).then_some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frequencies() {
        assert_eq!(zigbee_mhz(11), 2405);
        assert_eq!(zigbee_mhz(15), 2425);
        assert_eq!(zigbee_mhz(26), 2480);
        assert_eq!(wifi_mhz(1), 2412);
        assert_eq!(wifi_mhz(3), 2422);
        assert_eq!(wifi_mhz(14), 2484);
    }

    #[test]
    fn wifi_3_pushes_off_15() {
        // The real case: home router on WiFi channel 3 at -46 dBm, Zigbee on 15
        let aps = [(3, -46)];
        assert!(wifi_load(15, &aps) > 0.0);
        assert_eq!(wifi_load(20, &aps), 0.0);
        assert_eq!(should_move(15, &aps), Some(20));
    }

    #[test]
    fn standard_wifi_channels_keep_15() {
        let aps = [(1, -40), (6, -55), (11, -60)];
        assert!(!in_band(15, &aps));
        assert_eq!(should_move(15, &aps), None);
    }

    #[test]
    fn weak_networks_are_ignored() {
        assert_eq!(should_move(15, &[(3, -92)]), None);
    }

    #[test]
    fn needs_a_clear_win() {
        // 15 and 20 both busy at similar strength: not worth moving
        let aps = [(1, -50), (3, -50), (8, -52), (13, -50)];
        assert_eq!(should_move(15, &aps), None);
    }

    #[test]
    fn picks_quietest() {
        let aps = [(3, -50), (9, -45), (13, -70)];
        assert_eq!(best(&aps), 11);
        assert_eq!(best(&[]), 15);
    }
}
