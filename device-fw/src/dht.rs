//! DHT11 temperature / humidity sensor, read every 10 s.

use esp_idf_svc::hal::interrupt;
use esp_idf_svc::sys;
use zgw_core::dht::dht11_reading;

const EVERY_MS: u64 = 10_000;
const START_US: i64 = 20_000;
/// Failed reads in a row before the last value is given up
const LOST_AFTER: u8 = 6;

fn us() -> i64 {
    unsafe { sys::esp_timer_get_time() }
}

/// Wait while the pin stays at `level`: how long that was in µs, None after `max`.
fn span(pin: i32, level: i32, max: i64) -> Option<u32> {
    let t = us();
    while unsafe { sys::gpio_get_level(pin) } == level {
        if us() - t > max {
            return None;
        }
    }
    Some((us() - t) as u32)
}

/// Pin for a DHT11: open drain, so the board and the sensor never drive against each other.
pub fn init(pin: u8) {
    let pin = pin as i32;
    unsafe {
        sys::gpio_reset_pin(pin);
        sys::gpio_set_level(pin, 1);
        sys::gpio_set_direction(pin, sys::gpio_mode_t_GPIO_MODE_INPUT_OUTPUT_OD);
        sys::gpio_set_pull_mode(pin, sys::gpio_pull_mode_t_GPIO_PULLUP_ONLY);
    }
}

/// Ask once: (°C, % RH). Takes about 25 ms, 5 ms of it with interrupts off (100 µs when nothing answers).
pub fn read(pin: u8) -> Option<(f32, f32)> {
    let pin = pin as i32;
    // Start signal: 20 ms low. The DHT11 ignores one of 30 ms, which a plain sleep can reach (it rounds up to 10 ms
    // ticks), so sleep a little and wait out the rest
    let start = us();
    unsafe { sys::gpio_set_level(pin, 0) };
    std::thread::sleep(std::time::Duration::from_millis(5));
    unsafe { sys::esp_rom_delay_us((START_US - (us() - start)).max(0) as u32) };
    let mut high = [0u32; 40];
    let ok = interrupt::free(|| {
        unsafe {
            sys::gpio_set_level(pin, 1);
            sys::esp_rom_delay_us(5);
        }
        // Sensor's answer: 80 µs low, 80 µs high, then the bits
        span(pin, 1, 100)?;
        span(pin, 0, 150)?;
        span(pin, 1, 150)?;
        for h in &mut high {
            span(pin, 0, 120)?;
            *h = span(pin, 1, 120)?;
        }
        Some(())
    });
    ok.and_then(|_| dht11_reading(&high))
}

pub struct Dht {
    pin: u8,
    next: u64,
    fails: u8,
    /// °C and % RH; None until the first answer, or when the sensor stopped answering
    pub value: Option<(f32, f32)>,
}

impl Dht {
    pub fn new(pin: u8) -> Self {
        init(pin);
        Self { pin, next: 0, fails: 0, value: None }
    }

    /// True when a value appeared or was given up (changes in between go with the heartbeat).
    pub fn poll(&mut self, now: u64) -> bool {
        if now < self.next {
            return false;
        }
        self.next = now + EVERY_MS;
        let had = self.value.is_some();
        match read(self.pin) {
            Some((t, h)) => {
                self.fails = 0;
                self.value = Some((t, h));
                if !had {
                    log::info!(target: "DHT", "{t:.1} °C, {h:.0} % on GPIO {}", self.pin);
                }
            }
            None => {
                self.fails = self.fails.saturating_add(1);
                if self.fails == LOST_AFTER {
                    log::warn!(target: "DHT", "The DHT11 on GPIO {} does not answer", self.pin);
                    self.value = None;
                }
            }
        }
        had != self.value.is_some()
    }

    pub fn lost(&self) -> bool {
        self.fails >= LOST_AFTER
    }
}
