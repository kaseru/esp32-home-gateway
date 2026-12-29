//! Plantower PMS7003 fine dust sensor on serial port 1: it sends a message about every second, averaged over 10 s.

use esp_idf_svc::sys;
use zgw_core::dust;

const PORT: sys::uart_port_t = 1;
const WINDOW_MS: u64 = 10_000;
/// The fan needs 30 s after power-on for stable values: messages of the first 20 s are dropped
const WARMUP_MS: u64 = 20_000;

pub struct Pms {
    pin: u8,
    msgs: dust::Pms,
    /// Start of the averaging window; in the future while warming up
    since: u64,
    sum: [u32; 3],
    count: u32,
    /// PM1.0, PM2.5 and PM10 in whole µg/m³; None until the first window ends, or when no valid message comes
    pub value: Option<[f32; 3]>,
}

impl Pms {
    pub fn new(pin: u8) -> Self {
        let cfg = sys::uart_config_t {
            baud_rate: 9600,
            data_bits: sys::uart_word_length_t_UART_DATA_8_BITS,
            parity: sys::uart_parity_t_UART_PARITY_DISABLE,
            stop_bits: sys::uart_stop_bits_t_UART_STOP_BITS_1,
            ..Default::default() // clock source 0 is replaced by the default one
        };
        // Receive only: the sensor sends by itself
        let e = unsafe {
            [
                sys::uart_driver_install(PORT, 1024, 0, 0, std::ptr::null_mut(), 0),
                sys::uart_param_config(PORT, &cfg),
                sys::uart_set_pin(PORT, -1, pin as i32, -1, -1),
            ]
        };
        if e != [sys::ESP_OK; 3] {
            log::warn!(target: "DUST", "No serial port on GPIO {pin}: {e:?}");
        }
        Self { pin, msgs: Default::default(), since: crate::now_ms() + WARMUP_MS, sum: [0; 3], count: 0, value: None }
    }

    /// True when a new window changed the reading.
    pub fn poll(&mut self, now: u64) -> bool {
        let mut buf = [0u8; 64];
        loop {
            let n = unsafe { sys::uart_read_bytes(PORT, buf.as_mut_ptr() as *mut _, buf.len() as u32, 0) };
            if n <= 0 {
                break;
            }
            for &b in &buf[..n as usize] {
                if let Some(v) = self.msgs.feed(b).filter(|_| now >= self.since) {
                    for (s, v) in self.sum.iter_mut().zip(v) {
                        *s += v as u32;
                    }
                    self.count += 1;
                }
            }
        }
        if now < self.since + WINDOW_MS {
            return false;
        }
        let v = (self.count > 0).then(|| self.sum.map(|s| (s as f32 / self.count as f32).round()));
        (self.since, self.sum, self.count) = (now, [0; 3], 0);
        let changed = v != self.value;
        if changed {
            match v {
                Some([a, b, c]) => log::info!(target: "DUST", "PM1.0 {a}, PM2.5 {b}, PM10 {c} µg/m³ on GPIO {}", self.pin),
                None => log::warn!(target: "DUST", "No valid signal from the dust sensor on GPIO {}", self.pin),
            }
        }
        self.value = v;
        changed
    }
}
