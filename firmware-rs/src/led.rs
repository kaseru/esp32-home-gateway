//! Status LED: the RGB LED (WS2812) on Espressif's DevKit for each chip (GPIO8 on the C6), driven by the RMT peripheral.
//! The colour for each moment comes from `zgw_core::led`; a small task sends it to the LED whenever it changes.
//! Mode, brightness and the traffic blink are chosen on the web and kept in NVS (namespace "led"; the C build ignores it).

use std::sync::Mutex;
use std::time::Duration;

use esp_idf_svc::sys;
use log::{info, warn};
use zgw_core::led::{self, Flash, Level, Mode, Rgb, Settings};

use crate::nvs::Nvs;
use crate::util::{err_name, now_us};

const TAG: &str = "LED";
const NS: &str = "led";
/// LED pin of the chip's DevKit; None on the classic ESP32, whose boards have no RGB LED.
pub const GPIO: Option<i32> = if cfg!(esp32) {
    None
} else if cfg!(esp32s3) {
    Some(48)
} else if cfg!(esp32s2) {
    Some(18)
} else if cfg!(esp32c5) {
    Some(27)
} else {
    Some(8)
};
/// RMT memory block of the chip, in symbols
const RMT_BLOCK: usize = if cfg!(any(esp32, esp32s2)) { 64 } else { 48 };
/// RMT clock: 10 MHz, 1 tick = 0.1 µs
const RES_HZ: u32 = 10_000_000;
const TICK_MS: u64 = 40;
/// Send the colour again this often even when it did not change: a supply dip can make the WS2812 latch a wrong
/// colour (often stuck on), and without a new frame it would stay that way.
const REFRESH_MS: u64 = 1000;

static CFG: Mutex<Settings> = Mutex::new(Settings::DEFAULT);
static IDENTIFY_UNTIL_US: Mutex<i64> = Mutex::new(0);
/// When the LED task started (µs), the clock of `led::Inputs::ms`; 0 = not started
static T0_US: Mutex<i64> = Mutex::new(0);
static FLASH: Mutex<Option<Flash>> = Mutex::new(None);

struct Strip {
    chan: sys::rmt_channel_handle_t,
    enc: sys::rmt_encoder_handle_t,
}
// The handles are only used from the LED task
unsafe impl Send for Strip {}

/// One WS2812 bit as an RMT symbol: `high` ticks at level 1, then `low` ticks at level 0.
fn symbol(high: u32, low: u32) -> sys::rmt_symbol_word_t {
    sys::rmt_symbol_word_t { val: high | 1 << 15 | low << 16 }
}

impl Strip {
    fn new(gpio: i32) -> Result<Self, sys::esp_err_t> {
        let cfg = sys::rmt_tx_channel_config_t {
            gpio_num: gpio,
            clk_src: sys::soc_periph_rmt_clk_src_t_RMT_CLK_SRC_DEFAULT,
            resolution_hz: RES_HZ,
            mem_block_symbols: RMT_BLOCK as _,
            trans_queue_depth: 2,
            ..Default::default()
        };
        // Drop frees whatever was created if a later step fails
        let mut s = Self { chan: std::ptr::null_mut(), enc: std::ptr::null_mut() };
        sys::esp!(unsafe { sys::rmt_new_tx_channel(&cfg, &mut s.chan) }).map_err(|e| e.code())?;
        // WS2812 timing: 0 = 0.3 µs high + 0.9 µs low, 1 = 0.9 µs high + 0.3 µs low, bits sent MSB first
        let mut ecfg = sys::rmt_bytes_encoder_config_t { bit0: symbol(3, 9), bit1: symbol(9, 3), ..Default::default() };
        ecfg.flags.set_msb_first(1);
        sys::esp!(unsafe { sys::rmt_new_bytes_encoder(&ecfg, &mut s.enc) }).map_err(|e| e.code())?;
        sys::esp!(unsafe { sys::rmt_enable(s.chan) }).map_err(|e| e.code())?;
        Ok(s)
    }

    fn show(&self, (r, g, b): Rgb) {
        let buf = [g, r, b]; // WS2812 takes green first
        let tx = sys::rmt_transmit_config_t::default();
        unsafe {
            sys::rmt_transmit(self.chan, self.enc, buf.as_ptr() as *const _, buf.len(), &tx);
            // Wait so `buf` outlives the transfer; the line then stays low, which latches the colour
            sys::rmt_tx_wait_all_done(self.chan, 100);
        }
    }
}

