//! Pure logic of the Zigbee gateway; does not call ESP-IDF or any C library.
//!
//! Used by the firmware (`firmware-rs`); tests run on the host with `cargo test` in this directory.

pub mod api;
pub mod basic;
pub mod channel;
pub mod devcfg;
pub mod device;
pub mod dns;
pub mod dht;
pub mod dust;
pub mod fan;
pub mod gas;
pub mod eui64;
pub mod ias;
pub mod ir;
pub mod led;
pub mod pairing;
pub mod relay;
pub mod remote;
pub mod store;
pub mod wdev;
pub mod zcl;

/// LQI measured by the gateway itself: the ESP32-C6 uses a very low scale (≈ RSSI + 97, only ~30 even at close range), so it
/// cannot be compared with the LQI reported by Tuya routers (~110–150 at close range). Map onto the same 0–255 scale by RSSI:
/// -100 dBm (audibility threshold) is 0, -50 dBm and above is 255. UI thresholds: >= 120 (≈ -76 dBm) strong, >= 60 (≈ -88 dBm) medium.
/// None = nothing measured yet: a sleeping battery device's neighbor entry often has RSSI 127 and raw LQI 0 until its next
/// frame, which would otherwise read as a very weak link even when it sits next to the gateway.
pub fn gw_lqi(rssi: i8, raw_lqi: u8) -> Option<u8> {
    let r: i32 = if rssi < 0 && rssi > -128 {
        rssi as i32
    } else if raw_lqi > 0 {
        raw_lqi as i32 - 97
    } else {
        return None;
    };
    Some(((r + 100) * 255 / 50).clamp(0, 255) as u8)
}

/// Reason for the last boot, as shown in the UI (codes follow esp_reset_reason_t).
pub fn reset_reason_str(code: u32) -> &'static str {
    match code {
        1 => "Power on",
        3 => "Software restart",
        4 => "Crash",
        5 | 6 | 7 => "Watchdog",
        8 => "Wake from deep sleep",
        9 => "Brownout",
        2 => "Reset button",
        11 => "USB",
        _ => "Other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lqi_from_rssi() {
        assert_eq!(gw_lqi(-100, 0), Some(0));
        assert_eq!(gw_lqi(-50, 0), Some(255));
        assert_eq!(gw_lqi(-40, 0), Some(255));
        assert_eq!(gw_lqi(-76, 0), Some(122));
        assert_eq!(gw_lqi(-88, 0), Some(61));
        // No RSSI: derive from the chip's raw LQI (≈ RSSI + 97)
        assert_eq!(gw_lqi(127, 21), gw_lqi(-76, 0));
        assert_eq!(gw_lqi(-128, 21), gw_lqi(-76, 0));
        // Neither measured (sleeping device, no frame yet): unknown, not "very weak"
        assert_eq!(gw_lqi(127, 0), None);
        assert_eq!(gw_lqi(-128, 0), None);
    }
}
