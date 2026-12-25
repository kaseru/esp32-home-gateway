//! Winsen ZPH02 fine dust sensor in PWM mode: measures how long its output stays low, averaged over 10 s.

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

use esp_idf_svc::sys;
use zgw_core::dust::zph02_reading;

const WINDOW_MS: u64 = 10_000;

/// Filled by the pin interrupt; times are the low 32 bits of the µs clock
struct Pulses {
    pin: i32,
    /// Start of the current low pulse, 0 = the pin is high
    fell: AtomicU32,
    /// Total low time and count of the finished pulses, both only ever grow (and wrap)
    low_us: AtomicU32,
    count: AtomicU32,
}

unsafe extern "C" fn on_edge(arg: *mut c_void) {
    let p = &*(arg as *const Pulses);
    let now = sys::esp_timer_get_time() as u32;
    if sys::gpio_get_level(p.pin) == 0 {
        p.fell.store(now.max(1), Relaxed);
    } else {
        let fell = p.fell.swap(0, Relaxed);
        if fell != 0 {
            p.low_us.fetch_add(now.wrapping_sub(fell), Relaxed);
            p.count.fetch_add(1, Relaxed);
        }
    }
}

pub struct Dust {
    p: &'static Pulses,
    /// Start of the measuring window, and the counters at that time
    since: u64,
    low0: u32,
    count0: u32,
    /// PM2.5 in whole µg/m³; None until the first window ends, or when the sensor sends no valid pulses
    pub value: Option<f32>,
}

impl Dust {
    pub fn new(pin: u8) -> Self {
        // Lives as long as the program: the interrupt keeps using it
        let p: &'static Pulses = Box::leak(Box::new(Pulses {
            pin: pin as i32,
            fell: AtomicU32::new(0),
            low_us: AtomicU32::new(0),
            count: AtomicU32::new(0),
        }));
        unsafe {
            sys::gpio_reset_pin(p.pin);
            sys::gpio_set_direction(p.pin, sys::gpio_mode_t_GPIO_MODE_INPUT);
            // No pull-up: it would lift the low level of the 5 V divider
            sys::gpio_set_pull_mode(p.pin, sys::gpio_pull_mode_t_GPIO_FLOATING);
            sys::gpio_set_intr_type(p.pin, sys::gpio_int_type_t_GPIO_INTR_ANYEDGE);
            sys::gpio_install_isr_service(0); // already installed (second sensor): harmless error
            let e = sys::gpio_isr_handler_add(p.pin, Some(on_edge), p as *const Pulses as *mut c_void);
            if e != sys::ESP_OK {
                log::warn!(target: "DUST", "No interrupt on GPIO {pin}: {e}");
            }
        }
        Self { p, since: crate::now_ms(), low0: 0, count0: 0, value: None }
    }

    /// True when a new window changed the reading.
    pub fn poll(&mut self, now: u64) -> bool {
        let took = now.saturating_sub(self.since);
        if took < WINDOW_MS {
            return false;
        }
        let (low, count) = (self.p.low_us.load(Relaxed), self.p.count.load(Relaxed));
        let v = zph02_reading(low.wrapping_sub(self.low0), count.wrapping_sub(self.count0), took).map(f32::round);
        (self.since, self.low0, self.count0) = (now, low, count);
        let changed = v != self.value;
        if changed {
            match v {
                Some(x) => log::info!(target: "DUST", "PM2.5 {x} µg/m³ on GPIO {}", self.p.pin),
                None => log::warn!(target: "DUST", "No valid signal from the dust sensor on GPIO {}", self.p.pin),
            }
        }
        self.value = v;
        changed
    }
}