impl Drop for Strip {
    fn drop(&mut self) {
        unsafe {
            if !self.enc.is_null() {
                sys::rmt_del_encoder(self.enc);
            }
            if !self.chan.is_null() {
                sys::rmt_del_channel(self.chan);
            }
        }
    }
}

fn load() -> Settings {
    let d = Settings::DEFAULT;
    let Ok(h) = Nvs::open(NS, false) else { return d };
    Settings {
        mode: h.get_u8("mode").and_then(Mode::from_u8).unwrap_or(d.mode),
        level: h.get_u8("level").and_then(Level::from_u8).unwrap_or(d.level),
        activity: h.get_u8("act").map(|v| v != 0).unwrap_or(d.activity),
        rx: h.get_u32("rx").map(led::from_u32).unwrap_or(d.rx),
        tx: h.get_u32("tx").map(led::from_u32).unwrap_or(d.tx),
    }
}

/// Start the LED task. Call right after NVS is ready, so the boot blinks come as early as possible.
pub fn start() {
    *CFG.lock().unwrap() = load();
    let Some(gpio) = GPIO else { return };
    let strip = match Strip::new(gpio) {
        Ok(s) => s,
        Err(e) => {
            warn!(target: TAG, "Could not drive the LED on GPIO{gpio}: {}", err_name(e));
            return;
        }
    };
    let c = config();
    info!(target: TAG, "Status LED on GPIO{gpio}, mode {}, brightness {}, traffic blink {}", c.mode.as_str(), c.level.as_str(),
        if c.activity { "on" } else { "off" });
    let t0 = now_us();
    *T0_US.lock().unwrap() = t0;
    crate::util::spawn(c"led", 3072, 2, move || {
        // After a software restart the LED keeps its last colour, so always send the first frame
        let mut last: Option<Rgb> = None;
        let mut sent_us = 0i64;
        loop {
            let cfg = config();
            let (wifi_ok, setup_ap) = crate::wifi::link();
            let now = now_us();
            let i = led::Inputs {
                ms: ((now - t0) / 1000) as u64,
                identify: now < *IDENTIFY_UNTIL_US.lock().unwrap(),
                setup_ap,
                wifi_ok,
                permit: crate::zigbee::permit_open(),
                flash: *FLASH.lock().unwrap(),
            };
            let c = led::color(&cfg, &i);
            if last != Some(c) || now - sent_us >= (REFRESH_MS * 1000) as i64 {
                strip.show(c);
                last = Some(c);
                sent_us = now;
            }
            std::thread::sleep(Duration::from_millis(TICK_MS));
        }
    });
}

pub fn config() -> Settings {
    *CFG.lock().unwrap()
}

/// Save the settings chosen on the web; takes effect at once.
pub fn set(s: Settings) -> Result<(), sys::EspError> {
    let h = Nvs::open(NS, true)?;
    h.set_u8("mode", s.mode as u8)?;
    h.set_u8("level", s.level as u8)?;
    h.set_u8("act", s.activity as u8)?;
    h.set_u32("rx", led::to_u32(s.rx))?;
    h.set_u32("tx", led::to_u32(s.tx))?;
    h.commit()?;
    *CFG.lock().unwrap() = s;
    info!(target: TAG, "Mode {}, brightness {}, traffic blink {} (receive {}, send {})", s.mode.as_str(), s.level.as_str(),
        if s.activity { "on" } else { "off" }, led::to_hex(s.rx), led::to_hex(s.tx));
    Ok(())
}

/// A Zigbee packet was received (`rx`) or sent: flash the LED if the traffic blink is on. Cheap, called for every packet.
pub fn activity(rx: bool) {
    let t0 = *T0_US.lock().unwrap();
    if t0 == 0 || !CFG.lock().unwrap().activity {
        return;
    }
    let ms = ((now_us() - t0) / 1000) as u64;
    let mut f = FLASH.lock().unwrap();
    if led::starts_flash(*f, ms) {
        *f = Some(Flash { ms, rx });
    }
}

/// Blink white quickly for `ms` milliseconds so the board can be spotted.
pub fn identify(ms: u32) {
    *IDENTIFY_UNTIL_US.lock().unwrap() = now_us() + ms as i64 * 1000;
}
