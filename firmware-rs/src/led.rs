//! Status LED: the RGB LED (WS2812) on GPIO8 of the ESP32-C6 DevKit, driven by the RMT peripheral.
//! The colour for each moment comes from `zgw_core::led`; a small task sends it to the LED whenever it changes.
//! Mode and brightness are chosen on the web and kept in NVS (namespace "led"; the C build ignores it).

use std::sync::Mutex;
use std::time::Duration;

use esp_idf_svc::sys;
use log::{info, warn};
use zgw_core::led::{self, Level, Mode, Rgb};

use crate::nvs::Nvs;
use crate::util::{err_name, now_us};

const TAG: &str = "LED";
const NS: &str = "led";
const GPIO: i32 = 8;
/// RMT clock: 10 MHz, 1 tick = 0.1 µs
const RES_HZ: u32 = 10_000_000;
const TICK_MS: u64 = 40;

static CFG: Mutex<(Mode, Level)> = Mutex::new((Mode::DEFAULT, Level::DEFAULT));
static IDENTIFY_UNTIL_US: Mutex<i64> = Mutex::new(0);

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
    fn new() -> Result<Self, sys::esp_err_t> {
        let cfg = sys::rmt_tx_channel_config_t {
            gpio_num: GPIO,
            clk_src: sys::soc_periph_rmt_clk_src_t_RMT_CLK_SRC_DEFAULT,
            resolution_hz: RES_HZ,
            mem_block_symbols: 48,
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

fn load() -> (Mode, Level) {
    let h = Nvs::open(NS, false).ok();
    let mode = h.as_ref().and_then(|h| h.get_u8("mode")).and_then(Mode::from_u8).unwrap_or(Mode::DEFAULT);
    let level = h.as_ref().and_then(|h| h.get_u8("level")).and_then(Level::from_u8).unwrap_or(Level::DEFAULT);
    (mode, level)
}

/// Start the LED task. Call right after NVS is ready, so the boot blinks come as early as possible.
pub fn start() {
    *CFG.lock().unwrap() = load();
    let strip = match Strip::new() {
        Ok(s) => s,
        Err(e) => {
            warn!(target: TAG, "Could not drive the LED on GPIO{GPIO}: {}", err_name(e));
            return;
        }
    };
    let (mode, level) = config();
    info!(target: TAG, "Status LED on GPIO{GPIO}, mode {}, brightness {}", mode.as_str(), level.as_str());
    let t0 = now_us();
    crate::util::spawn(c"led", 3072, 2, move || {
        // After a software restart the LED keeps its last colour, so always send the first frame
        let mut last: Option<Rgb> = None;
        loop {
            let (mode, level) = config();
            let (wifi_ok, setup_ap) = crate::wifi::link();
            let now = now_us();
            let i = led::Inputs {
                ms: ((now - t0) / 1000) as u64,
                identify: now < *IDENTIFY_UNTIL_US.lock().unwrap(),
                setup_ap,
                wifi_ok,
                permit: crate::zigbee::permit_open(),
            };
            let c = led::color(mode, level, &i);
            if last != Some(c) {
                strip.show(c);
                last = Some(c);
            }
            std::thread::sleep(Duration::from_millis(TICK_MS));
        }
    });
}

pub fn config() -> (Mode, Level) {
    *CFG.lock().unwrap()
}

/// Save the mode and brightness chosen on the web; takes effect at once.
pub fn set(mode: Mode, level: Level) -> Result<(), sys::EspError> {
    let h = Nvs::open(NS, true)?;
    h.set_u8("mode", mode as u8)?;
    h.set_u8("level", level as u8)?;
    h.commit()?;
    *CFG.lock().unwrap() = (mode, level);
    info!(target: TAG, "Mode {}, brightness {}", mode.as_str(), level.as_str());
    Ok(())
}

/// Blink white quickly for `ms` milliseconds so the board can be spotted.
pub fn identify(ms: u32) {
    *IDENTIFY_UNTIL_US.lock().unwrap() = now_us() + ms as i64 * 1000;
}
