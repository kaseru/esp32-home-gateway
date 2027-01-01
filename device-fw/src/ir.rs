//! Infrared sender (LED module) on a GPIO. The codes are in zgw_core::ir.

use esp_idf_svc::sys;
use zgw_core::ir::{IrKey, CARRIER_HZ};

pub struct Ir {
    ch: sys::rmt_channel_handle_t,
    enc: sys::rmt_encoder_handle_t,
}

impl Ir {
    /// None: the pulse generator could not start
    pub fn new(pin: u8) -> Option<Self> {
        let mut s = Self { ch: std::ptr::null_mut(), enc: std::ptr::null_mut() };
        let c = sys::rmt_tx_channel_config_t {
            gpio_num: pin as i32,
            clk_src: sys::soc_periph_rmt_clk_src_t_RMT_CLK_SRC_DEFAULT,
            resolution_hz: 1_000_000, // µs
            mem_block_symbols: 48,
            trans_queue_depth: 1,
            ..Default::default()
        };
        // Half on and the strongest pin drive, for range: weak light made the purifier miss presses
        let carrier = sys::rmt_carrier_config_t { frequency_hz: CARRIER_HZ, duty_cycle: 0.5, ..Default::default() };
        let e = unsafe {
            [
                sys::rmt_new_tx_channel(&c, &mut s.ch),
                sys::rmt_apply_carrier(s.ch, &carrier),
                sys::rmt_new_copy_encoder(&sys::rmt_copy_encoder_config_t::default(), &mut s.enc),
                sys::rmt_enable(s.ch),
                sys::gpio_set_drive_capability(pin as i32, sys::gpio_drive_cap_t_GPIO_DRIVE_CAP_3),
            ]
        };
        if e != [sys::ESP_OK; 5] {
            log::warn!(target: "IR", "No infrared on GPIO {pin}: {e:?}");
            return None;
        }
        Some(s)
    }

    /// Send the signal of a button and wait for its end, about 0.2 s. False when it did not go out.
    pub fn send(&self, key: IrKey) -> bool {
        // Duration in the low 15 bits, level in the top one: light on, then off
        let data: Vec<u32> = key.pulses().iter().map(|&(on, off)| 0x8000 | on as u32 | (off as u32) << 16).collect();
        let cfg = sys::rmt_transmit_config_t::default();
        let e = unsafe {
            [
                sys::rmt_transmit(self.ch, self.enc, data.as_ptr() as *const _, data.len() * 4, &cfg),
                sys::rmt_tx_wait_all_done(self.ch, -1),
            ]
        };
        log::info!(target: "IR", "Sent {}: {}", key.as_str(), if e == [sys::ESP_OK; 2] { "ok" } else { "failed" });
        e == [sys::ESP_OK; 2]
    }
}
