//! Plantower PMS7003 fine dust sensor on serial port 1. When it measures and rests: zgw_core::dust::PmsCtl.

use esp_idf_svc::sys;
use zgw_core::dust::{PmsCtl, PMS_SLEEP};

const PORT: sys::uart_port_t = 1;

pub struct Pms {
    pin: u8,
    pub ctl: PmsCtl,
}

impl Pms {
    /// `tx`: GPIO wired to the sensor's RX, if any
    pub fn new(pin: u8, tx: Option<u8>) -> Self {
        let cfg = sys::uart_config_t {
            baud_rate: 9600,
            data_bits: sys::uart_word_length_t_UART_DATA_8_BITS,
            parity: sys::uart_parity_t_UART_PARITY_DISABLE,
            stop_bits: sys::uart_stop_bits_t_UART_STOP_BITS_1,
            ..Default::default() // clock source 0 is replaced by the default one
        };
        let e = unsafe {
            [
                sys::uart_driver_install(PORT, 1024, 0, 0, std::ptr::null_mut(), 0),
                sys::uart_param_config(PORT, &cfg),
                sys::uart_set_pin(PORT, tx.map_or(-1, i32::from), pin as i32, -1, -1),
            ]
        };
        if e != [sys::ESP_OK; 3] {
            log::warn!(target: "DUST", "No serial port on GPIO {pin}: {e:?}");
        }
        Self { pin, ctl: PmsCtl::new(crate::now_ms(), tx.is_some()) }
    }

    /// True when the reading or the mode changed.
    pub fn poll(&mut self, now: u64) -> bool {
        let mut buf = [0u8; 256];
        let n = unsafe { sys::uart_read_bytes(PORT, buf.as_mut_ptr() as *mut _, buf.len() as u32, 0) };
        let (value, deaf) = (self.ctl.value, self.ctl.deaf);
        let changed = self.ctl.poll(now, &buf[..n.max(0) as usize]);
        if let Some(c) = self.ctl.send.take() {
            log::info!(target: "DUST", "Telling the dust sensor to {}", if c == PMS_SLEEP { "sleep" } else { "wake up" });
            unsafe { sys::uart_write_bytes(PORT, c.as_ptr() as *const _, c.len()) };
        }
        if self.ctl.deaf && !deaf {
            log::warn!(target: "DUST", "The dust sensor does not sleep: is its RX wired? Measuring all the time");
        }
        if self.ctl.value != value {
            match self.ctl.value {
                Some([a, b, c]) => log::info!(target: "DUST", "PM1.0 {a}, PM2.5 {b}, PM10 {c} µg/m³ on GPIO {}", self.pin),
                None => log::warn!(target: "DUST", "No valid signal from the dust sensor on GPIO {}", self.pin),
            }
        }
        changed
    }
}
