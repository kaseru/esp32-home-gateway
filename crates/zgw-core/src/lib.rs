//! Logic thuần của gateway Zigbee, không gọi ESP-IDF hay thư viện C nào.
//!
//! Firmware (`firmware-rs`) dùng crate này; test chạy trên máy tính bằng `cargo test` trong thư mục này.

pub mod device;
pub mod dns;
pub mod eui64;
pub mod store;
pub mod zcl;

/// LQI do chính gateway đo: chip ESP32-C6 cho thang rất thấp (≈ RSSI + 97, sát nhau cũng chỉ ~30) nên không so được
/// với LQI router Tuya báo về (sát nhau ~110–150). Quy về cùng thang 0–255 theo RSSI: -100 dBm (ngưỡng nghe được)
/// là 0, -50 dBm trở lên là 255. Mốc giao diện: >= 120 (≈ -76 dBm) mạnh, >= 60 (≈ -88 dBm) trung bình.
pub fn gw_lqi(rssi: i8, raw_lqi: u8) -> u8 {
    let r: i32 = if rssi < 0 && rssi > -128 { rssi as i32 } else { raw_lqi as i32 - 97 };
    ((r + 100) * 255 / 50).clamp(0, 255) as u8
}

/// Lý do khởi động gần nhất, bằng tiếng Việt (mã theo esp_reset_reason_t).
pub fn reset_reason_str(code: u32) -> &'static str {
    match code {
        1 => "Cắm điện",
        3 => "Khởi động lại bằng lệnh",
        4 => "Lỗi crash",
        5 | 6 | 7 => "Watchdog (treo)",
        8 => "Thức dậy từ ngủ sâu",
        9 => "Sụt nguồn",
        2 => "Nút reset",
        11 => "Cổng USB",
        _ => "Khác",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lqi_from_rssi() {
        assert_eq!(gw_lqi(-100, 0), 0);
        assert_eq!(gw_lqi(-50, 0), 255);
        assert_eq!(gw_lqi(-40, 0), 255);
        assert_eq!(gw_lqi(-76, 0), 122);
        assert_eq!(gw_lqi(-88, 0), 61);
        // Không có RSSI: suy từ LQI thô của chip (≈ RSSI + 97)
        assert_eq!(gw_lqi(0, 21), gw_lqi(-76, 0));
        // RSSI -128 = không đo được: tính theo LQI thô giống bản C
        assert_eq!(gw_lqi(-128, 0), 15);
    }
}
