//! Hardware status of the board, sent to the gateway with each heartbeat.

use esp_idf_svc::sys;
use log::warn;
use zgw_core::wdev::Hw;

pub struct Sensor(sys::temperature_sensor_handle_t);

impl Sensor {
    pub fn new() -> Self {
        let mut h: sys::temperature_sensor_handle_t = std::ptr::null_mut();
        // 20–100 °C: with WiFi always on the chip is warm, and overheating is what matters here
        let cfg = sys::temperature_sensor_config_t { range_min: 20, range_max: 100, ..Default::default() };
        let ok = unsafe { sys::temperature_sensor_install(&cfg, &mut h) } == sys::ESP_OK
            && unsafe { sys::temperature_sensor_enable(h) } == sys::ESP_OK;
        if !ok {
            warn!(target: "HW", "Could not enable the chip temperature sensor");
            h = std::ptr::null_mut();
        }
        Self(h)
    }

    pub fn read(&self) -> Hw {
        let mut t = 0f32;
        let temp = (!self.0.is_null() && unsafe { sys::temperature_sensor_get_celsius(self.0, &mut t) } == sys::ESP_OK).then_some(t);
        let mut ap = sys::wifi_ap_record_t::default();
        let rssi = (unsafe { sys::esp_wifi_sta_get_ap_info(&mut ap) } == sys::ESP_OK).then_some(ap.rssi);
        Hw {
            temp,
            rssi,
            up: Some((crate::now_ms() / 1000) as u32),
            heap: Some(unsafe { sys::heap_caps_get_free_size(sys::MALLOC_CAP_INTERNAL) } as u32),
            heap_total: Some(unsafe { sys::heap_caps_get_total_size(sys::MALLOC_CAP_INTERNAL) } as u32),
            reset: Some(zgw_core::reset_reason_str(unsafe { sys::esp_reset_reason() } as u32).to_string()),
        }
    }
}
